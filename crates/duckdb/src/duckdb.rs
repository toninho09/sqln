//! DuckDB connector. `duckdb` is synchronous, so each session owns one thread.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;

use async_trait::async_trait;
use duckdb::Connection;
use tokio::sync::{Mutex, oneshot};

use super::{ConnectError, Connector, Session, TransactionState};
use crate::connector::duckdb::*;
use crate::connector::worker::worker;
use crate::sql::Dialect;
use crate::trace::TraceContext;

mod cells;
mod connect;
mod error;
mod session;

use cells::*;
use connect::*;
pub use connect::{extension_installed, install_extension};
use error::*;
use session::*;

const MAIN_SCHEMA: &str = "main";

pub struct DuckdbConnector {
    target: DuckdbTarget,
    /// The thread that owns the database. Every session clones the owner connection, so all
    /// of them share one instance: a second `Connection::open` of the same file would make
    /// an isolated instance, and a write of one would not reach the other.
    owner: Mutex<Option<Owner>>,
}

struct Owner {
    id: u64,
    requests: Sender<OwnerRequest>,
}

/// The owner that one call uses: its identity and its channel. A sender has no stable
/// comparison, so the identity is a number.
#[derive(Clone)]
struct OwnerHandle {
    id: u64,
    requests: Sender<OwnerRequest>,
}

/// Gives each owner thread its identity.
static NEXT_OWNER_ID: AtomicU64 = AtomicU64::new(1);

enum OwnerRequest {
    /// Returns a connection that shares the database of the owner.
    Clone(oneshot::Sender<Result<Connection, ConnectError>>),
}

impl DuckdbConnector {
    pub fn new(target: DuckdbTarget) -> Self {
        Self {
            target,
            owner: Mutex::new(None),
        }
    }

    /// Returns the owner that serves the calls, and starts its thread on the first call.
    /// The lock spans the open, so a second caller waits for the first one instead of
    /// opening the file again: two opens of one file race for its lock.
    async fn owner(&self) -> Result<OwnerHandle, ConnectError> {
        let mut owner = self.owner.lock().await;
        if let Some(owner) = owner.as_ref() {
            return Ok(OwnerHandle {
                id: owner.id,
                requests: owner.requests.clone(),
            });
        }
        let target = self.target.clone();
        let (requests, inbox) = channel();
        let (opened, wait_opened) = oneshot::channel();
        thread::Builder::new()
            .name("duckdb-owner".to_owned())
            .spawn(move || {
                let connection = match open(&target) {
                    Ok(connection) => connection,
                    Err(error) => {
                        let _ = opened.send(Err(error));
                        return;
                    }
                };
                let _ = opened.send(Ok(()));
                serve_owner(&connection, &inbox);
            })
            .map_err(|error| ConnectError::new(error.to_string()))?;
        // The first connection reports a failure of the open, and no owner stays then.
        wait_opened.await.map_err(|_| thread_stopped())??;
        let id = NEXT_OWNER_ID.fetch_add(1, Ordering::Relaxed);
        *owner = Some(Owner {
            id,
            requests: requests.clone(),
        });
        Ok(OwnerHandle { id, requests })
    }

    /// Returns a connection that shares the database of the connector. The owner thread
    /// is the only holder of the database, so a file clears a dead owner and starts a
    /// new one once. A database in memory dies with its thread: a restart would hand out
    /// an empty database without a word, so it keeps the failure.
    async fn connection(&self) -> Result<Connection, ConnectError> {
        let memory = self.target.is_memory();
        for _ in 0..2 {
            let handle = self.owner().await?;
            let (reply, answer) = oneshot::channel();
            if handle.requests.send(OwnerRequest::Clone(reply)).is_ok() {
                return answer.await.map_err(|_| thread_stopped())?;
            }
            if memory {
                return Err(thread_stopped());
            }
            let mut owner = self.owner.lock().await;
            // Another caller can start a new owner first. That one stays.
            if owner.as_ref().is_some_and(|entry| entry.id == handle.id) {
                *owner = None;
            }
        }
        Err(thread_stopped())
    }
}

/// The error of a DuckDB thread that no longer answers.
fn thread_stopped() -> ConnectError {
    ConnectError::new("The DuckDB thread stopped.".to_owned())
}

/// Runs in the owner thread. It ends when the connector drops the sender.
fn serve_owner(connection: &Connection, inbox: &Receiver<OwnerRequest>) {
    while let Ok(request) = inbox.recv() {
        match request {
            OwnerRequest::Clone(reply) => {
                let clone = connection
                    .try_clone()
                    .map_err(|error| ConnectError::new(error.to_string()));
                let _ = reply.send(clone);
            }
        }
    }
}

