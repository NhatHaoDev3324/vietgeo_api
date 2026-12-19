use std::{
    fs,
    io::{self, Write},
    path::PathBuf,
    sync::{Arc, mpsc},
    thread,
    time::{Duration, Instant},
};

use serde::Serialize;

use super::queue::{Counters, SHUTDOWN_WAIT, Snapshot};

pub(super) const HEALTH_NAME: &str = "vietgeo-log-health.json";

#[derive(PartialEq, Serialize)]
struct HealthSnapshot<T> {
    pid: u32,
    stopping: bool,
    console: Option<Snapshot>,
    file: Option<Snapshot>,
    cache: T,
}

pub(super) struct LogHealth {
    stop: mpsc::Sender<()>,
    done: mpsc::Receiver<()>,
}

impl LogHealth {
    pub(super) fn start<T: Serialize + PartialEq + Send + 'static>(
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
