//! A MySQL session: statements, transactions, the catalog, and the cleanup.

use std::sync::Arc;
use std::thread;

use async_trait::async_trait;
use mysql_async::Conn;
use mysql_async::consts::StatusFlags;
use mysql_async::prelude::Queryable;
use tokio::time::timeout;

use super::*;
use crate::catalog::{
    Catalog, ColumnNote, Columns, ForeignKey, KeyColumn, Relation, RelationKind, RelationRef,
    Schema, add_objects, group_foreign_keys,
};
use crate::grid::RowWriter;
use crate::sink::{Flow, ResultSink};
use crate::sql::{Dialect, counts_rows, is_plain_read, quote_identifier};
use crate::{
    Canceller, CatalogRead, ExecError, MAX_NOTICES, ResetOutcome, Session, SessionContext,
    StatementEnd, TransactionCommand, TransactionState, check_stop,
};

#[derive(Default)]
pub(super) struct Outcome {
    has_columns: bool,
    changed: Option<u64>,
}

pub(super) struct MySqlSession {
    pub(super) trace: Option<crate::trace::TraceContext>,
    /// `Drop` takes this value. All other code finds it here.
    pub(super) conn: Option<Conn>,
    pub(super) canceller: Arc<MySqlCanceller>,
    /// The database of the connection. A cleanup returns to it.
    pub(super) database: Option<String>,
    pub(super) transaction: TransactionState,
    /// True from the start of a statement to its end. A closed future leaves it set.
    pub(super) running: bool,
    /// False after an error, because an error packet has no transaction state.
    pub(super) status_is_current: bool,
    /// The notice of the connection, such as a fallback to no TLS. The first statement
    /// shows it in **Messages**.
    pub(super) connect_notice: Option<&'static str>,
    /// The dialect of the mode of the session, which the analysis of a statement uses.
    pub(super) dialect: Dialect,
}

impl MySqlSession {
    /// The reset of the server keeps the current database, so a `USE` needs this step.
    /// MySQL cannot leave a database, so a session without a database closes.
    async fn clean(&mut self) -> bool {
        if !matches!(
            crate::trace::observe(
                self.trace.clone(),
                "COM_RESET_CONNECTION",
                self.conn().reset()
            )
            .await,
            Ok(true)
        ) {
            return false;
        }
        let current: Option<Option<String>> = match crate::trace::observe(
            self.trace.clone(),
            "SELECT DATABASE()",
            self.conn().query_first("SELECT DATABASE()"),
        )
        .await
        {
            Ok(current) => current,
            Err(_) => return false,
        };
        let current = current.flatten();
        if current == self.database {
            return true;
        }
        let Some(database) = &self.database else {
            return false;
        };
        let sql = format!("USE {}", quote_identifier(database, Dialect::MySql));
        crate::trace::observe(self.trace.clone(), &sql, self.conn().query_drop(&sql))
            .await
            .is_ok()
    }
}

/// The drop of a `Conn` starts a task that reads the statement to its end, with the
/// socket open. Without a Tokio runtime on the thread, the drop only closes the socket.
impl Drop for MySqlSession {
    fn drop(&mut self) {
        if self.running
            && let Some(conn) = self.conn.take()
        {
            let _ = thread::Builder::new().spawn(move || drop(conn));
        }
    }
}