#[async_trait]
impl Connector for DuckdbConnector {
    fn dialect(&self) -> Dialect {
        Dialect::DuckDb
    }

    fn capabilities(&self) -> super::Capabilities {
        super::Capabilities {
            // `main`, plus the schemas that a user creates.
            namespace: super::Namespace::Schema,
            parameters: true,
            // A table tab edits rows through a key, and the compare read that finds the
            // key is not part of this connector yet.
            data_edit: false,
            single_session: self.target.is_memory(),
            startup_sql: true,
            ..super::Capabilities::default()
        }
    }

    async fn connect(&self) -> Result<Box<dyn Session>, ConnectError> {
        self.connect_traced(None).await
    }

    async fn connect_traced(
        &self,
        trace: Option<TraceContext>,
    ) -> Result<Box<dyn Session>, ConnectError> {
        let memory = self.target.is_memory();
        let database = self.connection().await?;
        let (opened, wait_opened) = oneshot::channel();
        let (worker, inbox) = worker(THREAD_STOPPED);
        let opening_trace = trace.clone();
        thread::Builder::new()
            .name("duckdb-session".to_owned())
            .spawn(move || {
                // The clone ran no statement, so its current database names the catalog
                // of the connection. `SET schema` changes the current database of a
                // session later, and the catalog read needs the name that stays.
                let current: String =
                    match database.query_row("SELECT current_database()", [], |row| row.get(0)) {
                        Ok(current) => current,
                        Err(error) => {
                            let _ = opened.send(Err(ConnectError::new(error.to_string())));
                            return;
                        }
                    };
                let _ = opened.send(Ok(database.interrupt_handle()));
                let mut thread = DuckdbThread {
                    conn: &database,
                    database: current,
                    // The connection cannot report its transaction state, so the
                    // thread keeps it.
                    transaction: TransactionState::None,
                };
                inbox.serve(&mut thread, opening_trace);
            })
            .map_err(|error| ConnectError::new(error.to_string()))?;
        let interrupt = wait_opened
            .await
            .map_err(|_| ConnectError::new(THREAD_STOPPED.to_owned()))??;
        Ok(Box::new(DuckdbSession {
            worker,
            interrupt: Arc::new(Interrupt(interrupt)),
            memory,
            read_only: self.target.read_only,
            read_only_target: self.target.read_only,
            trace,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sql::quote_literal;

    fn temp_path(name: &str) -> std::path::PathBuf {
        let folder = std::env::temp_dir().join(format!(
            "sqln-duckdb-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|time| time.as_nanos())
                .unwrap_or_default()
        ));
        std::fs::create_dir_all(&folder).unwrap();
        folder.join(name)
    }

    #[test]
    fn a_compressed_csv_file_opens_as_a_view() {
        let path = temp_path("sales.csv.gz");
        let connection = Connection::open_in_memory().unwrap();
        connection
            .execute_batch(&format!(
                "COPY (SELECT 1 AS id, 'a' AS name UNION ALL SELECT 2, 'b') TO {} (FORMAT CSV, HEADER)",
                quote_literal(path.to_str().unwrap(), Dialect::DuckDb)
            ))
            .unwrap();
        let target = DuckdbTarget {
            source: DuckdbSource::Data(path.clone()),
            allow_create: false,
            read_only: true,
            storage: None,
        };
        let connection = open(&target).unwrap();
        let count: i64 = connection
            .query_row("SELECT count(*) FROM sales", [], |row| row.get(0))
            .unwrap();
        assert_eq!(count, 2);
        let names: Vec<String> = connection
            .prepare("SELECT name FROM sales ORDER BY id")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        assert_eq!(names, ["a", "b"]);
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn the_state_of_an_extension_tells_installed_and_loaded() {
        let connection = Connection::open_in_memory().unwrap();
        assert_eq!(
            extension_state(&connection, "parquet").unwrap(),
            (true, true)
        );
        assert_eq!(
            extension_state(&connection, "no_such_extension").unwrap(),
            (false, false)
        );
        assert!(extension_installed(Extension::Httpfs).is_ok());
    }

    #[test]
    fn a_missing_extension_fails_the_connection_with_its_marker() {
        let error = ConnectError::missing_extension(Extension::Azure, "https://example.test/a.csv");
        assert_eq!(
            error.message,
            "The DuckDB extension azure is not installed. SQLN needs it to read https://example.test/a.csv."
        );
        assert_eq!(
            error.extension_missing.map(|m| m.extension),
            Some(Extension::Azure)
        );
        assert!(ConnectError::new("x").extension_missing.is_none());
    }
}
