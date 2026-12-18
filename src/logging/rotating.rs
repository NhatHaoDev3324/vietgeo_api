use std::{
    fs::{self, File, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
};

use file_rotate::suffix::{
    AppendTimestamp, FileLimit, Representation, SuffixScheme, TimestampSuffix,
};

use crate::config::LogConfig;

pub(super) const LOG_NAME: &str = "vietgeo-api";

pub(super) struct RotatingLog {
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

pub(super) fn rotating_file(config: &LogConfig) -> Result<RotatingLog, &'static str> {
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
    use std::{thread, time::Instant};

    use tracing::level_filters::LevelFilter;

    use super::*;
    use crate::logging::{
        health::{HEALTH_NAME, LogHealth},
        queue::{SHUTDOWN_WAIT, queued},
    };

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
}