impl MySqlSession {
    #[expect(
        clippy::expect_used,
        reason = "only the drop of the session takes the connection"
    )]
    pub(super) fn conn(&mut self) -> &mut Conn {
        self.conn
            .as_mut()
            .expect("only the drop of the session takes the connection")
    }

    pub(super) async fn read(
        &mut self,
        sql: &str,
        sink: &mut ResultSink,
    ) -> Result<Outcome, ExecError> {
        crate::trace::observe(self.trace.clone(), sql, self.read_untraced(sql, sink)).await
    }

    async fn read_untraced(
        &mut self,
        sql: &str,
        sink: &mut ResultSink,
    ) -> Result<Outcome, ExecError> {
        let free = self.transaction == TransactionState::None;
        let canceller = self.canceller();
        let dialect = self.dialect;
        check_stop(sink)?;
        let result = self
            .conn()
            .query_iter(sql)
            .await
            .map_err(|error| exec_error(&error, sql))?;
        Self::consume(result, sql, sink, free, (canceller, dialect)).await
    }

    async fn consume<P: mysql_async::prelude::Protocol>(
        mut result: mysql_async::QueryResult<'_, '_, P>,
        sql: &str,
        sink: &mut ResultSink,
        free: bool,
        (canceller, dialect): (Arc<dyn Canceller>, Dialect),
    ) -> Result<Outcome, ExecError> {
        let mut outcome = Outcome::default();
        let mut stopped_at_cap = false;
        loop {
            let columns = result.columns().unwrap_or_else(|| Vec::new().into());
            if !columns.is_empty() {
                outcome.has_columns = true;
                let names = columns
                    .iter()
                    .map(|column| column.name_str().into_owned())
                    .collect();
                let types = columns
                    .iter()
                    .map(|column| Some(column_type(column)))
                    .collect();
                sink.set_typed_columns(names, types).await;
            }
            let mut storing = true;
            let mut writer = RowWriter::default();
            loop {
                let row = match result.next().await {
                    Ok(Some(row)) => row,
                    Ok(None) => break,
                    // The cancellation of the row cap is not an error of the statement.
                    Err(error)
                        if stopped_at_cap && server_code(&error) == Some(QUERY_INTERRUPTED) =>
                    {
                        break;
                    }
                    Err(error) => return Err(exec_error(&error, sql)),
                };
                if !storing {
                    continue;
                }
                let flow = sink.push(row_values(&mut writer, &row)).await;
                storing = flow == Flow::Continue;
                if flow == Flow::Stop && free && is_plain_read(sql, dialect) {
                    stopped_at_cap = canceller.cancel().await.is_ok();
                }
            }
            sink.close_result().await;
            if columns.is_empty() && counts_rows(sql, dialect) {
                outcome.changed = Some(result.affected_rows());
            }
            if result.is_empty() {
                return Ok(outcome);
            }
        }
    }

    /// Reads the warnings of the last statement. The cleanup of the session removes them,
    /// so a later run cannot read them. This call makes `ROW_COUNT()` return -1 in the
    /// next statement. `SET TRANSACTION` has no warnings, so this call never follows it.
    async fn send_warnings(&mut self, sql: &str, sink: &mut ResultSink) {
        let count = usize::from(self.conn().get_warnings());
        let shows = sql
            .split_whitespace()
            .next()
            .is_some_and(|word| word.eq_ignore_ascii_case("SHOW"));
        if count == 0 || shows {
            return;
        }
        let request = format!("SHOW WARNINGS LIMIT {MAX_NOTICES}");
        let rows = timeout(
            SESSION_LIMIT,
            crate::trace::observe(
                self.trace
                    .as_ref()
                    .map(crate::trace::TraceContext::internal),
                &request,
                self.conn().query(&request),
            ),
        )
        .await;
        let Ok(Ok(rows)) = rows else { return };
        let rows: Vec<(String, u32, String)> = rows;
        if rows.is_empty() {
            return;
        }
        let more = count.saturating_sub(rows.len());
        let texts = rows
            .into_iter()
            .map(|(level, code, message)| format!("{level}: {message} ({code})"))
            .collect();
        sink.notices(texts, more).await;
    }

    /// Reads the state of the last answer. A successful statement needs no call to
    /// the server, so `SHOW WARNINGS` and `ROW_COUNT()` work on the next statement,
    /// and `SET TRANSACTION` still applies to the next transaction.
    async fn observed_state(&mut self) -> TransactionState {
        if !self.status_is_current {
            match timeout(
                SESSION_LIMIT,
                crate::trace::observe(
                    self.trace
                        .as_ref()
                        .map(crate::trace::TraceContext::internal),
                    STATUS_REQUEST,
                    self.conn().query_drop(STATUS_REQUEST),
                ),
            )
            .await
            {
                Ok(Ok(())) => self.status_is_current = true,
                _ => return TransactionState::Unknown,
            }
        }
        let open = self.conn().last_ok_packet().is_some_and(|answer| {
            answer
                .status_flags()
                .contains(StatusFlags::SERVER_STATUS_IN_TRANS)
        });
        if open {
            TransactionState::Open
        } else {
            TransactionState::None
        }
    }
}

#[async_trait]
impl Session for MySqlSession {
    fn set_trace_context(&mut self, trace: Option<crate::trace::TraceContext>) {
        self.trace = trace;
    }

