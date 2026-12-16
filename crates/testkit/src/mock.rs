//! A fake connector for the tests that need no database. One handler chooses the
//! answer of each statement, and the session keeps the usual transaction states.

use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use async_trait::async_trait;
use futures_util::future::BoxFuture;
use sqln_core::catalog::{Catalog, ColumnNote};
use sqln_core::sink::ResultSink;
use sqln_session::connector::{
    Canceller, Capabilities, CatalogRead, ConnectError, Connector, ExecError, ResetOutcome,
    Session, SessionContext, StatementEnd, TransactionCommand, TransactionState,
};
use sqln_sql::sql::Dialect;

/// A canceller that never answers: the default of the fake sessions.
pub struct NoCancel;

#[async_trait]
impl Canceller for NoCancel {
    async fn cancel(&self) -> Result<(), String> {
        Ok(())
    }
}

/// The answer of one statement. The handler receives the text and the sink.
pub type RunHandler = Arc<
    dyn Fn(String, ResultSink) -> BoxFuture<'static, Result<StatementEnd, ExecError>> + Send + Sync,
>;

/// What a connection attempt does.
#[derive(Clone)]
pub enum Connect {
    Works,
    /// The attempt fails with this reason.
    Refuses(String),
    /// The attempt fails because a DuckDB extension is missing, as a data file on the
    /// network needs. The application asks before it downloads the extension.
    NeedsExtension(sqln_session::connector::duckdb::Extension, String),
    /// The attempt never ends.
    Hangs,
}

/// The name of a relation, its columns, and a note for each column.
type NotedColumns = (String, Vec<String>, Vec<ColumnNote>);

struct Inner {
    /// A session can change it, as the MySQL mode `NO_BACKSLASH_ESCAPES` does.
    dialect: Mutex<Dialect>,
    /// The dialect that the first session reads from the server. Until then, the dialect
    /// is unknown.
    server_dialect: Mutex<Option<Dialect>>,
    connect: Mutex<Connect>,
    run: RunHandler,
    reset: Mutex<ResetOutcome>,
    opened: AtomicUsize,
    released: AtomicUsize,
    /// The statements that reached the sessions, in order.
    statements: Mutex<Vec<String>>,
    /// The count of the contexts that the sessions applied.
    contexts: AtomicUsize,
    /// The startup statements and the contexts, in order.
    setup_log: Mutex<Vec<String>>,
    /// The transaction commands that reached the sessions, in order.
    controls: Mutex<Vec<TransactionCommand>>,
    capabilities: Capabilities,
    catalog: Mutex<Catalog>,
    /// The columns of each relation, with a note for each column, by relation name.
    columns: Mutex<Vec<NotedColumns>>,
    /// The error of each `COMMIT`. The transaction ends anyway, as PostgreSQL ends it
    /// after a serialization failure or a deferred constraint at the commit.
    commit_error: Mutex<Option<String>>,
    /// A catalog read that never answers, as a server that stops answering.
    catalog_hangs: std::sync::atomic::AtomicBool,
    /// A cleanup that never ends, as a server that stops answering.
    reset_hangs: std::sync::atomic::AtomicBool,
    /// A state probe that cannot answer, as a server that stops answering after a statement.
    state_unknown: std::sync::atomic::AtomicBool,
}

/// A connector whose sessions answer what a handler chooses.
#[derive(Clone)]
pub struct MockConnector(Arc<Inner>);

impl MockConnector {
    pub fn new(dialect: Dialect, run: RunHandler) -> Self {
        Self::with_capabilities(dialect, run, Capabilities::default())
    }

    /// Builds a connector whose source reports these features.
    pub fn with_capabilities(
        dialect: Dialect,
        run: RunHandler,
        capabilities: Capabilities,
    ) -> Self {
        Self(Arc::new(Inner {
            dialect: Mutex::new(dialect),
            server_dialect: Mutex::new(None),
            connect: Mutex::new(Connect::Works),
            run,
            reset: Mutex::new(ResetOutcome::Clean),
            opened: AtomicUsize::new(0),
            released: AtomicUsize::new(0),
            statements: Mutex::new(Vec::new()),
            contexts: AtomicUsize::new(0),
            setup_log: Mutex::new(Vec::new()),
            controls: Mutex::new(Vec::new()),
            capabilities,
            catalog: Mutex::new(Catalog::default()),
            columns: Mutex::new(Vec::new()),
            commit_error: Mutex::new(None),
            catalog_hangs: std::sync::atomic::AtomicBool::new(false),
            reset_hangs: std::sync::atomic::AtomicBool::new(false),
            state_unknown: std::sync::atomic::AtomicBool::new(false),
        }))
    }

