//! MongoDB connector over the official driver. Each statement of the shell subset is one
//! database command. A connector keeps one client, and the client keeps the
//! connections, so a session is only the database of a console and its read rule.
//! MongoDB has no transactions here.

mod convert;
mod options;

use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use futures_util::stream::FuturesUnordered;
use futures_util::{StreamExt as _, TryStreamExt as _};
use mongodb::Client;
use mongodb::action::Action as _;
use mongodb::bson::{Bson, Document, doc};
use mongodb::error::{Error as DriverError, ErrorKind as DriverKind, WriteFailure};
use mongodb::options::{SelectionCriteria, ServerAddress};
use tokio::sync::OnceCell;
use tokio::time::timeout;

use crate::catalog::{Catalog, Columns, Relation, RelationKind, Schema};
use crate::connector::fix::network_fix;
use crate::connector::target::NetworkTarget;
use crate::connector::{
    Canceller, Capabilities, CatalogRead, ConnectError, Connector, ErrorKind, ExecError, Fix,
    Namespace, ResetOutcome, Session, SessionContext, StatementEnd, TransactionCommand,
    TransactionState, check_stop, describe,
};
use crate::grid::{RowWriter, Value as Cell};
use crate::sink::{Flow, ResultSink};
use crate::sql::Dialect;
use crate::text;
use crate::trace::{self, TraceContext};
use sqln_mongodb_lang::{
    self as shell, Command, DOCUMENT_COLUMN, Output, Target, VALUE_COLUMN, is_read,
};

pub use convert::{document as bson_document, json};

/// The database of a console when the connection names none, as in `mongosh`.
pub const DEFAULT_DATABASE: &str = "test";

/// A call of the canceller that gets no answer in this time fails.
const CANCEL_LIMIT: Duration = Duration::from_secs(5);

pub struct MongoConnector {
    target: NetworkTarget,
    client: OnceCell<Client>,
}

impl MongoConnector {
    pub fn new(target: NetworkTarget) -> Self {
        Self {
            target,
            client: OnceCell::new(),
        }
    }
}

/// The error of a connection attempt. A refused password asks for another password.
fn connect_error(error: &DriverError, target: &NetworkTarget) -> ConnectError {
    let refused = match &*error.kind {
        DriverKind::Authentication { .. } => true,
        DriverKind::Command(command) => command.code == 18,
        _ => false,
    };
    if refused {
        return ConnectError::refused_password(text::MONGODB_REFUSED);
    }
    ConnectError::new(describe(error))
        .kind(ErrorKind::Connection)
        .fix(network_fix(error, &target.address))
}

#[async_trait]
impl Connector for MongoConnector {
    fn dialect(&self) -> Dialect {
        Dialect::Mongodb
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            namespace: Namespace::Database,
            transactions: false,
            table_filters: true,
            data_edit: false,
            parameters: false,
            single_session: false,
        }
    }

    async fn connect(&self) -> Result<Box<dyn Session>, ConnectError> {
        let client = self
            .client
            .get_or_try_init(|| options::client(&self.target))
            .await?
            .clone();
        // The driver connects only at the first command, so the check finds a bad password.
        client
            .database("admin")
            .run_command(doc! {"ping": 1})
            .await
            .map_err(|error| connect_error(&error, &self.target))?;
        let database = self
            .target
            .database
            .clone()
            .unwrap_or_else(|| DEFAULT_DATABASE.to_owned());
        Ok(Box::new(MongoSession {
            canceller: Arc::new(MongoCanceller {
                client: client.clone(),
                running: Mutex::default(),
            }),
            client,
            start_database: database.clone(),
            database,
            read_only: false,
            trace: None,
        }))
    }
}

/// Matches a comment that starts with the key, alone or before the text of the user.
/// The key has only letters, digits, and `-`, so it needs no escape.
fn comment_pattern(key: &str) -> Document {
    doc! {"$regex": format!("^{key}( |$)")}
}

/// Stops the command in progress: it finds the operation by its comment and kills it.
/// A user can kill an own operation without a special role.
struct MongoCanceller {
    client: Client,
    running: Mutex<Option<String>>,
}

