use std::{
    fs::{self, File, OpenOptions},
    io::{self, IsTerminal, Write},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
        mpsc::{self, Receiver, SyncSender, TrySendError},
    },
    thread,
    time::{Duration, Instant},
};

use file_rotate::suffix::{
    AppendTimestamp, FileLimit, Representation, SuffixScheme, TimestampSuffix,
};
use serde::Serialize;
use tracing::{Level, level_filters::LevelFilter};
use tracing_subscriber::{filter::filter_fn, fmt, layer::SubscriberExt};

use crate::config::LogConfig;

const LOG_NAME: &str = "vietgeo-api";
const QUEUE_RECORDS: usize = 1024;
const HEALTH_NAME: &str = "vietgeo-log-health.json";
const SHUTDOWN_WAIT: Duration = Duration::from_secs(1);
const APP_TARGET: &str = env!("CARGO_CRATE_NAME");
const APP_MODULE_PREFIX: &str = concat!(env!("CARGO_CRATE_NAME"), "::");
const REQUEST_TARGET: &str = concat!(env!("CARGO_CRATE_NAME"), "::request");
const ACCESS_TARGET: &str = concat!(env!("CARGO_CRATE_NAME"), "::access");

#[must_use = "keep the logging guards alive until the server has stopped"]
pub(crate) struct LogGuards {
    _console: Option<LogWorker>,
    _file: Option<LogWorker>,
    _health: LogHealth,
}

pub(crate) fn initialize<T: Serialize + PartialEq + Send + 'static>(
    config: &LogConfig,
    cache_statistics: impl Fn() -> T + Send + 'static,
) -> Result<LogGuards, &'static str> {
    let (subscriber, guards) = build_subscriber(config, cache_statistics)?;
    tracing::subscriber::set_global_default(subscriber)
        .map_err(|_| "could not install the logging subscriber")?;
    Ok(guards)
}

