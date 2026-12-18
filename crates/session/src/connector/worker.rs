//! A session over a connection that blocks. One thread owns the connection and serves
//! the requests of the session in order. SQLite and DuckDB use it.

use std::sync::mpsc::{Receiver, Sender, channel};

use tokio::sync::oneshot;

use super::{ExecError, SessionContext, StatementEnd, TransactionCommand, TransactionState};
use crate::catalog::{Catalog, ColumnNote, ForeignKey};
use crate::sink::ResultSink;
use crate::sql::parameters::Parameter;
use crate::trace::{self, TraceContext};

type Reply<T> = oneshot::Sender<Result<T, ExecError>>;

/// The work of the thread that owns the connection. Each call receives the trace
/// context that the session set last.
pub trait Blocking {
    fn apply_context(
        &mut self,
        context: &SessionContext,
        trace: &Option<TraceContext>,
    ) -> Result<(), ExecError>;
    /// Runs one statement. The worker already traces the call.
    fn run(
        &mut self,
        sql: &str,
        parameters: &[Parameter],
        sink: ResultSink,
    ) -> Result<StatementEnd, ExecError>;
    /// Runs one statement of the startup SQL without a result.
    fn run_setup(&mut self, _sql: &str, _trace: &Option<TraceContext>) -> Result<(), ExecError> {
        Err(ExecError::new(crate::text::STARTUP_SQL_UNSUPPORTED))
    }
    fn transaction_state(&mut self) -> TransactionState;
    fn control(
        &mut self,
        command: TransactionCommand,
        trace: &Option<TraceContext>,
    ) -> Result<(), ExecError>;
    fn read_catalog(&mut self, trace: &Option<TraceContext>) -> Result<Catalog, ExecError>;
    fn read_columns(
        &mut self,
        schema: &str,
        relation: &str,
        trace: &Option<TraceContext>,
    ) -> Result<Vec<String>, ExecError>;
    /// The columns with their notes. A database without notes returns none.
    fn read_noted_columns(
        &mut self,
        schema: &str,
        relation: &str,
        trace: &Option<TraceContext>,
    ) -> Result<(Vec<String>, Vec<ColumnNote>), ExecError> {
        Ok((self.read_columns(schema, relation, trace)?, Vec::new()))
    }
    /// A database without foreign keys returns none.
    fn read_foreign_keys(
        &mut self,
        _schema: &str,
        _relation: &str,
        _trace: &Option<TraceContext>,
    ) -> Result<Vec<ForeignKey>, ExecError> {
        Ok(Vec::new())
    }
    /// A database without foreign keys returns none.
    fn read_referencing_keys(
        &mut self,
        _schema: &str,
        _relation: &str,
        _trace: &Option<TraceContext>,
    ) -> Result<Vec<ForeignKey>, ExecError> {
        Ok(Vec::new())
    }
}

/// The text of a transaction command.
pub fn control_sql(command: TransactionCommand) -> &'static str {
    match command {
        TransactionCommand::Begin => "BEGIN",
        TransactionCommand::Commit => "COMMIT",
        TransactionCommand::Rollback => "ROLLBACK",
    }
}

enum Request {
    Trace(Option<TraceContext>),
    Context(SessionContext, Reply<()>),
    Run(String, Vec<Parameter>, Box<ResultSink>, Reply<StatementEnd>),
    Setup(String, Reply<()>),
    TransactionState(oneshot::Sender<TransactionState>),
    Control(TransactionCommand, Reply<()>),
    Catalog(Reply<Catalog>),
    Columns(String, String, Reply<Vec<String>>),
    NotedColumns(String, String, Reply<(Vec<String>, Vec<ColumnNote>)>),
    ForeignKeys(String, String, Reply<Vec<ForeignKey>>),
    ReferencingKeys(String, String, Reply<Vec<ForeignKey>>),
}

/// The side of the thread. It moves into the thread that opens the connection.
pub struct Inbox(Receiver<Request>);

/// The side of the session. A send fails after the thread stops.
pub struct Worker {
    requests: Sender<Request>,
    /// The error text when the thread stopped, such as "The SQLite thread stopped.".
    stopped: &'static str,
}

/// Creates the two sides of a worker. `stopped` is the error of a stopped thread.
pub fn worker(stopped: &'static str) -> (Worker, Inbox) {
    let (requests, inbox) = channel();
    (Worker { requests, stopped }, Inbox(inbox))
}

