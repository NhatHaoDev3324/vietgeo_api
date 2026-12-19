use std::{
    fs,
    io::{Read, Seek, SeekFrom, Write},
};

use file_rotate::suffix::{AppendTimestamp, FileLimit, SuffixScheme};
use tracing::level_filters::LevelFilter;

use super::super::{
    rotating::LOG_NAME,
    subscriber::{ACCESS_TARGET, REQUEST_TARGET, build_subscriber},
};
use crate::config::LogConfig;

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
        let mut file = std::fs::OpenOptions::new()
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