fn build_subscriber<T: Serialize + PartialEq + Send + 'static>(
    config: &LogConfig,
    cache_statistics: impl Fn() -> T + Send + 'static,
) -> Result<(impl tracing::Subscriber + Send + Sync, LogGuards), &'static str> {
    let (file, file_guard) = config
        .file
        .then(|| queued(rotating_file(config)?, QUEUE_RECORDS))
        .transpose()?
        .unzip();
    let (console, console_guard) = config
        .console
        .then(|| queued(io::stderr(), QUEUE_RECORDS))
        .transpose()?
        .unzip();
    let health = LogHealth::start(
        config.directory.join(HEALTH_NAME),
        console.as_ref().map(|writer| writer.counters.clone()),
        file.as_ref().map(|writer| writer.counters.clone()),
        cache_statistics,
    )?;
    let enabled = config.console || config.file;
    let level = config.level;
    let application = filter_fn(move |meta| {
        let target = meta.target();
        enabled
            && (target == APP_TARGET
                || target.starts_with(APP_MODULE_PREFIX)
                || target == "sqlx::pool::acquire")
            && (*meta.level() <= level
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
        .with(file.map(|writer| {
            fmt::layer()
                .with_ansi(false)
                .log_internal_errors(false)
                .with_writer(writer)
        }))
        .with(console.map(|writer| {
            fmt::layer()
                .with_ansi(io::stderr().is_terminal())
                .log_internal_errors(false)
                .with_writer(writer)
        }))
        .with(application);
    Ok((
        subscriber,
        LogGuards {
            _console: console_guard,
            _file: file_guard,
            _health: health,
        },
    ))
}

#[derive(Default)]
struct Counters {
    submitted: AtomicU64,
    queue_full: AtomicU64,
    written: AtomicU64,
    lost: AtomicU64,
    io_errors: AtomicU64,
}

#[derive(Clone, Copy, PartialEq, Serialize)]
struct Snapshot {
    submitted: u64,
    queue_full: u64,
    written: u64,
    lost: u64,
    io_errors: u64,
}

impl Counters {
    fn snapshot(&self) -> Snapshot {
        Snapshot {
            submitted: self.submitted.load(Relaxed),
            queue_full: self.queue_full.load(Relaxed),
            written: self.written.load(Relaxed),
            lost: self.lost.load(Relaxed),
            io_errors: self.io_errors.load(Relaxed),
        }
    }
}

#[derive(Clone)]
struct LogWriter {
    sender: SyncSender<Vec<u8>>,
    counters: Arc<Counters>,
}

impl<'a> fmt::MakeWriter<'a> for LogWriter {
    type Writer = Self;

    fn make_writer(&'a self) -> Self::Writer {
        self.clone()
    }
}

impl Write for LogWriter {
    fn write(&mut self, record: &[u8]) -> io::Result<usize> {
        self.counters.submitted.fetch_add(1, Relaxed);
        let result = match self.sender.try_send(record.to_vec()) {
            Ok(()) => Ok(()),
            Err(TrySendError::Full(record)) => {
                self.counters.queue_full.fetch_add(1, Relaxed);
                self.sender.send(record).map_err(|_| ())
            }
            Err(TrySendError::Disconnected(_)) => Err(()),
        };
        if result.is_err() {
            self.counters.lost.fetch_add(1, Relaxed);
            return Err(io::ErrorKind::BrokenPipe.into());
        }
        Ok(record.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

struct LogWorker {
    stopping: Arc<AtomicBool>,
    done: Receiver<()>,
}

impl Drop for LogWorker {
    fn drop(&mut self) {
        self.stopping.store(true, Relaxed);
        let _ = self.done.recv_timeout(SHUTDOWN_WAIT);
    }
}

fn queued(
    mut sink: impl Write + Send + 'static,
    capacity: usize,
) -> Result<(LogWriter, LogWorker), &'static str> {
    let (sender, receiver) = mpsc::sync_channel::<Vec<u8>>(capacity);
    let (finished, done) = mpsc::channel();
    let counters = Arc::new(Counters::default());
    let stopping = Arc::new(AtomicBool::new(false));
    let stats = counters.clone();
    let stop = stopping.clone();
    thread::Builder::new()
        .name("vietgeo-log-writer".into())
        .spawn(move || {
            loop {
                let record = match receiver.recv_timeout(Duration::from_millis(50)) {
                    Ok(record) => record,
                    Err(mpsc::RecvTimeoutError::Timeout) if !stop.load(Relaxed) => continue,
                    Err(_) => break,
                };
                if sink.write_all(&record).is_ok() {
                    stats.written.fetch_add(1, Relaxed);
                } else {
                    stats.io_errors.fetch_add(1, Relaxed);
                    stats.lost.fetch_add(1, Relaxed);
                }
            }
            if sink.flush().is_err() {
                stats.io_errors.fetch_add(1, Relaxed);
            }
            let _ = finished.send(());
        })
        .map_err(|_| "could not start log worker")?;
    Ok((LogWriter { sender, counters }, LogWorker { stopping, done }))
}

#[derive(PartialEq, Serialize)]
struct HealthSnapshot<T> {
    pid: u32,
    stopping: bool,
    console: Option<Snapshot>,
    file: Option<Snapshot>,
    cache: T,
}

struct LogHealth {
    stop: mpsc::Sender<()>,
    done: Receiver<()>,
}

impl LogHealth {
    fn start<T: Serialize + PartialEq + Send + 'static>(
        path: PathBuf,
        console: Option<Arc<Counters>>,
        file: Option<Arc<Counters>>,
        cache_statistics: impl Fn() -> T + Send + 'static,
    ) -> Result<Self, &'static str> {
        let (stop, stopped) = mpsc::channel();
        let (finished, done) = mpsc::channel();
        let directory = path
            .parent()
            .ok_or("could not resolve log health directory")?
            .to_owned();
        thread::Builder::new()
            .name("vietgeo-log-health".into())
            .spawn(move || {
                let mut previous = None;
                let mut unavailable = false;
                let mut stopping = false;
                let mut last_publish = Instant::now();
                loop {
                    let current = HealthSnapshot {
                        pid: std::process::id(),
                        stopping,
                        console: console.as_ref().map(|stats| stats.snapshot()),
                        file: file.as_ref().map(|stats| stats.snapshot()),
                        cache: cache_statistics(),
                    };
                    if previous.as_ref() != Some(&current)
                        || last_publish.elapsed() >= Duration::from_secs(10)
                    {
                        let published = (|| -> io::Result<()> {
                            fs::create_dir_all(&directory)?;
                            let mut report = tempfile::NamedTempFile::new_in(&directory)?;
                            serde_json::to_writer(report.as_file_mut(), &current)?;
                            report.persist(&path)?;
                            Ok(())
                        })();
                        match published {
                            Ok(()) => {
                                previous = Some(current);
                                last_publish = Instant::now();
                                unavailable = false;
                            }
                            Err(error) if !unavailable => {
                                unavailable = true;
                                let _ = writeln!(
                                    io::stderr(),
                                    "VietGeo log health unavailable: {}",
                                    error.kind()
                                );
                            }
                            Err(_) => {}
                        }
                    }
                    if stopping {
                        break;
                    }
                    stopping = !matches!(
                        stopped.recv_timeout(Duration::from_secs(1)),
                        Err(mpsc::RecvTimeoutError::Timeout)
                    );
                }
                let _ = finished.send(());
            })
            .map_err(|_| "could not start log health worker")?;
        Ok(Self { stop, done })
    }
}

impl Drop for LogHealth {
    fn drop(&mut self) {
        let _ = self.stop.send(());
        let _ = self.done.recv_timeout(SHUTDOWN_WAIT);
    }
}

struct RotatingLog {
    active: PathBuf,
    file: Option<File>,
    bytes: u64,
    max_bytes: u64,
    max_archives: usize,
    suffixes: AppendTimestamp,
}

impl RotatingLog {
    fn open_active(path: &Path) -> io::Result<File> {
        match fs::symlink_metadata(path) {
            Ok(metadata) if metadata.is_file() => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Ok(_) => return Err(io::ErrorKind::InvalidInput.into()),
            Err(error) => return Err(error),
        }
        OpenOptions::new().create(true).append(true).open(path)
    }

    fn archives(&self) -> io::Result<Vec<(TimestampSuffix, PathBuf)>> {
        let directory = self.active.parent().ok_or(io::ErrorKind::InvalidInput)?;
        let mut archives = Vec::new();
        for entry in fs::read_dir(directory)? {
            let entry = entry?;
            let name = entry.file_name();
            let Some(suffix) = name
                .to_str()
                .and_then(|name| name.strip_prefix("vietgeo-api."))
            else {
                continue;
            };
            let suffix = suffix.strip_suffix(".gz").unwrap_or(suffix);
            if let Some(parsed) = self.suffixes.parse(suffix)
                && entry.file_type()?.is_file()
            {
                archives.push((parsed, entry.path()));
            }
        }
        archives.sort_unstable_by(|a, b| a.0.cmp(&b.0));
        Ok(archives)
    }

    fn rotate(&mut self) -> io::Result<()> {
        let mut archives = self.archives()?;
        let initial = self.suffixes.rotate_file(&self.active, None, &None)?;
        let stamp = initial.to_string();
        let latest = archives
            .iter()
            .find(|(suffix, _)| suffix.to_string().split('.').next() == Some(stamp.as_str()));
        let suffix = if let Some((suffix, _)) = latest {
            self.suffixes
                .rotate_file(&self.active, Some(suffix), &None)?
        } else {
            initial
        };
        let next = suffix.to_path(&self.active);
        if next.try_exists()? {
            return Err(io::ErrorKind::AlreadyExists.into());
        }

        self.file = None;
        fs::rename(&self.active, &next)?;
        self.bytes = 0;
        archives.push((suffix, next));
        archives.sort_unstable_by(|a, b| a.0.cmp(&b.0));
        Self::prune(archives, self.max_archives)
    }

    fn prune(archives: Vec<(TimestampSuffix, PathBuf)>, keep: usize) -> io::Result<()> {
        for (_, path) in archives.into_iter().skip(keep) {
            fs::remove_file(path)?;
        }
        Ok(())
    }
}

impl Write for RotatingLog {
    fn write(&mut self, record: &[u8]) -> io::Result<usize> {
        if self.bytes > self.max_bytes {
            self.rotate()?;
        }
        if self.file.is_none() {
            self.file = Some(Self::open_active(&self.active)?);
        }
        let file = self.file.as_mut().ok_or(io::ErrorKind::NotConnected)?;
        if let Err(error) = file.write_all(record) {
            self.bytes = file.metadata().map_or(self.bytes, |meta| meta.len());
            return Err(error);
        }
        self.bytes += record.len() as u64;
        Ok(record.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.as_mut().map_or(Ok(()), Write::flush)
    }
}

fn rotating_file(config: &LogConfig) -> Result<RotatingLog, &'static str> {
    const DIRECTORY_ERROR: &str = "could not prepare the log directory";
    const FILE_ERROR: &str = "could not open the active log file";
    fs::create_dir_all(&config.directory).map_err(|_| DIRECTORY_ERROR)?;
    let directory = fs::canonicalize(&config.directory).map_err(|_| DIRECTORY_ERROR)?;
    if directory.to_str().is_none() {
        return Err(DIRECTORY_ERROR);
    }
    tempfile::NamedTempFile::new_in(&directory)
        .and_then(tempfile::NamedTempFile::close)
        .map_err(|_| DIRECTORY_ERROR)?;

    let active = directory.join(LOG_NAME);
    let file = RotatingLog::open_active(&active).map_err(|_| FILE_ERROR)?;
    let bytes = file.metadata().map_err(|_| FILE_ERROR)?.len();
    let log = RotatingLog {
        active,
        file: Some(file),
        bytes,
        max_bytes: config.max_bytes as u64,
        max_archives: config.max_files - 1,
        suffixes: AppendTimestamp::default(FileLimit::Unlimited),
    };
    let archives = log.archives().map_err(|_| DIRECTORY_ERROR)?;
    RotatingLog::prune(archives, log.max_archives).map_err(|_| "could not prune rotated logs")?;
    Ok(log)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Seek, SeekFrom};

    #[test]
    fn a_full_queue_backpressures_without_dropping_records() {
        struct GatedSink(Receiver<()>, mpsc::Sender<()>);

        impl Write for GatedSink {
            fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
                self.1.send(()).unwrap();
                self.0.recv().unwrap();
                Ok(bytes.len())
            }

            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }

        let (release, gate) = mpsc::channel();
        let (entered, writing) = mpsc::channel();
        let (mut writer, worker) = queued(GatedSink(gate, entered), 1).unwrap();
        writer.write_all(b"one").unwrap();
        writing.recv_timeout(SHUTDOWN_WAIT).unwrap();
        writer.write_all(b"two").unwrap();
        let mut third = writer.clone();
        let blocked = thread::spawn(move || third.write_all(b"three"));
        let deadline = Instant::now() + SHUTDOWN_WAIT;
        while writer.counters.snapshot().queue_full == 0 && Instant::now() < deadline {
            thread::yield_now();
        }
        let full = writer.counters.snapshot();
        for _ in 0..3 {
            release.send(()).unwrap();
        }
        blocked.join().unwrap().unwrap();
        drop(worker);
        let drained = writer.counters.snapshot();
        assert_eq!((full.queue_full, full.written, full.lost), (1, 0, 0));
        assert_eq!(
            (drained.submitted, drained.written, drained.lost),
            (3, 3, 0)
        );
    }

    #[test]
    fn a_failed_file_write_is_counted_and_the_sink_can_recover() {
        let temp = tempfile::tempdir().unwrap();
        let config = LogConfig {
            level: LevelFilter::INFO,
            directory: temp.path().to_owned(),
            max_bytes: 1,
            max_files: 2,
            console: false,
            file: true,
        };
        let report = temp.path().join(HEALTH_NAME);
        let active = temp.path().join(LOG_NAME);
        let mut source = rotating_file(&config).unwrap();
        source.file = None;
        fs::remove_file(&active).unwrap();
        fs::create_dir(&active).unwrap();
        source.bytes = 0;
        let (mut writer, worker) = queued(source, 1).unwrap();
        let health =
            LogHealth::start(report.clone(), None, Some(writer.counters.clone()), || ()).unwrap();
        writer.write_all(b"file blocked\n").unwrap();
        let deadline = Instant::now() + SHUTDOWN_WAIT;
        while writer.counters.snapshot().lost == 0 && Instant::now() < deadline {
            thread::yield_now();
        }
        assert_eq!(writer.counters.snapshot().lost, 1);
        fs::remove_dir(&active).unwrap();
        writer.write_all(b"recovered\n").unwrap();
        drop(worker);
        drop(health);

        let status: serde_json::Value = serde_json::from_slice(&fs::read(report).unwrap()).unwrap();
        assert_eq!(status["file"]["lost"], 1);
        assert_eq!(status["file"]["io_errors"], 1);
        assert_eq!(status["file"]["written"], 1);
        assert_eq!(fs::read(active).unwrap(), b"recovered\n");
    }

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
        let (subscriber, guards) = build_subscriber(&config, || ()).unwrap();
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
        let (subscriber, guards) = build_subscriber(&config, || ()).unwrap();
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
            build_subscriber(&config, || ()).err(),
            Some("could not open the active log file")
        );
    }
}