impl Inbox {
    /// Serves the requests until the session drops its worker.
    pub fn serve(self, connection: &mut impl Blocking, mut trace: Option<TraceContext>) {
        while let Ok(request) = self.0.recv() {
            match request {
                Request::Trace(context) => trace = context,
                Request::Context(context, reply) => {
                    let _ = reply.send(connection.apply_context(&context, &trace));
                }
                Request::Run(sql, parameters, sink, reply) => {
                    let command = crate::sql::parameters::command(&sql, &parameters);
                    let _ = reply.send(trace::observe_blocking(&trace, command, || {
                        connection.run(&sql, &parameters, *sink)
                    }));
                }
                Request::Setup(sql, reply) => {
                    let _ = reply.send(connection.run_setup(&sql, &trace));
                }
                Request::TransactionState(reply) => {
                    let _ = reply.send(connection.transaction_state());
                }
                Request::Control(command, reply) => {
                    let _ = reply.send(connection.control(command, &trace));
                }
                Request::Catalog(reply) => {
                    let _ = reply.send(connection.read_catalog(&trace));
                }
                Request::Columns(schema, relation, reply) => {
                    let _ = reply.send(connection.read_columns(&schema, &relation, &trace));
                }
                Request::NotedColumns(schema, relation, reply) => {
                    let _ = reply.send(connection.read_noted_columns(&schema, &relation, &trace));
                }
                Request::ForeignKeys(schema, relation, reply) => {
                    let _ = reply.send(connection.read_foreign_keys(&schema, &relation, &trace));
                }
                Request::ReferencingKeys(schema, relation, reply) => {
                    let _ =
                        reply.send(connection.read_referencing_keys(&schema, &relation, &trace));
                }
            }
        }
    }
}

impl Worker {
    async fn ask<T>(&self, request: impl FnOnce(Reply<T>) -> Request) -> Result<T, ExecError> {
        let (reply, answer) = oneshot::channel();
        self.requests
            .send(request(reply))
            .map_err(|_| ExecError::new(self.stopped))?;
        answer.await.map_err(|_| ExecError::new(self.stopped))?
    }

    pub fn set_trace_context(&self, trace: Option<TraceContext>) {
        let _ = self.requests.send(Request::Trace(trace));
    }

    pub async fn apply_context(&self, context: &SessionContext) -> Result<(), ExecError> {
        self.ask(|reply| Request::Context(context.clone(), reply))
            .await
    }

    pub async fn run(
        &self,
        sql: &str,
        parameters: &[Parameter],
        sink: ResultSink,
    ) -> Result<StatementEnd, ExecError> {
        self.ask(|reply| Request::Run(sql.to_owned(), parameters.to_vec(), Box::new(sink), reply))
            .await
    }

    pub async fn run_setup(&self, sql: &str) -> Result<(), ExecError> {
        self.ask(|reply| Request::Setup(sql.to_owned(), reply))
            .await
    }

    /// A stopped thread leaves the state unknown.
    pub async fn transaction_state(&self) -> TransactionState {
        let (reply, answer) = oneshot::channel();
        if self
            .requests
            .send(Request::TransactionState(reply))
            .is_err()
        {
            return TransactionState::Unknown;
        }
        answer.await.unwrap_or(TransactionState::Unknown)
    }

    pub async fn control(&self, command: TransactionCommand) -> Result<(), ExecError> {
        self.ask(|reply| Request::Control(command, reply)).await
    }

    pub async fn read_catalog(&self) -> Result<Catalog, ExecError> {
        self.ask(Request::Catalog).await
    }

    pub async fn read_columns(
        &self,
        schema: &str,
        relation: &str,
    ) -> Result<Vec<String>, ExecError> {
        self.ask(|reply| Request::Columns(schema.to_owned(), relation.to_owned(), reply))
            .await
    }

    pub async fn read_noted_columns(
        &self,
        schema: &str,
        relation: &str,
    ) -> Result<(Vec<String>, Vec<ColumnNote>), ExecError> {
        self.ask(|reply| Request::NotedColumns(schema.to_owned(), relation.to_owned(), reply))
            .await
    }

    pub async fn read_foreign_keys(
        &self,
        schema: &str,
        relation: &str,
    ) -> Result<Vec<ForeignKey>, ExecError> {
        self.ask(|reply| Request::ForeignKeys(schema.to_owned(), relation.to_owned(), reply))
            .await
    }

    pub async fn read_referencing_keys(
        &self,
        schema: &str,
        relation: &str,
    ) -> Result<Vec<ForeignKey>, ExecError> {
        self.ask(|reply| Request::ReferencingKeys(schema.to_owned(), relation.to_owned(), reply))
            .await
    }
}
