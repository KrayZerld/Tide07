use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

use tracing_subscriber::fmt::MakeWriter;

pub const LOG_MAX_BYTES: u64 = 2 * 1024 * 1024;
pub const LOG_MAX_FILES: usize = 3;
const MAX_ENTRY: usize = 16 * 1024;
const MARKER: &[u8] = b" ... [truncated]\n";

fn bounded_entry(buf: &[u8], limit: usize) -> Vec<u8> {
    if buf.len() <= limit {
        return buf.to_vec();
    }
    let mut end = limit - MARKER.len();
    while end > 0 && buf[end] & 0xc0 == 0x80 {
        end -= 1;
    }
    let mut line = buf[..end].to_vec();
    line.extend_from_slice(MARKER);
    line
}

fn allow_missing(result: io::Result<()>) -> io::Result<()> {
    match result {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}

struct Inner {
    path: PathBuf,
    max_bytes: u64,
    max_files: usize,
    file: Option<File>,
    written: u64,
    retry_at: Option<Instant>,
}

impl Inner {
    fn open(path: PathBuf, max_bytes: u64, max_files: usize) -> io::Result<Self> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut inner = Self {
            path,
            max_bytes: max_bytes.max(1024),
            max_files: max_files.max(1),
            file: None,
            written: 0,
            retry_at: None,
        };
        inner.reopen()?;
        Ok(inner)
    }

    fn reopen(&mut self) -> io::Result<()> {
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)?;
        self.written = file.metadata()?.len();
        self.file = Some(file);
        Ok(())
    }

    fn backup_path(&self, index: usize) -> PathBuf {
        let mut os = self.path.as_os_str().to_os_string();
        os.push(format!(".{index}"));
        PathBuf::from(os)
    }

    fn rotate(&mut self) -> io::Result<()> {
        self.flush_inner()?;
        self.file.take();
        // Even with zero retained backups, keep the original until creation succeeds.
        let count = (self.max_files - 1).max(1);
        allow_missing(fs::remove_file(self.backup_path(count)))?;
        for idx in (1..count).rev() {
            allow_missing(fs::rename(self.backup_path(idx), self.backup_path(idx + 1)))?;
        }
        let backup = self.backup_path(1);
        allow_missing(fs::rename(&self.path, &backup))?;
        self.file = Some(
            OpenOptions::new()
                .create_new(true)
                .append(true)
                .open(&self.path)?,
        );
        self.written = 0;
        if self.max_files == 1 {
            allow_missing(fs::remove_file(backup))?;
        }
        Ok(())
    }

    fn write_entry(&mut self, buf: &[u8]) -> io::Result<()> {
        if self.file.is_none() {
            self.reopen()?;
        }
        if self.written.saturating_add(buf.len() as u64) > self.max_bytes
            && self.retry_at.is_none_or(|t| Instant::now() >= t)
        {
            self.retry_at = None;
            if let Err(err) = self.rotate() {
                self.retry_at = Some(Instant::now() + Duration::from_secs(30));
                eprintln!("log rotation failed, resuming append: {err}");
                self.reopen()?;
            }
        }
        let file = self
            .file
            .as_mut()
            .ok_or_else(|| io::Error::other("log file unavailable"))?;
        if let Err(err) = file.write_all(buf) {
            self.file = None;
            return Err(err);
        }
        self.written = self.written.saturating_add(buf.len() as u64);
        Ok(())
    }

    fn flush_inner(&mut self) -> io::Result<()> {
        if let Some(file) = self.file.as_mut() {
            file.flush()?;
        }
        Ok(())
    }
}

enum Message {
    Entry(Vec<u8>),
    Flush(mpsc::Sender<io::Result<()>>),
}

struct Worker {
    tx: Option<mpsc::SyncSender<Message>>,
    thread: Option<std::thread::JoinHandle<io::Result<()>>>,
}

impl Worker {
    fn shutdown(&mut self) -> io::Result<()> {
        self.tx.take();
        if let Some(thread) = self.thread.take() {
            thread
                .join()
                .map_err(|_| io::Error::other("log worker panicked"))??;
        }
        Ok(())
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.shutdown();
    }
}

#[derive(Clone)]
pub struct RotatingFileWriter {
    worker: Arc<Mutex<Option<Worker>>>,
    limit: usize,
}

impl RotatingFileWriter {
    pub fn open(path: impl AsRef<Path>, max_bytes: u64, max_files: usize) -> io::Result<Self> {
        let mut inner = Inner::open(path.as_ref().to_path_buf(), max_bytes, max_files)?;
        let limit = inner.max_bytes.min(MAX_ENTRY as u64) as usize;
        let (tx, rx) = mpsc::sync_channel(512);
        let thread = std::thread::Builder::new()
            .name("tide-file-log".into())
            .spawn(move || {
                for message in rx {
                    match message {
                        Message::Entry(line) => {
                            if let Err(err) = inner.write_entry(&line) {
                                eprintln!("log write failed: {err}");
                            }
                        }
                        Message::Flush(reply) => {
                            let _ = reply.send(inner.flush_inner());
                        }
                    }
                }
                inner.flush_inner()
            })?;
        Ok(Self {
            worker: Arc::new(Mutex::new(Some(Worker {
                tx: Some(tx),
                thread: Some(thread),
            }))),
            limit,
        })
    }