    fn canceller(&self) -> Arc<dyn Canceller> {
        crate::trace::canceller(self.canceller.clone(), &self.trace)
    }

    async fn apply_context(&mut self, context: &SessionContext) -> Result<(), ExecError> {
        if context.read_only {
            let sql = "SET SESSION TRANSACTION READ ONLY";
            crate::trace::observe(self.trace.clone(), sql, self.conn().query_drop(sql))
                .await
                .map_err(|error| exec_error(&error, sql))?;
        }
        if let Some(schema) = &context.schema {
            let sql = format!("USE {}", quote_identifier(schema, Dialect::MySql));
            crate::trace::observe(self.trace.clone(), &sql, self.conn().query_drop(&sql))
                .await
                .map_err(|error| exec_error(&error, &sql))?;
        }
        Ok(())
    }

    async fn run(&mut self, sql: &str, mut sink: ResultSink) -> Result<StatementEnd, ExecError> {
        self.running = true;
        let read = self.read(sql, &mut sink).await;
        self.finish_read(sql, read, sink).await
    }

    async fn run_parameters(
        &mut self,
        sql: &str,
        parameters: &[crate::sql::parameters::Parameter],
        mut sink: ResultSink,
    ) -> Result<StatementEnd, ExecError> {
        use crate::sql::parameters::Kind;
        let values: Vec<_> = parameters
            .iter()
            .map(|parameter| match parameter.kind {
                Kind::Null => mysql_async::Value::NULL,
                Kind::Boolean => mysql_async::Value::Int(i64::from(parameter.value == "true")),
                Kind::Text | Kind::Number => {
                    mysql_async::Value::Bytes(parameter.value.as_bytes().to_vec())
                }
            })
            .collect();
        self.running = true;
        let command = crate::sql::parameters::command(sql, parameters);
        let read = crate::trace::observe(self.trace.clone(), command, async {
            let free = self.transaction == TransactionState::None;
            let canceller = self.canceller();
            let dialect = self.dialect;
            // The preparation is its own request, so a stop can come after it.
            let conn = self.conn();
            let statement = conn
                .prep(sql)
                .await
                .map_err(|error| exec_error(&error, sql))?;
            check_stop(&sink)?;
            let result = conn
                .exec_iter(statement, values)
                .await
                .map_err(|error| exec_error(&error, sql))?;
            Self::consume(result, sql, &mut sink, free, (canceller, dialect)).await
        })
        .await;
        self.finish_read(sql, read, sink).await
    }

    async fn transaction_state(&mut self) -> TransactionState {
        self.transaction = self.observed_state().await;
        self.transaction
    }

    async fn control(&mut self, command: TransactionCommand) -> Result<(), ExecError> {
        let sql = match command {
            TransactionCommand::Begin => "BEGIN",
            TransactionCommand::Commit => "COMMIT",
            TransactionCommand::Rollback => "ROLLBACK",
        };
        let done =
            crate::trace::observe(self.trace.clone(), sql, self.conn().query_drop(sql)).await;
        self.status_is_current = done.is_ok();
        done.map_err(|error| exec_error(&error, sql))?;
        if command == TransactionCommand::Begin {
            self.transaction = TransactionState::Open;
        }
        Ok(())
    }

    async fn run_setup(&mut self, sql: &str) -> Result<(), ExecError> {
        crate::trace::observe(self.trace.clone(), sql, self.conn().query_drop(sql))
            .await
            .map_err(|error| exec_error(&error, sql))
    }

    async fn reset(&mut self) -> ResetOutcome {
        match timeout(SESSION_LIMIT, self.clean()).await {
            Ok(true) => ResetOutcome::Clean,
            _ => ResetOutcome::Discard,
        }
    }

    async fn is_alive(&mut self) -> bool {
        matches!(
            timeout(
                SESSION_LIMIT,
                crate::trace::observe(self.trace.clone(), "COM_PING", self.conn().ping())
            )
            .await,
            Ok(Ok(()))
        )
    }
}

