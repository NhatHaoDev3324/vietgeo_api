use std::{
    fs::{self, OpenOptions},
    io::{self, IsTerminal, Write},
};

use file_rotate::{
    ContentLimit, FileRotate,
    compression::Compression,
    suffix::{AppendTimestamp, FileLimit, SuffixScheme},
};
use tracing::{Level, level_filters::LevelFilter};
use tracing_appender::non_blocking::{NonBlocking, NonBlockingBuilder, WorkerGuard};
use tracing_subscriber::{filter::filter_fn, fmt, layer::SubscriberExt};

use crate::config::LogConfig;

const LOG_NAME: &str = "vietgeo-api";
const QUEUE_RECORDS: usize = 1024;
const APP_TARGET: &str = env!("CARGO_CRATE_NAME");
const APP_MODULE_PREFIX: &str = concat!(env!("CARGO_CRATE_NAME"), "::");
const REQUEST_TARGET: &str = concat!(env!("CARGO_CRATE_NAME"), "::request");
const ACCESS_TARGET: &str = concat!(env!("CARGO_CRATE_NAME"), "::access");

#[must_use = "keep the logging guards alive until the server has stopped"]
pub(crate) struct LogGuards {
    _console: Option<WorkerGuard>,
    _file: Option<WorkerGuard>,
}

pub(crate) fn initialize(config: &LogConfig) -> Result<LogGuards, &'static str> {
    let (subscriber, guards) = build_subscriber(config)?;
    tracing::subscriber::set_global_default(subscriber)
        .map_err(|_| "could not install the logging subscriber")?;
    Ok(guards)
}

fn build_subscriber(
    config: &LogConfig,
) -> Result<(impl tracing::Subscriber + Send + Sync, LogGuards), &'static str> {
    let (file, file_guard) = if config.file {
        Some(queued(rotating_file(config)?))
    } else {
        None
    }
    .unzip();
    let (console, console_guard) = config.console.then(|| queued(io::stderr())).unzip();
    let enabled = config.console || config.file;
    let level = config.level;
    let application = filter_fn(move |meta| {
        let target = meta.target();
        enabled
            && (target == APP_TARGET || target.starts_with(APP_MODULE_PREFIX))
            && (*meta.level() <= level
                // Keep request context on errors and honor the middleware's own access toggle.
                || (*meta.level() == Level::INFO
                    && ((meta.is_span() && target == REQUEST_TARGET)
                        || (meta.is_event() && target == ACCESS_TARGET))))
    })
    .with_max_level_hint(if enabled {
        level.max(LevelFilter::INFO)
    } else {
        LevelFilter::OFF
    });
    let subscriber = tracing_subscriber::registry()
        .with(file.map(|writer| fmt::layer().with_ansi(false).with_writer(writer)))
        .with(console.map(|writer| {
            fmt::layer()
                .with_ansi(io::stderr().is_terminal())
                .with_writer(writer)
        }))
        .with(application);
    Ok((
        subscriber,
        LogGuards {
            _console: console_guard,
            _file: file_guard,
        },
    ))
}

fn queued(writer: impl Write + Send + 'static) -> (NonBlocking, WorkerGuard) {
    // Apply backpressure at capacity instead of silently dropping log records.
    NonBlockingBuilder::default()
        .buffered_lines_limit(QUEUE_RECORDS)
        .lossy(false)
        .finish(writer)
}