impl MongoCanceller {
    fn running(&self) -> std::sync::MutexGuard<'_, Option<String>> {
        self.running
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Returns the members that the driver can reach now. The driver gives each of them
    /// to the predicate when it selects the member of the `ping`.
    async fn members(&self) -> Result<HashSet<ServerAddress>, DriverError> {
        let found = Arc::new(Mutex::new(HashSet::new()));
        let seen = found.clone();
        let all = SelectionCriteria::Predicate(Arc::new(move |server| {
            seen.lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .insert(server.address().clone());
            true
        }));
        self.client
            .database("admin")
            .run_command(doc! {"ping": 1})
            .selection_criteria(all)
            .await?;
        let mut found = found
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        Ok(std::mem::take(&mut *found))
    }

    /// Kills the operation. The read preference chooses the member of a read, so the
    /// search asks all the members at the same time and ends at the first kill. A member
    /// that does not answer cannot delay the others.
    async fn kill(&self, key: &str) -> Result<(), DriverError> {
        let mut searches: FuturesUnordered<_> = self
            .members()
            .await?
            .into_iter()
            .map(|member| self.kill_on(member, key))
            .collect();
        let mut failure = None;
        while let Some(result) = searches.next().await {
            match result {
                Ok(true) => return Ok(()),
                Ok(false) => {}
                Err(error) => failure = Some(error),
            }
        }
        failure.map_or(Ok(()), Err)
    }

    /// Kills the operation on one member. It returns false when the member does not run it.
    async fn kill_on(&self, member: ServerAddress, key: &str) -> Result<bool, DriverError> {
        let member =
            SelectionCriteria::Predicate(Arc::new(move |server| *server.address() == member));
        let admin = self.client.database("admin");
        let operations: Vec<Document> = admin
            .aggregate([
                doc! {"$currentOp": {"allUsers": false, "idleConnections": false}},
                doc! {"$match": {"command.comment": comment_pattern(key)}},
            ])
            .selection_criteria(member.clone())
            .await?
            .try_collect()
            .await?;
        for operation in &operations {
            if let Some(id) = operation.get("opid") {
                admin
                    .run_command(doc! {"killOp": 1, "op": id.clone()})
                    .selection_criteria(member.clone())
                    .await?;
            }
        }
        Ok(!operations.is_empty())
    }
}

#[async_trait]
impl Canceller for MongoCanceller {
    async fn cancel(&self) -> Result<(), String> {
        let key = self.running().clone();
        let Some(key) = key else {
            return Ok(());
        };
        match timeout(CANCEL_LIMIT, self.kill(&key)).await {
            Ok(Ok(())) => Ok(()),
            Ok(Err(error)) => Err(describe(&error)),
            Err(_) => Err(text::MONGODB_CANCELED.to_owned()),
        }
    }
}

struct MongoSession {
    client: Client,
    canceller: Arc<MongoCanceller>,
    /// The database of the connection. A cleanup returns to it.
    start_database: String,
    database: String,
    read_only: bool,
    trace: Option<TraceContext>,
}

/// The kind of a command error, from its code.
fn code_kind(code: i32) -> ErrorKind {
    match code {
        18 => ErrorKind::Auth,
        13 => ErrorKind::Permission,
        11601 | 11600 | 175 | 237 => ErrorKind::Canceled,
        50 => ErrorKind::Timeout,
        2 | 9 | 14 | 59 | 40415 => ErrorKind::Syntax,
        _ => ErrorKind::Other,
    }
}

fn exec_error(error: &DriverError) -> ExecError {
    let kind = match &*error.kind {
        DriverKind::Command(command) => code_kind(command.code),
        DriverKind::Write(WriteFailure::WriteError(write)) => code_kind(write.code),
        DriverKind::Write(WriteFailure::WriteConcernError(concern)) => code_kind(concern.code),
        DriverKind::Authentication { .. } => ErrorKind::Auth,
        DriverKind::ServerSelection { .. }
        | DriverKind::Io(_)
        | DriverKind::ConnectionPoolCleared { .. }
        | DriverKind::DnsResolve { .. } => ErrorKind::Connection,
        DriverKind::InvalidArgument { .. } => ErrorKind::Syntax,
        _ => ErrorKind::Other,
    };
    let message = match &*error.kind {
        DriverKind::Command(command) => format!(
            "{} ({}): {}",
            command.code_name, command.code, command.message
        ),
        _ => describe(error),
    };
    ExecError::with_kind(kind, message)
}

