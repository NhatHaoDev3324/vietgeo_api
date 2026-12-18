use std::{
    io::{self, Write},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
        mpsc::{self, Receiver, SyncSender, TrySendError},
    },
    thread,
    time::Duration,
};

use serde::Serialize;
use tracing_subscriber::fmt;

pub(super) const QUEUE_RECORDS: usize = 1024;
pub(super) const SHUTDOWN_WAIT: Duration = Duration::from_secs(1);

// Các bộ đếm và hàng đợi ghi log: một luồng nền nhận bản ghi qua kênh
// và ghi xuống sink, đếm số bản ghi đã gửi, đầy hàng đợi, đã ghi, mất.

#[derive(Default)]
pub(super) struct Counters {
    submitted: AtomicU64,
    queue_full: AtomicU64,
    written: AtomicU64,
    lost: AtomicU64,
    io_errors: AtomicU64,
}

#[derive(Clone, Copy, PartialEq, Serialize)]
pub(super) struct Snapshot {
    pub(super) submitted: u64,
    pub(super) queue_full: u64,
    pub(super) written: u64,
    pub(super) lost: u64,
    io_errors: u64,
}

impl Counters {
    pub(super) fn snapshot(&self) -> Snapshot {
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
pub(super) struct LogWriter {
    sender: SyncSender<Vec<u8>>,
    pub(super) counters: Arc<Counters>,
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

pub(super) struct LogWorker {
    stopping: Arc<AtomicBool>,
    done: Receiver<()>,
}

impl Drop for LogWorker {
    fn drop(&mut self) {
        self.stopping.store(true, Relaxed);
        let _ = self.done.recv_timeout(SHUTDOWN_WAIT);
    }
}

pub(super) fn queued(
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
