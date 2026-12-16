//! The audit log of production connections: one JSON line for each statement that
//! runs on a connection marked as production, in the global folder.
//!
//! This file is data, not a diagnostic log: it holds the SQL of the statement. It is
//! off by default (`auditProduction`). A writer thread owns the file, so the interface
//! and the execution tasks never wait for the disk. Several instances use the file, so
//! a write only adds text at its end, and a rotation takes a lock.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use super::Root;
use super::file;

const MEBIBYTE: u64 = 1024 * 1024;
/// A larger file moves to `audit.jsonl.1` before the next write.
pub const FILE_LIMIT: u64 = 8 * MEBIBYTE;
/// The rotated files that stay beside the current one. The oldest one goes away when
/// a new rotation needs its name, so copy the files before that if you must keep them.
pub const FILES_KEPT: usize = 10;
/// A longer statement keeps its first bytes, and the line says so.
pub const STATEMENT_LIMIT: usize = 64 * 1024;
/// The wait of `flush` for the writer.
const FLUSH_WAIT: Duration = Duration::from_secs(5);
/// The records that one write holds at most.
const BATCH: usize = 256;

/// The path that ran the statement.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Source {
    /// A console, a table page, or a command of the interface, such as a signal to a
    /// session of the server.
    Interface,
    /// The MCP agent.
    Agent,
    /// `sqln --execute`.
    Batch,
    /// `sqln watch`.
    Watch,
    /// The changes of the data edit.
    Edit,
    /// An import.
    Import,
}

impl Source {
    pub fn name(self) -> &'static str {
        match self {
            Self::Interface => "interface",
            Self::Agent => "agent",
            Self::Batch => "batch",
            Self::Watch => "watch",
            Self::Edit => "edit",
            Self::Import => "import",
        }
    }
}

/// How the statement ended. The text of a database error stays out of the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Status {
    Ok,
    Error,
    /// A stop of the user, or the time limit.
    Cancelled,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Record {
    /// The seconds since the Unix epoch.
    pub at: u64,
    /// The name of the connection when the statement ran.
    pub connection: String,
    pub source: Source,
    pub sql: String,
    /// True when `sql` is the start of a longer statement.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub truncated: bool,
    pub status: Status,
    /// The rows that the statement returned or changed. Missing when it is unknown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rows: Option<u64>,
    pub elapsed_ms: u64,
}

impl Record {
    pub fn new(
        connection: &str,
        source: Source,
        sql: &str,
        status: Status,
        rows: Option<u64>,
        elapsed: Duration,
    ) -> Self {
        let (sql, truncated) = limit(sql);
        Self {
            at: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |elapsed| elapsed.as_secs()),
            connection: connection.to_owned(),
            source,
            sql,
            truncated,
            status,
            rows,
            elapsed_ms: u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX),
        }
    }
}

/// Cuts a statement at `STATEMENT_LIMIT` bytes, on a character boundary.
fn limit(sql: &str) -> (String, bool) {
    if sql.len() <= STATEMENT_LIMIT {
        return (sql.to_owned(), false);
    }
    let end = (0..=STATEMENT_LIMIT)
        .rev()
        .find(|at| sql.is_char_boundary(*at))
        .unwrap_or(0);
    (sql[..end].to_owned(), true)
}

/// Adds the line of a record to `lines`. JSON escapes the control characters of
/// the text, and this adds the C1 controls (`U+007F` to `U+009F`), so a terminal that
/// shows the file never reads a sequence from it.
pub fn push_line(lines: &mut Vec<u8>, record: &Record) {
    // A plain struct of text and numbers always has a JSON form.
    let Ok(json) = serde_json::to_string(record) else {
        return;
    };
    for character in json.chars() {
        if ('\u{7f}'..='\u{9f}').contains(&character) {
            lines.extend_from_slice(format!("\\u{:04x}", u32::from(character)).as_bytes());
        } else {
            let mut buffer = [0; 4];
            lines.extend_from_slice(character.encode_utf8(&mut buffer).as_bytes());
        }
    }
    lines.push(b'\n');
}

enum Message {
    Record(Record),
    Flush(Sender<()>),
}

/// The handle that an execution holds to record its statements. It names the
/// connection and the source of a batch statement.
#[derive(Clone, Debug)]
pub struct AuditSink {
    sender: Sender<Message>,
    connection: Arc<str>,
    batch: Source,
}

impl AuditSink {
    /// Returns the sink of a connection. Each statement records this name.
    #[must_use]
    pub fn for_connection(&self, name: &str) -> Self {
        Self {
            connection: Arc::from(name),
            ..self.clone()
        }
    }

    /// Returns the sink that names `source` for a run of the command line.
    #[must_use]
    pub fn for_batch(&self, source: Source) -> Self {
        Self {
            batch: source,
            ..self.clone()
        }
    }

    /// The source of a statement that the command line runs.
    pub fn batch_source(&self) -> Source {
        self.batch
    }

    /// Queues the record of a statement. A writer that stopped drops it.
    pub fn record(
        &self,
        source: Source,
        sql: &str,
        status: Status,
        rows: Option<u64>,
        elapsed: Duration,
    ) {
        let record = Record::new(&self.connection, source, sql, status, rows, elapsed);
        let _ = self.sender.send(Message::Record(record));
    }
}

