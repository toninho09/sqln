//! A PostgreSQL session: statements, notices, transactions, the catalog, and the cleanup.

use std::pin::pin;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use futures_util::TryStreamExt;
use tokio::time::timeout;
use tokio_postgres::error::SqlState;
use tokio_postgres::{Client, SimpleQueryMessage};

use super::*;
use crate::catalog::{
    Catalog, ColumnNote, Columns, ForeignKey, KeyColumn, Relation, RelationKind, RelationRef,
    Schema, add_objects, group_foreign_keys,
};
use crate::grid::RowWriter;
use crate::sink::{Flow, ResultSink};
use crate::sql::literal::text_literal;
use crate::sql::{
    Dialect, copy_stdio, counts_rows, is_plain_read, quote_identifier, removes_prepared_statements,
};
use crate::text;
use crate::{
    Canceller, CatalogRead, ExecError, MAX_NOTICES, ResetOutcome, Session, SessionContext,
    StatementEnd, TransactionCommand, TransactionState, check_stop, describe,
};

#[derive(Default)]
pub(super) struct Outcome {
    pub(super) has_columns: bool,
    pub(super) changed: Option<u64>,
}

/// Writes the `search_path` of a console schema. The schema comes first, and the default
/// path of the session stays after it, so the types and functions of an extension stay
/// visible, such as `geography` of PostGIS in `public`. With `only`, the path holds only
/// the schema. The cleanup of the session restores the default path.
fn schema_path_sql(schema: &str, only: bool) -> String {
    let first = quote_identifier(schema, Dialect::Postgres);
    if only {
        return format!("SET search_path TO {first};");
    }
    let first = text_literal(&first, Dialect::Postgres);
    format!(
        "SELECT pg_catalog.set_config('search_path', pg_catalog.concat_ws(', ', {first}, \
         NULLIF(pg_catalog.current_setting('search_path'), '')), false);"
    )
}

/// The notices of the statement in progress. The task of the connection writes them.
/// The server sends a notice before the end of its statement, and that task handles the
/// messages in order, so `run` finds each notice when the statement ends.
#[derive(Default)]
pub(super) struct Notices {
    pub(super) texts: Vec<String>,
    /// The notices after `MAX_NOTICES`.
    pub(super) more: usize,
}

impl Notices {
    pub(super) fn push(&mut self, text: String) {
        if self.texts.len() < MAX_NOTICES {
            self.texts.push(text);
        } else {
            self.more += 1;
        }
    }
}

pub(super) struct PostgresSession {
    pub(super) client: Client,
    pub(super) trace: Option<crate::trace::TraceContext>,
    pub(super) canceller: Arc<PostgresCanceller>,
    pub(super) transaction: TransactionState,
    pub(super) notices: Arc<Mutex<Notices>>,
    /// The notice of the connection, such as a fallback to no TLS. The first statement
    /// shows it in **Messages**.
    pub(super) connect_notice: Option<&'static str>,
    /// True after a statement that can remove the prepared statements of the driver.
    /// The driver cache then names statements that the server does not have.
    pub(super) statements_lost: bool,
}

/// The columns of a statement before it runs: how to read each value, and the name of
/// its type for the agent. Empty when the server cannot describe the statement.
#[derive(Default)]
struct Described {
    pub(super) kinds: Vec<ColumnKind>,
    pub(super) types: Vec<Option<String>>,
}

impl PostgresSession {
    /// Removes the notices of the session. They stay out of **Messages** when the
    /// statement starts empty, as after the cleanup of a session.
    pub(super) fn take_notices(&self) -> Notices {
        self.notices
            .lock()
            .map(|mut notices| std::mem::take(&mut *notices))
            .unwrap_or_default()
    }

    /// Removes the notices of the statement, after the notice of the connection.
    pub(super) fn statement_notices(&mut self) -> Notices {
        let mut notices = self.take_notices();
        if let Some(notice) = self.connect_notice.take() {
            notices.texts.insert(0, notice.to_owned());
        }
        notices
    }

    /// Asks for the column types before the statement runs. A statement that fails
    /// here fails in the same way in the simple protocol, and it must not run twice:
    /// the second error would hide the first one in a transaction. After a loss of the
    /// driver statements, the type lookup fails, so all columns are text.
    async fn column_kinds(&self, sql: &str) -> Result<Described, ExecError> {
        if self.transaction == TransactionState::Failed || self.statements_lost {
            return Ok(Described::default());
        }
        let command =
            crate::limited::limited(format_args!("PostgreSQL Parse/Describe (prepare)\n{sql}"));
        match crate::trace::observe(
            self.trace
                .as_ref()
                .map(crate::trace::TraceContext::internal),
            command,
            self.client.prepare(sql),
        )
        .await
        {
            Ok(statement) => Ok(Described {
                kinds: statement
                    .columns()
                    .iter()
                    .map(|column| column_kind(column.type_()))
                    .collect(),
                types: statement
                    .columns()
                    .iter()
                    .map(|column| Some(column.type_().name().to_owned()))
                    .collect(),
            }),
            Err(error) if error.as_db_error().is_some() => Err(exec_error(&error, sql)),
            Err(_) => Ok(Described::default()),
        }
    }