/// Returns the first write error of a write answer, with the count of the documents that
/// the write changed. A write answers `ok: 1` also when a document fails.
fn write_error(command: &Command, reply: &Document) -> Option<ExecError> {
    let failure = match reply.get("writeErrors") {
        Some(Bson::Array(errors)) => errors.first().and_then(Bson::as_document),
        _ => None,
    }
    .or_else(|| reply.get_document("writeConcernError").ok())?;
    let code = failure
        .get("code")
        .and_then(|code| match code {
            Bson::Int32(code) => Some(*code),
            Bson::Int64(code) => i32::try_from(*code).ok(),
            _ => None,
        })
        .unwrap_or_default();
    let message = failure.get_str("errmsg").unwrap_or_default();
    let name = failure.get_str("codeName").unwrap_or_default();
    let mut count = match reply.get("writeErrors") {
        Some(Bson::Array(errors)) if errors.len() > 1 => {
            format!(" {} documents failed.", errors.len())
        }
        _ => String::new(),
    };
    if matches!(command.name(), "insert" | "update" | "delete") {
        count.push_str(&format!(" Documents changed: {}.", changed(command, reply)));
    }
    Some(ExecError::with_kind(
        code_kind(code),
        format!("{name} ({code}): {message}{count}"),
    ))
}

fn count_of(reply: &Document, key: &str) -> u64 {
    match reply.get(key) {
        Some(Bson::Int32(number)) => u64::try_from(*number).unwrap_or_default(),
        Some(Bson::Int64(number)) => u64::try_from(*number).unwrap_or_default(),
        Some(Bson::Double(number)) if *number >= 0.0 => {
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let count = *number as u64;
            count
        }
        _ => 0,
    }
}

/// The count of changed documents of a write answer.
fn changed(command: &Command, reply: &Document) -> u64 {
    if command.name() == "update" {
        let upserted = match reply.get("upserted") {
            Some(Bson::Array(items)) => items.len() as u64,
            _ => 0,
        };
        count_of(reply, "nModified") + upserted
    } else {
        count_of(reply, "n")
    }
}

async fn push_value(sink: &mut ResultSink, value: &Bson) -> Flow {
    let mut row = RowWriter::default();
    convert::push_cell(&mut row, value);
    sink.push(row.finish()).await
}

async fn push_document(sink: &mut ResultSink, document: &Document) -> Flow {
    let mut row = RowWriter::default();
    row.push(Cell::Text(&convert::json(document)));
    sink.push(row.finish()).await
}

impl MongoSession {
    fn database_of(&self, target: &Target) -> String {
        match target {
            Target::Current => self.database.clone(),
            Target::Named(name) => name.clone(),
            Target::Admin => "admin".to_owned(),
        }
    }

    /// Runs one command and writes its answer. It returns the columns flag and the
    /// count of changed documents.
    async fn execute(
        &self,
        command: Command,
        sink: &mut ResultSink,
    ) -> Result<(bool, Option<u64>), ExecError> {
        let mut body = convert::document(&command.body)
            .map_err(|message| ExecError::with_kind(ErrorKind::Syntax, message))?;
        check_stop(sink)?;
        // The canceller finds the operation by the key at the start of this comment. The
        // text of a comment of the user follows the key.
        let key = format!("sqln-{}", uuid::Uuid::new_v4());
        let comment = match body.get("comment") {
            Some(Bson::String(text)) => format!("{key} {text}"),
            Some(other) => format!("{key} {other}"),
            None => key.clone(),
        };
        body.insert("comment", comment.clone());
        let database = self.client.database(&self.database_of(&command.target));
        // The driver does not apply the read preference of the connection to a command.
        // A write always goes to the primary.
        let criteria = database
            .selection_criteria()
            .filter(|_| is_read(&command))
            .cloned();
        *self.canceller.running() = Some(key);
        let result = match command.output {
            Output::Cursor | Output::Names | Output::CursorCount => {
                let mut run = database
                    .run_cursor_command(body)
                    .optional(criteria, |run, criteria| run.selection_criteria(criteria));
                run = run.comment(Bson::String(comment));
                match run.await {
                    Ok(cursor) => read_cursor(cursor, command.output, sink).await,
                    Err(error) => Err(exec_error(&error)),
                }
            }
            _ => match database
                .run_command(body)
                .optional(criteria, |run, criteria| run.selection_criteria(criteria))
                .await
            {
                Ok(reply) => write_reply(&command, &reply, sink).await,
                Err(error) => Err(exec_error(&error)),
            },
        };
        *self.canceller.running() = None;
        result
    }
}