    /// Sets the catalog that the sessions read. The default catalog is empty.
    pub fn set_catalog(&self, catalog: Catalog) {
        *self.0.catalog.lock().unwrap() = catalog;
    }

    /// Sets the columns of a relation, with a note for each column.
    pub fn set_columns(&self, relation: &str, columns: Vec<String>, notes: Vec<ColumnNote>) {
        self.0
            .columns
            .lock()
            .unwrap()
            .push((relation.to_owned(), columns, notes));
    }

    /// Sets what a connection attempt does. A test may change it while it runs.
    pub fn when_connecting(&self, connect: Connect) {
        *self.0.connect.lock().unwrap() = connect;
    }

    /// Sets the answer of a reset.
    pub fn on_reset(&self, reset: ResetOutcome) {
        *self.0.reset.lock().unwrap() = reset;
    }

    /// Makes the cleanup of each session wait forever.
    pub fn hang_reset(&self) {
        self.0.reset_hangs.store(true, Ordering::SeqCst);
    }

    /// Makes each `COMMIT` fail with this message after the end of the transaction.
    pub fn fail_commit(&self, message: &str) {
        *self.0.commit_error.lock().unwrap() = Some(message.to_owned());
    }

    /// Makes each transaction state probe answer `Unknown`.
    pub fn lose_transaction_state(&self) {
        self.0.state_unknown.store(true, Ordering::SeqCst);
    }

    /// Makes each catalog read wait without an end.
    pub fn hang_catalog(&self) {
        self.0.catalog_hangs.store(true, Ordering::SeqCst);
    }

    /// The count of the connections that opened.
    pub fn opened(&self) -> usize {
        self.0.opened.load(Ordering::SeqCst)
    }

    /// The count of the releases.
    pub fn released(&self) -> usize {
        self.0.released.load(Ordering::SeqCst)
    }

    /// Changes the dialect, as a server mode that a session reads.
    pub fn set_dialect(&self, dialect: Dialect) {
        *self.0.dialect.lock().unwrap() = dialect;
    }

    /// Keeps the dialect unknown until a session opens, as the MySQL mode that a session
    /// reads from the server. The session then sets `dialect`.
    pub fn read_dialect_on_connect(&self, dialect: Dialect) {
        *self.0.server_dialect.lock().unwrap() = Some(dialect);
    }

    /// The statements that reached the sessions, in order.
    pub fn statements(&self) -> Vec<String> {
        self.0.statements.lock().unwrap().clone()
    }

    /// The count of the contexts that the sessions applied.
    pub fn contexts(&self) -> usize {
        self.0.contexts.load(Ordering::SeqCst)
    }

    /// The startup statements and the contexts (as `<context>`) that the sessions
    /// received, in order. A startup statement that holds `fail` fails.
    pub fn setup_log(&self) -> Vec<String> {
        self.0.setup_log.lock().unwrap().clone()
    }

    /// The transaction commands that reached the sessions, in order.
    pub fn controls(&self) -> Vec<TransactionCommand> {
        self.0.controls.lock().unwrap().clone()
    }
}

#[async_trait]
impl Connector for MockConnector {
    fn dialect(&self) -> Dialect {
        *self.0.dialect.lock().unwrap()
    }

    fn dialect_known(&self) -> bool {
        self.0.server_dialect.lock().unwrap().is_none()
    }

    fn capabilities(&self) -> Capabilities {
        self.0.capabilities
    }