    async fn read(
        &self,
        sql: &str,
        described: &Described,
        sink: &mut ResultSink,
    ) -> Result<Outcome, ExecError> {
        crate::trace::observe(
            self.trace.clone(),
            sql,
            self.read_untraced(sql, described, sink),
        )
        .await
    }

    async fn read_untraced(
        &self,
        sql: &str,
        described: &Described,
        sink: &mut ResultSink,
    ) -> Result<Outcome, ExecError> {
        let kinds = described.kinds.as_slice();
        // The description is its own request, so a stop can come after it.
        check_stop(sink)?;
        let stream = self
            .client
            .simple_query_raw(sql)
            .await
            .map_err(|error| exec_error(&error, sql))?;
        let mut stream = pin!(stream);
        let mut outcome = Outcome::default();
        let mut storing = true;
        let mut stopped_at_cap = false;
        let mut writer = RowWriter::default();
        loop {
            let message = match stream.try_next().await {
                Ok(Some(message)) => message,
                Ok(None) => return Ok(outcome),
                // The cancellation of the row cap is not an error of the statement.
                Err(error) if stopped_at_cap && error.code() == Some(&SqlState::QUERY_CANCELED) => {
                    return Ok(outcome);
                }
                Err(error) => return Err(exec_error(&error, sql)),
            };
            match message {
                SimpleQueryMessage::RowDescription(columns) => {
                    outcome.has_columns = true;
                    let names: Vec<_> = columns
                        .iter()
                        .map(|column| column.name().to_owned())
                        .collect();
                    // The types of the description belong to this result only when the
                    // counts match: a statement with several results has no description.
                    let types = if described.types.len() == names.len() {
                        described.types.clone()
                    } else {
                        Vec::new()
                    };
                    sink.set_typed_columns(names, types).await;
                }
                SimpleQueryMessage::Row(row) if storing => {
                    let flow = sink.push(row_values(&mut writer, &row, kinds)?).await;
                    storing = flow == Flow::Continue;
                    let free = self.transaction == TransactionState::None;
                    if flow == Flow::Stop && free && is_plain_read(sql, Dialect::Postgres) {
                        stopped_at_cap = self.canceller().cancel().await.is_ok();
                    }
                }
                SimpleQueryMessage::CommandComplete(rows)
                    if !outcome.has_columns && counts_rows(sql, Dialect::Postgres) =>
                {
                    outcome.changed = Some(rows);
                }
                _ => {}
            }
        }
    }

    async fn probe(&self) -> TransactionState {
        if self.client.is_closed() {
            return TransactionState::Unknown;
        }
        match timeout(
            SESSION_LIMIT,
            crate::trace::observe(
                self.trace
                    .as_ref()
                    .map(crate::trace::TraceContext::internal),
                TRANSACTION_PROBE,
                self.client.simple_query(TRANSACTION_PROBE),
            ),
        )
        .await
        {
            Ok(Ok(messages)) => {
                let open = messages.iter().any(|message| match message {
                    SimpleQueryMessage::Row(row) => matches!(row.try_get(0), Ok(Some("t"))),
                    _ => false,
                });
                if open {
                    TransactionState::Open
                } else {
                    TransactionState::None
                }
            }
            Ok(Err(error)) if error.code() == Some(&SqlState::IN_FAILED_SQL_TRANSACTION) => {
                TransactionState::Failed
            }
            _ => TransactionState::Unknown,
        }
    }

    async fn text_rows(&self, sql: &str) -> Result<Vec<Vec<Option<String>>>, ExecError> {
        let messages = crate::trace::observe(
            self.trace
                .as_ref()
                .map(crate::trace::TraceContext::internal),
            sql,
            self.client.simple_query(sql),
        )
        .await
        .map_err(|error| exec_error(&error, sql))?;
        let mut rows = Vec::new();
        for message in messages {
            if let SimpleQueryMessage::Row(row) = message {
                let cells = (0..row.len())
                    .map(|index| row.try_get(index).map(|text| text.map(str::to_owned)));
                rows.push(
                    cells
                        .collect::<Result<_, _>>()
                        .map_err(|error| ExecError::new(describe(&error)))?,
                );
            }
        }
        Ok(rows)
    }
}

