use std::{
    io::{self, Write},
    sync::mpsc,
    thread,
    time::Instant,
};

use super::super::queue::{SHUTDOWN_WAIT, queued};

#[test]
fn a_full_queue_backpressures_without_dropping_records() {
    struct GatedSink(mpsc::Receiver<()>, mpsc::Sender<()>);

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