fn rotating_file(config: &LogConfig) -> Result<FileRotate<AppendTimestamp>, &'static str> {
    const DIRECTORY_ERROR: &str = "could not prepare the log directory";
    const FILE_ERROR: &str = "could not open the active log file";

    fs::create_dir_all(&config.directory).map_err(|_| DIRECTORY_ERROR)?;
    let directory = fs::canonicalize(&config.directory).map_err(|_| DIRECTORY_ERROR)?;
    // file-rotate 0.8 constructs archive paths from their display strings.
    if directory.to_str().is_none() {
        return Err(DIRECTORY_ERROR);
    }
    drop(fs::read_dir(&directory).map_err(|_| DIRECTORY_ERROR)?);
    // An existing writable active file alone doesn't prove we can create/remove archives.
    tempfile::NamedTempFile::new_in(&directory)
        .and_then(tempfile::NamedTempFile::close)
        .map_err(|_| DIRECTORY_ERROR)?;

    let active = directory.join(LOG_NAME);
    match fs::symlink_metadata(&active) {
        Ok(metadata) if metadata.is_file() => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        _ => return Err(FILE_ERROR),
    }
    let mut options = OpenOptions::new();
    options.read(true).create(true).append(true);
    // The rotator's constructor silently ignores a failed open. Check it synchronously.
    drop(options.open(&active).map_err(|_| FILE_ERROR)?);

    let archive_limit = config.max_files - 1;
    let suffixes = AppendTimestamp::default(FileLimit::MaxFiles(archive_limit));
    // Apply a reduced retention limit on startup rather than waiting for another rotation.
    for archive in suffixes.scan_suffixes(&active).iter().skip(archive_limit) {
        fs::remove_file(archive.to_path(&active)).map_err(|_| "could not prune rotated logs")?;
    }
    Ok(FileRotate::new(
        active,
        suffixes,
        // Tracing writes each formatted event as one buffer. Finish the crossing event
        // before rolling so a file can exceed the target by one event but never split it.
        ContentLimit::BytesSurpassed(config.max_bytes),
        Compression::None,
        Some(options),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Seek, SeekFrom};

    #[test]
    fn rotation_at_ten_mib_preserves_records_and_prunes_only_archives() {
        let temp = tempfile::tempdir().unwrap();
        let config = LogConfig {
            level: LevelFilter::DEBUG,
            directory: temp.path().to_owned(),
            max_bytes: 10 * 1024 * 1024,
            max_files: 2,
            console: false,
            file: true,
        };
        let active = temp.path().join(LOG_NAME);
        let early_archive = temp.path().join(format!("{LOG_NAME}.20000101T000000"));
        let recent_archive = temp.path().join(format!("{LOG_NAME}.20000102T000000"));
        let unrelated = temp.path().join(format!("{LOG_NAME}.notes"));
        fs::write(&early_archive, "oldest").unwrap();
        fs::write(&recent_archive, "more recent").unwrap();
        fs::write(&unrelated, "keep me").unwrap();

        // Seed just below the limit; only inspect the newly appended bytes.
        let seed_len = config.max_bytes as u64 - 1;
        {
            let mut file = OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(&active)
                .unwrap();
            file.seek(SeekFrom::Start(seed_len - 1)).unwrap();
            file.write_all(b"\n").unwrap();
        }
        let (subscriber, guards) = build_subscriber(&config).unwrap();
        assert!(!early_archive.exists());
        assert!(recent_archive.exists());
        tracing::subscriber::with_default(subscriber, || {
            tracing::error!(target: "vietgeo_api_dependency::driver", "dependency record");
            tracing::trace!("above configured verbosity");
            tracing::warn!("crossing record: Địa Chỉ Việt");
            tracing::debug!("after rotation");
        });
        drop(guards);

        assert!(!recent_archive.exists());
        assert_eq!(fs::read_to_string(&unrelated).unwrap(), "keep me");
        let mut archives = AppendTimestamp::default(FileLimit::Unlimited).scan_suffixes(&active);
        let archive = archives.pop_first().unwrap().to_path(&active);
        assert!(archives.is_empty());
        let mut archive = fs::File::open(archive).unwrap();
        assert!(archive.metadata().unwrap().len() > config.max_bytes as u64);
        archive.seek(SeekFrom::Start(seed_len)).unwrap();
        let mut archived_tail = String::new();
        archive.read_to_string(&mut archived_tail).unwrap();
        assert_eq!(archived_tail.lines().count(), 1);
        assert!(archived_tail.ends_with("crossing record: Địa Chỉ Việt\n"));
        let current = fs::read_to_string(active).unwrap();
        assert_eq!(current.lines().count(), 1);
        assert!(current.ends_with("after rotation\n"));
    }

    #[test]
    fn request_context_and_access_events_survive_an_error_threshold() {
        let temp = tempfile::tempdir().unwrap();
        let config = LogConfig {
            level: LevelFilter::ERROR,
            directory: temp.path().to_owned(),
            max_bytes: 10 * 1024 * 1024,
            max_files: 2,
            console: false,
            file: true,
        };
        let (subscriber, guards) = build_subscriber(&config).unwrap();
        tracing::subscriber::with_default(subscriber, || {
            let request = tracing::info_span!(
                target: REQUEST_TARGET, "request", request_id = "req-17"
            );
            let _entered = request.enter();
            tracing::info!("ordinary application info");
            tracing::error!("database operation failed");
            tracing::info!(target: ACCESS_TARGET, "request completed");
        });
        drop(guards);

        let current = fs::read_to_string(temp.path().join(LOG_NAME)).unwrap();
        assert!(!current.contains("ordinary application info"));
        for message in ["database operation failed", "request completed"] {
            let record = current
                .lines()
                .find(|line| line.ends_with(message))
                .unwrap();
            assert!(record.contains("req-17"));
        }
    }

    #[test]
    fn an_active_path_that_is_a_directory_fails_at_startup() {
        let temp = tempfile::tempdir().unwrap();
        let config = LogConfig {
            level: LevelFilter::INFO,
            directory: temp.path().to_owned(),
            max_bytes: 10 * 1024 * 1024,
            max_files: 2,
            console: false,
            file: true,
        };
        fs::create_dir(temp.path().join(LOG_NAME)).unwrap();

        assert_eq!(
            build_subscriber(&config).err(),
            Some("could not open the active log file")
        );
    }
}