#[async_trait]
impl Session for PostgresSession {
    fn set_trace_context(&mut self, trace: Option<crate::trace::TraceContext>) {
        self.trace = trace;
    }

    fn canceller(&self) -> Arc<dyn Canceller> {
        crate::trace::canceller(self.canceller.clone(), &self.trace)
    }

    async fn apply_context(&mut self, context: &SessionContext) -> Result<(), ExecError> {
        let mut sql = String::new();
        if context.read_only {
            sql.push_str("SET default_transaction_read_only = on;");
        }
        if let Some(schema) = &context.schema {
            sql.push_str(&schema_path_sql(schema, context.only_schema));
        }
        if sql.is_empty() {
            return Ok(());
        }
        crate::trace::observe(self.trace.clone(), &sql, self.client.batch_execute(&sql))
            .await
            .map_err(|error| exec_error(&error, &sql))
    }

    async fn run(&mut self, sql: &str, mut sink: ResultSink) -> Result<StatementEnd, ExecError> {
        if let Some(copy) = copy_stdio(sql, Dialect::Postgres) {
            return self.run_copy(sql, copy, sink).await;
        }
        self.take_notices();
        self.statements_lost |= removes_prepared_statements(sql, Dialect::Postgres);
        let described = self.column_kinds(sql).await?;
        let read = self.read(sql, &described, &mut sink).await;
        let notices = self.statement_notices();
        sink.notices(notices.texts, notices.more).await;
        let (rows, limit) = sink.finish().await;
        read.map(|outcome| StatementEnd {
            rows,
            has_columns: outcome.has_columns,
            changed: outcome.changed,
            limit,
        })
    }

    async fn run_parameters(
        &mut self,
        sql: &str,
        parameters: &[crate::sql::parameters::Parameter],
        sink: ResultSink,
    ) -> Result<StatementEnd, ExecError> {
        self.run_bound(sql, parameters, sink).await
    }

    async fn transaction_state(&mut self) -> TransactionState {
        self.transaction = self.probe().await;
        self.transaction
    }

    async fn control(&mut self, command: TransactionCommand) -> Result<(), ExecError> {
        // In this state, the database answers `COMMIT` with a rollback and no error.
        if command == TransactionCommand::Commit && self.transaction == TransactionState::Failed {
            return Err(ExecError::new(text::COMMIT_OF_FAILED_TRANSACTION));
        }
        let sql = match command {
            TransactionCommand::Begin => "BEGIN",
            TransactionCommand::Commit => "COMMIT",
            TransactionCommand::Rollback => "ROLLBACK",
        };
        crate::trace::observe(self.trace.clone(), sql, self.client.batch_execute(sql))
            .await
            .map_err(|error| exec_error(&error, sql))?;
        if command == TransactionCommand::Begin {
            self.transaction = TransactionState::Open;
        }
        Ok(())
    }

    async fn run_setup(&mut self, sql: &str) -> Result<(), ExecError> {
        crate::trace::observe(self.trace.clone(), sql, self.client.batch_execute(sql))
            .await
            .map_err(|error| exec_error(&error, sql))
    }

    async fn reset(&mut self) -> ResetOutcome {
        if self.statements_lost {
            return ResetOutcome::Discard;
        }
        let cleanup = async {
            let names = self.text_rows(USER_STATEMENTS_SQL).await.ok()?;
            let mut sql: String = names
                .into_iter()
                .filter_map(|row| row.into_iter().next().flatten())
                .map(|name| format!("DEALLOCATE {};", quote_identifier(&name, Dialect::Postgres)))
                .collect();
            sql.push_str(CLEANUP_SQL);
            crate::trace::observe(self.trace.clone(), &sql, self.client.batch_execute(&sql))
                .await
                .ok()?;
            match crate::trace::observe(
                self.trace.clone(),
                DISCARD_PLANS_SQL,
                self.client.batch_execute(DISCARD_PLANS_SQL),
            )
            .await
            {
                Ok(()) => Some(()),
                Err(error) if error.code() == Some(&SqlState::FEATURE_NOT_SUPPORTED) => Some(()),
                Err(_) => None,
            }
        };
        match timeout(SESSION_LIMIT, cleanup).await {
            Ok(Some(())) => ResetOutcome::Clean,
            _ => ResetOutcome::Discard,
        }
    }

    async fn is_alive(&mut self) -> bool {
        !self.client.is_closed()
    }
}