    pub fn flush_timeout(&self, timeout: Duration) -> io::Result<()> {
        let (reply, done) = mpsc::channel();
        {
            let worker = self.worker.lock().unwrap_or_else(|e| e.into_inner());
            let Some(tx) = worker.as_ref().and_then(|w| w.tx.clone()) else {
                return Ok(());
            };
            drop(worker);
            tx.try_send(Message::Flush(reply)).map_err(|err| match err {
                mpsc::TrySendError::Full(_) => {
                    io::Error::new(io::ErrorKind::TimedOut, "log queue full during flush")
                }
                mpsc::TrySendError::Disconnected(_) => io::ErrorKind::BrokenPipe.into(),
            })?;
        }
        done.recv_timeout(timeout).map_err(|err| match err {
            mpsc::RecvTimeoutError::Timeout => {
                io::Error::new(io::ErrorKind::TimedOut, "log flush timed out")
            }
            mpsc::RecvTimeoutError::Disconnected => io::ErrorKind::BrokenPipe.into(),
        })?
    }

    pub fn shutdown(&self) -> io::Result<()> {
        let worker = self.worker.lock().unwrap_or_else(|e| e.into_inner()).take();
        match worker {
            Some(mut worker) => worker.shutdown(),
            None => Ok(()),
        }
    }
}

impl Write for RotatingFileWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let line = bounded_entry(buf, self.limit);
        let worker = self.worker.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(tx) = worker.as_ref().and_then(|w| w.tx.as_ref()) {
            tx.try_send(Message::Entry(line)).map_err(|err| match err {
                mpsc::TrySendError::Full(_) => io::ErrorKind::WouldBlock,
                mpsc::TrySendError::Disconnected(_) => io::ErrorKind::BrokenPipe,
            })?;
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        let (reply, done) = mpsc::channel();
        {
            let worker = self.worker.lock().unwrap_or_else(|e| e.into_inner());
            let Some(tx) = worker.as_ref().and_then(|w| w.tx.clone()) else {
                return Ok(());
            };
            drop(worker);
            tx.send(Message::Flush(reply))
                .map_err(|_| io::ErrorKind::BrokenPipe)?;
        }
        done.recv().map_err(|_| io::ErrorKind::BrokenPipe)?
    }
}

impl<'a> MakeWriter<'a> for RotatingFileWriter {
    type Writer = Self;

    fn make_writer(&'a self) -> Self::Writer {
        self.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failed_rotation_preserves_original_and_backs_off() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("test.log");
        fs::write(&path, [b'a'; 1024]).unwrap();
        let mut inner = Inner::open(path.clone(), 1024, 3).unwrap();
        let blocked = inner.backup_path(2);
        fs::create_dir(&blocked).unwrap();
        inner.write_entry(b"one").unwrap();
        fs::remove_dir(blocked).unwrap();
        inner.write_entry(b"two").unwrap();
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "a".repeat(1024) + "onetwo"
        );
        inner.retry_at = Some(Instant::now());
        inner.write_entry(b"three").unwrap();
        assert_eq!(fs::read_to_string(path).unwrap(), "three");
        assert_eq!(fs::metadata(inner.backup_path(1)).unwrap().len(), 1030);
    }

    #[test]
    fn shutdown_drains_bounded_utf8_entries() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("test.log");
        let mut writer = RotatingFileWriter::open(&path, 1024, 3).unwrap();
        writer.write_all("🌊".repeat(2048).as_bytes()).unwrap();
        writer.write_all(b"end\n").unwrap();
        writer.shutdown().unwrap();
        let line = fs::read_to_string(tmp.path().join("test.log.1")).unwrap();
        assert!(line.len() <= 1024 && line.ends_with(" [truncated]\n"));
        assert_eq!(fs::read_to_string(path).unwrap(), "end\n");
    }

    #[test]
    fn rotates_and_keeps_at_most_max_files() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let log_path = tmp.path().join("logs").join("tide07.log");
        let writer = RotatingFileWriter::open(&log_path, 1024, 3).expect("open logger");

        let chunk = vec![b'a'; 600];
        for i in 0..8 {
            let mut w = writer.make_writer();
            w.write_all(format!("line-{i}:").as_bytes()).unwrap();
            w.write_all(&chunk).unwrap();
            w.write_all(b"\n").unwrap();
            w.flush().unwrap();
        }

        assert!(log_path.is_file());
        assert!(tmp.path().join("logs").join("tide07.log.1").is_file());
        assert!(tmp.path().join("logs").join("tide07.log.2").is_file());
        assert!(!tmp.path().join("logs").join("tide07.log.3").exists());
    }
}