    async fn connect(&self) -> Result<Box<dyn Session>, ConnectError> {
        let connect = self.0.connect.lock().unwrap().clone();
        match connect {
            Connect::Hangs => return std::future::pending().await,
            Connect::Refuses(reason) => return Err(ConnectError::new(reason)),
            Connect::NeedsExtension(extension, url) => {
                // As the DuckDB driver: the error shows the URL without its user
                // information and keeps the full URL for the size request.
                return Err(
                    match sqln_session::connector::duckdb::DataUrl::parse(&url) {
                        Ok(data) => ConnectError::missing_extension(extension, &data.url)
                            .extension_source(sqln_session::connector::target::Secret::new(
                                data.text(),
                            )),
                        Err(_) => ConnectError::missing_extension(extension, &url),
                    },
                );
            }
            Connect::Works => {}
        }
        if let Some(dialect) = self.0.server_dialect.lock().unwrap().take() {
            *self.0.dialect.lock().unwrap() = dialect;
        }
        self.0.opened.fetch_add(1, Ordering::SeqCst);
        Ok(Box::new(MockSession {
            inner: Arc::clone(&self.0),
            transaction: TransactionState::None,
        }))
    }

    async fn release(&self) {
        self.0.released.fetch_add(1, Ordering::SeqCst);
    }
}

struct MockSession {
    inner: Arc<Inner>,
    transaction: TransactionState,
}

#[async_trait]
impl Session for MockSession {
    fn canceller(&self) -> Arc<dyn Canceller> {
        Arc::new(NoCancel)
    }

    async fn apply_context(&mut self, _: &SessionContext) -> Result<(), ExecError> {
        self.inner.contexts.fetch_add(1, Ordering::SeqCst);
        self.inner
            .setup_log
            .lock()
            .unwrap()
            .push("<context>".to_owned());
        Ok(())
    }

    async fn run_setup(&mut self, sql: &str) -> Result<(), ExecError> {
        self.inner.setup_log.lock().unwrap().push(sql.to_owned());
        if sql.contains("fail") {
            return Err(ExecError::new(format!("{sql} refused")));
        }
        Ok(())
    }

    async fn run(&mut self, sql: &str, sink: ResultSink) -> Result<StatementEnd, ExecError> {
        self.inner.statements.lock().unwrap().push(sql.to_owned());
        (self.inner.run)(sql.to_owned(), sink).await
    }

    async fn transaction_state(&mut self) -> TransactionState {
        if self.inner.state_unknown.load(Ordering::SeqCst) {
            return TransactionState::Unknown;
        }
        self.transaction
    }

    async fn control(&mut self, command: TransactionCommand) -> Result<(), ExecError> {
        self.inner.controls.lock().unwrap().push(command);
        self.transaction = match command {
            TransactionCommand::Begin => TransactionState::Open,
            TransactionCommand::Commit | TransactionCommand::Rollback => TransactionState::None,
        };
        match self.inner.commit_error.lock().unwrap().clone() {
            Some(message) if command == TransactionCommand::Commit => Err(ExecError::new(message)),
            _ => Ok(()),
        }
    }

    async fn reset(&mut self) -> ResetOutcome {
        if self.inner.reset_hangs.load(Ordering::SeqCst) {
            std::future::pending::<()>().await;
        }
        *self.inner.reset.lock().unwrap()
    }
}

#[async_trait]
impl CatalogRead for MockSession {
    async fn read_catalog(&mut self) -> Result<Catalog, ExecError> {
        if self.inner.catalog_hangs.load(Ordering::SeqCst) {
            std::future::pending::<()>().await;
        }
        Ok(self.inner.catalog.lock().unwrap().clone())
    }

    async fn read_columns(
        &mut self,
        schema: &str,
        relation: &str,
    ) -> Result<Vec<String>, ExecError> {
        Ok(self.read_noted_columns(schema, relation).await?.0)
    }

    async fn read_noted_columns(
        &mut self,
        _: &str,
        relation: &str,
    ) -> Result<(Vec<String>, Vec<ColumnNote>), ExecError> {
        Ok(self
            .inner
            .columns
            .lock()
            .unwrap()
            .iter()
            .find(|(name, ..)| name == relation)
            .map(|(_, columns, notes)| (columns.clone(), notes.clone()))
            .unwrap_or_default())
    }
}