/// Reads a cursor until its end or until the sink stops. A dropped cursor asks the
/// server to close it.
async fn read_cursor(
    mut cursor: mongodb::Cursor<Document>,
    output: Output,
    sink: &mut ResultSink,
) -> Result<(bool, Option<u64>), ExecError> {
    if output == Output::CursorCount {
        let first = cursor
            .try_next()
            .await
            .map_err(|error| exec_error(&error))?;
        let count = first
            .and_then(|document| document.get("n").cloned())
            .unwrap_or(Bson::Int32(0));
        sink.set_columns(vec![VALUE_COLUMN.to_owned()]).await;
        push_value(sink, &count).await;
        return Ok((true, None));
    }
    let column = if output == Output::Names {
        VALUE_COLUMN
    } else {
        DOCUMENT_COLUMN
    };
    sink.set_columns(vec![column.to_owned()]).await;
    while let Some(document) = cursor
        .try_next()
        .await
        .map_err(|error| exec_error(&error))?
    {
        let flow = if output == Output::Names {
            let name = document.get("name").cloned().unwrap_or(Bson::Null);
            push_value(sink, &name).await
        } else {
            push_document(sink, &document).await
        };
        if flow != Flow::Continue {
            break;
        }
    }
    Ok((true, None))
}

/// Writes the answer of a command without a cursor.
async fn write_reply(
    command: &Command,
    reply: &Document,
    sink: &mut ResultSink,
) -> Result<(bool, Option<u64>), ExecError> {
    match command.output {
        Output::Write => {
            if let Some(error) = write_error(command, reply) {
                return Err(error);
            }
            Ok((false, Some(changed(command, reply))))
        }
        Output::Count => {
            sink.set_columns(vec![VALUE_COLUMN.to_owned()]).await;
            push_value(sink, reply.get("n").unwrap_or(&Bson::Int32(0))).await;
            Ok((true, None))
        }
        Output::Values | Output::DatabaseNames => {
            sink.set_columns(vec![VALUE_COLUMN.to_owned()]).await;
            let key = if command.output == Output::Values {
                "values"
            } else {
                "databases"
            };
            if let Some(Bson::Array(items)) = reply.get(key) {
                for item in items {
                    let value = match (command.output, item) {
                        (Output::DatabaseNames, Bson::Document(database)) => {
                            database.get("name").cloned().unwrap_or(Bson::Null)
                        }
                        _ => item.clone(),
                    };
                    if push_value(sink, &value).await != Flow::Continue {
                        break;
                    }
                }
            }
            Ok((true, None))
        }
        Output::Reply | Output::Cursor | Output::Names | Output::CursorCount => {
            // `runCommand` can run a write too.
            if let Some(error) = write_error(command, reply) {
                return Err(error);
            }
            sink.set_columns(vec![DOCUMENT_COLUMN.to_owned()]).await;
            push_document(sink, reply).await;
            Ok((true, None))
        }
    }
}

/// The relation of a collection. The explorer hides the `system.` collections of the
/// server, such as `system.views`; a command can still read them.
fn relation(document: &Document) -> Option<Relation> {
    let name = document.get_str("name").ok()?.to_owned();
    if name.starts_with("system.") {
        return None;
    }
    let kind = if document.get_str("type").ok() == Some("view") {
        RelationKind::View
    } else {
        RelationKind::Table
    };
    Some(Relation {
        name,
        kind,
        columns: Columns::NotLoaded,
        ..Relation::default()
    })
}

impl MongoSession {
    async fn observed<T>(
        &self,
        command: &str,
        future: impl Future<Output = Result<T, DriverError>>,
    ) -> Result<T, ExecError> {
        trace::observe(self.trace.clone(), command, future)
            .await
            .map_err(|error| exec_error(&error))
    }

    /// Lists the databases that the user can read. Without the right, the list holds
    /// only the database of the session.
    async fn database_names(&self) -> Result<Vec<String>, ExecError> {
        let reply = self
            .observed(
                "db.adminCommand({listDatabases: 1, nameOnly: true, authorizedDatabases: true})",
                self.client
                    .database("admin")
                    .run_command(
                        doc! {"listDatabases": 1, "nameOnly": true, "authorizedDatabases": true},
                    )
                    .into_future(),
            )
            .await;
        let mut names: Vec<String> = match reply {
            Ok(reply) => match reply.get("databases") {
                Some(Bson::Array(items)) => items
                    .iter()
                    .filter_map(|item| item.as_document()?.get_str("name").ok())
                    .map(str::to_owned)
                    .collect(),
                _ => Vec::new(),
            },
            Err(error) if error.kind == ErrorKind::Permission => Vec::new(),
            Err(error) => return Err(error),
        };
        // An empty database is not on the list until it has a collection.
        if !names.contains(&self.database) {
            names.push(self.database.clone());
        }
        names.sort();
        Ok(names)
    }