#[async_trait]
impl CatalogRead for PostgresSession {
    async fn read_catalog(&mut self) -> Result<Catalog, ExecError> {
        let mut schemas: Vec<Schema> = Vec::new();
        for row in self.text_rows(CATALOG_SQL).await? {
            let mut cells = row.into_iter();
            let name = cells.next().flatten().unwrap_or_default();
            let relation = cells.next().flatten();
            let kind = cells.next().flatten();
            if schemas.last().is_none_or(|schema| schema.name != name) {
                schemas.push(Schema {
                    name,
                    ..Schema::default()
                });
            }
            if let (Some(schema), Some(relation)) = (schemas.last_mut(), relation) {
                schema.relations.push(Relation {
                    name: relation,
                    kind: match kind.as_deref() {
                        Some("v" | "m") => RelationKind::View,
                        _ => RelationKind::Table,
                    },
                    columns: Columns::NotLoaded,
                    foreign_keys: Vec::new(),
                    referencing: Vec::new(),
                    notes: Vec::new(),
                    comment: None,
                });
            }
        }
        let objects = self.text_rows(OBJECTS_SQL).await?;
        add_objects(&mut schemas, objects.into_iter().map(object_row));
        let current = self.text_rows("SELECT current_schema()").await?;
        let current_schema = current
            .into_iter()
            .next()
            .and_then(|row| row.into_iter().next())
            .flatten();
        Ok(Catalog {
            schemas,
            current_schema,
        })
    }

    async fn read_columns(
        &mut self,
        schema: &str,
        relation: &str,
    ) -> Result<Vec<String>, ExecError> {
        Ok(self.read_noted_columns(schema, relation).await?.0)
    }

    /// Each note holds the type of the column and its comment.
    async fn read_noted_columns(
        &mut self,
        schema: &str,
        relation: &str,
    ) -> Result<(Vec<String>, Vec<ColumnNote>), ExecError> {
        let rows = self.read_relation(COLUMNS_SQL, schema, relation).await?;
        let field = |row: &tokio_postgres::Row, index| {
            row.try_get::<_, Option<String>>(index)
                .map(Option::unwrap_or_default)
                .map_err(|error| ExecError::new(describe(&error)))
        };
        let (mut columns, mut notes) = (Vec::new(), Vec::new());
        for row in &rows {
            columns.push(field(row, 0)?);
            notes.push(ColumnNote {
                detail: field(row, 1)?,
                values: Vec::new(),
                comment: field(row, 2)?,
                primary: row
                    .try_get::<_, Option<bool>>(3)
                    .map_err(|error| ExecError::new(describe(&error)))?
                    .unwrap_or(false),
            });
        }
        Ok((columns, notes))
    }

    async fn read_relation_comment(
        &mut self,
        schema: &str,
        relation: &str,
    ) -> Result<Option<String>, ExecError> {
        let rows = self
            .read_relation(RELATION_COMMENT_SQL, schema, relation)
            .await?;
        let comment = match rows.first() {
            Some(row) => row
                .try_get::<_, Option<String>>(0)
                .map_err(|error| ExecError::new(describe(&error)))?,
            None => None,
        };
        Ok(comment.filter(|comment| !comment.is_empty()))
    }

    async fn read_foreign_keys(
        &mut self,
        schema: &str,
        relation: &str,
    ) -> Result<Vec<ForeignKey>, ExecError> {
        self.read_keys(FOREIGN_KEYS_SQL, schema, relation).await
    }

    async fn read_referencing_keys(
        &mut self,
        schema: &str,
        relation: &str,
    ) -> Result<Vec<ForeignKey>, ExecError> {
        self.read_keys(REFERENCING_KEYS_SQL, schema, relation).await
    }
}

impl PostgresSession {
    /// Reads the keys of a key query: the name, the schema and the name of the other
    /// table, the column of the relation, and the column of the other table.
    /// Runs a catalog query with the schema and the name of a relation as its parameters.
    async fn read_relation(
        &self,
        sql: &str,
        schema: &str,
        relation: &str,
    ) -> Result<Vec<tokio_postgres::Row>, ExecError> {
        let command =
            crate::limited::limited(super::super::relation_command(sql, schema, relation));
        crate::trace::observe(
            self.trace.clone(),
            command,
            self.client.query(sql, &[&schema, &relation]),
        )
        .await
        .map_err(|error| exec_error(&error, sql))
    }

    async fn read_keys(
        &self,
        sql: &str,
        schema: &str,
        relation: &str,
    ) -> Result<Vec<ForeignKey>, ExecError> {
        let rows = self.read_relation(sql, schema, relation).await?;
        let pairs = rows.iter().map(|row| {
            Ok(KeyColumn {
                key: row.try_get(0)?,
                target: RelationRef {
                    schema: row.try_get(1)?,
                    relation: row.try_get(2)?,
                },
                column: row.try_get(3)?,
                target_column: row.try_get(4)?,
            })
        });
        let pairs: Result<Vec<KeyColumn>, tokio_postgres::Error> = pairs.collect();
        pairs
            .map(group_foreign_keys)
            .map_err(|error| ExecError::new(describe(&error)))
    }
}