#[async_trait]
impl CatalogRead for MySqlSession {
    async fn read_catalog(&mut self) -> Result<Catalog, ExecError> {
        let rows: Vec<(String, Option<String>, Option<String>)> = crate::trace::observe(
            self.trace.clone(),
            CATALOG_SQL,
            self.conn().query(CATALOG_SQL),
        )
        .await
        .map_err(|error| exec_error(&error, CATALOG_SQL))?;
        let mut schemas: Vec<Schema> = Vec::new();
        for (name, relation, kind) in rows {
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
                        Some("BASE TABLE") | None => RelationKind::Table,
                        Some(_) => RelationKind::View,
                    },
                    columns: Columns::NotLoaded,
                    foreign_keys: Vec::new(),
                    referencing: Vec::new(),
                    notes: Vec::new(),
                    comment: None,
                });
            }
        }
        let objects: Vec<(String, String, String, String)> = crate::trace::observe(
            self.trace.clone(),
            OBJECTS_SQL,
            self.conn().query(OBJECTS_SQL),
        )
        .await
        .map_err(|error| exec_error(&error, OBJECTS_SQL))?;
        let objects = objects
            .into_iter()
            .map(|(schema, name, kind, detail)| [schema, name, kind, detail]);
        add_objects(&mut schemas, objects);
        let sql = "SELECT DATABASE()";
        let current: Option<Option<String>> =
            crate::trace::observe(self.trace.clone(), sql, self.conn().query_first(sql))
                .await
                .map_err(|error| exec_error(&error, sql))?;
        Ok(Catalog {
            schemas,
            current_schema: current.flatten(),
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
        let rows: Vec<(String, String, Option<String>, Option<i64>)> =
            self.read_relation(COLUMNS_SQL, schema, relation).await?;
        Ok(rows
            .into_iter()
            .map(|(name, detail, comment, primary)| {
                let note = ColumnNote {
                    detail,
                    values: Vec::new(),
                    comment: comment.unwrap_or_default(),
                    primary: primary == Some(1),
                };
                (name, note)
            })
            .unzip())
    }

    async fn read_relation_comment(
        &mut self,
        schema: &str,
        relation: &str,
    ) -> Result<Option<String>, ExecError> {
        let rows: Vec<Option<String>> = self
            .read_relation(RELATION_COMMENT_SQL, schema, relation)
            .await?;
        Ok(rows
            .into_iter()
            .flatten()
            .find(|comment| !comment.is_empty()))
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

impl MySqlSession {
    /// Ends a read: the warnings of the server, the rows of the sink, and the state of
    /// a statement that just ended.
    async fn finish_read(
        &mut self,
        sql: &str,
        read: Result<Outcome, ExecError>,
        mut sink: ResultSink,
    ) -> Result<StatementEnd, ExecError> {
        if let Some(notice) = self.connect_notice.take() {
            sink.notices(vec![notice.to_owned()], 0).await;
        }
        if read.is_ok() {
            self.send_warnings(sql, &mut sink).await;
        }
        let (rows, limit) = sink.finish().await;
        self.running = false;
        self.status_is_current = read.is_ok();
        read.map(|outcome| StatementEnd {
            rows,
            has_columns: outcome.has_columns,
            changed: outcome.changed,
            limit,
        })
    }
}

impl MySqlSession {
    /// Reads the keys of a key query: the name, the schema and the name of the other
    /// table, the column of the relation, and the column of the other table.
    /// Runs a catalog query with the schema and the name of a relation as its parameters.
    async fn read_relation<T: mysql_async::prelude::FromRow + Send + 'static>(
        &mut self,
        sql: &str,
        schema: &str,
        relation: &str,
    ) -> Result<Vec<T>, ExecError> {
        let command =
            crate::limited::limited(super::super::relation_command(sql, schema, relation));
        crate::trace::observe(
            self.trace.clone(),
            command,
            self.conn().exec(sql, (schema, relation)),
        )
        .await
        .map_err(|error| exec_error(&error, sql))
    }

    async fn read_keys(
        &mut self,
        sql: &str,
        schema: &str,
        relation: &str,
    ) -> Result<Vec<ForeignKey>, ExecError> {
        let rows: Vec<(String, String, String, String, String)> =
            self.read_relation(sql, schema, relation).await?;
        let pairs = rows.into_iter().map(|row| KeyColumn {
            key: row.0,
            target: RelationRef {
                schema: row.1,
                relation: row.2,
            },
            column: row.3,
            target_column: row.4,
        });
        Ok(group_foreign_keys(pairs))
    }
}