/// The thread that writes the file. Records of any thread reach it by a sink.
pub struct AuditWriter {
    sender: Sender<Message>,
    error: Arc<Mutex<Option<String>>>,
}

impl AuditWriter {
    /// Starts the writer for the file of `root`.
    pub fn start(root: &Root) -> Self {
        let (sender, receiver) = mpsc::channel();
        let error = Arc::new(Mutex::new(None));
        let path = root.audit_file();
        let locks = root.locks_dir();
        let failure = error.clone();
        // A thread that cannot start leaves the sink without a reader: the records
        // drop, and the error tells why.
        if let Err(cause) = thread::Builder::new()
            .name("sqln-audit".to_owned())
            .spawn(move || serve(&receiver, &path, &locks, &failure))
        {
            *error.lock().unwrap_or_else(PoisonError::into_inner) = Some(cause.to_string());
        }
        Self { sender, error }
    }

    /// The sink of the writer, without a connection name.
    pub fn sink(&self) -> AuditSink {
        AuditSink {
            sender: self.sender.clone(),
            connection: Arc::from(""),
            batch: Source::Batch,
        }
    }

    /// Waits until the writer has written every record queued before this call.
    pub fn flush(&self) {
        let (done, wait) = mpsc::channel();
        if self.sender.send(Message::Flush(done)).is_ok() {
            let _ = wait.recv_timeout(FLUSH_WAIT);
        }
    }

    /// Returns the message of a write that failed, once. The records of that write
    /// are lost.
    pub fn take_error(&self) -> Option<String> {
        self.error
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
    }
}

impl Drop for AuditWriter {
    /// A closing application or command writes the records that it queued.
    fn drop(&mut self) {
        self.flush();
    }
}

fn serve(receiver: &Receiver<Message>, path: &Path, locks: &Path, error: &Mutex<Option<String>>) {
    // The writer stops when the last sink and the writer drop.
    while let Ok(first) = receiver.recv() {
        let mut lines = Vec::new();
        let mut acks = Vec::new();
        let mut next = Some(first);
        let mut count = 0;
        while let Some(message) = next.take() {
            match message {
                Message::Record(record) => {
                    push_line(&mut lines, &record);
                    count += 1;
                }
                Message::Flush(ack) => acks.push(ack),
            }
            if count < BATCH {
                next = receiver.try_recv().ok();
            }
        }
        if !lines.is_empty()
            && let Err(cause) = append(path, locks, &lines)
        {
            *error.lock().unwrap_or_else(PoisonError::into_inner) = Some(cause.to_string());
        }
        for ack in acks {
            let _ = ack.send(());
        }
    }
}

/// Writes whole lines at the end of the file in one write. A file at the limit
/// rotates first.
pub fn append(path: &Path, locks: &Path, lines: &[u8]) -> io::Result<()> {
    if fs::metadata(path).is_ok_and(|metadata| metadata.len() >= FILE_LIMIT) {
        rotate(path, locks)?;
    }
    file::open_private_append(path)?.write_all(lines)
}

fn rotated(path: &Path, number: usize) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(format!(".{number}"));
    PathBuf::from(name)
}

/// Moves the file to `.1`, and each rotated file to the next number. Another instance
/// can hold the lock, and then the other one rotates.
fn rotate(path: &Path, locks: &Path) -> io::Result<()> {
    let _lock = file::lock(&locks.join("audit.lock"))?;
    // Another instance can have rotated the file while this one waited for the lock.
    match fs::metadata(path) {
        Ok(metadata) if metadata.len() < FILE_LIMIT => return Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
        Ok(_) => {}
    }
    match fs::remove_file(rotated(path, FILES_KEPT)) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    for number in (1..FILES_KEPT).rev() {
        match fs::rename(rotated(path, number), rotated(path, number + 1)) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
            _ => {}
        }
    }
    fs::rename(path, rotated(path, 1))
}

/// Returns the records of the current file, the oldest first. A line that does not
/// read stays out, such as the rest of a write that a crash stopped.
pub fn load(root: &Root) -> Vec<Record> {
    let Ok(bytes) = fs::read(root.audit_file()) else {
        return Vec::new();
    };
    String::from_utf8_lossy(&bytes)
        .lines()
        .filter_map(|line| serde_json::from_str::<Record>(line).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotate_skips_when_another_instance_already_moved_the_file() {
        let dir = std::env::temp_dir().join(format!(
            "sqln-audit-race-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("audit.jsonl");
        let locks = dir.join("locks");
        fs::write(rotated(&path, 1), b"first\n").unwrap();
        fs::write(rotated(&path, FILES_KEPT), b"oldest\n").unwrap();

        rotate(&path, &locks).unwrap();
        assert_eq!(fs::read_to_string(rotated(&path, 1)).unwrap(), "first\n");
        assert_eq!(
            fs::read_to_string(rotated(&path, FILES_KEPT)).unwrap(),
            "oldest\n"
        );
        assert!(!rotated(&path, 2).exists());
        let _ = fs::remove_dir_all(&dir);
    }
}