    async fn collections(&self, database: &str) -> Result<Vec<Relation>, ExecError> {
        let run = async {
            self.client
                .database(database)
                .run_cursor_command(
                    doc! {"listCollections": 1, "nameOnly": true, "authorizedCollections": true},
                )
                .await?
                .try_collect::<Vec<Document>>()
                .await
        };
        let documents = self
            .observed(
                &format!(
                    "db.getSiblingDB({}).getCollectionNames()",
                    shell::json_string(database)
                ),
                run,
            )
            .await?;
        let mut relations: Vec<Relation> = documents.iter().filter_map(relation).collect();
        relations.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(relations)
    }
}

#[async_trait]
impl Session for MongoSession {
    fn set_trace_context(&mut self, trace: Option<TraceContext>) {
        self.trace = trace;
    }

    fn canceller(&self) -> Arc<dyn Canceller> {
        self.canceller.clone()
    }

    async fn apply_context(&mut self, context: &SessionContext) -> Result<(), ExecError> {
        self.read_only = context.read_only;
        if let Some(database) = &context.schema {
            self.database.clone_from(database);
        }
        Ok(())
    }

    async fn run(&mut self, sql: &str, mut sink: ResultSink) -> Result<StatementEnd, ExecError> {
        let command = shell::parse_command(sql).map_err(|error| {
            ExecError::with_kind(ErrorKind::Syntax, error.message).at(Some(error.offset))
        })?;
        if self.read_only && !is_read(&command) {
            return Err(
                ExecError::with_kind(ErrorKind::Permission, text::MONGODB_READ_ONLY)
                    .fix(Some(Fix::ReadOnly)),
            );
        }
        let reads = is_read(&command);
        let result =
            trace::observe(self.trace.clone(), sql, self.execute(command, &mut sink)).await;
        if !reads
            && let Err(error) = &result
            && matches!(error.kind, ErrorKind::Canceled | ErrorKind::Timeout)
        {
            sink.notices(vec![text::WRITE_STOPPED.to_owned()], 0).await;
        }
        let (rows, limit) = sink.finish().await;
        let (has_columns, changed) = result?;
        Ok(StatementEnd {
            rows,
            has_columns,
            changed,
            limit,
        })
    }

    async fn transaction_state(&mut self) -> TransactionState {
        TransactionState::None
    }

    async fn control(&mut self, _command: TransactionCommand) -> Result<(), ExecError> {
        Err(ExecError::with_kind(
            ErrorKind::Unsupported,
            text::MONGODB_NO_TRANSACTIONS,
        ))
    }

    /// A session holds no server state, so a cleanup only returns to the database of the
    /// connection.
    async fn reset(&mut self) -> ResetOutcome {
        self.database.clone_from(&self.start_database);
        self.read_only = false;
        ResetOutcome::Clean
    }
}

#[async_trait]
impl CatalogRead for MongoSession {
    async fn read_catalog(&mut self) -> Result<Catalog, ExecError> {
        self.read_catalog_of(&[]).await
    }

    async fn read_catalog_of(&mut self, schemas: &[String]) -> Result<Catalog, ExecError> {
        let mut catalog = Catalog {
            schemas: Vec::new(),
            current_schema: Some(self.database.clone()),
        };
        for name in self.database_names().await? {
            if !schemas.is_empty() && !schemas.contains(&name) && name != self.database {
                continue;
            }
            let relations = self.collections(&name).await?;
            catalog.schemas.push(Schema {
                name,
                relations,
                ..Schema::default()
            });
        }
        Ok(catalog)
    }

    async fn read_schema_names(&mut self) -> Result<Vec<String>, ExecError> {
        self.database_names().await
    }

    /// Each document is one JSON cell, so a collection has one column.
    async fn read_columns(&mut self, _: &str, _: &str) -> Result<Vec<String>, ExecError> {
        Ok(vec![DOCUMENT_COLUMN.to_owned()])
    }
}
