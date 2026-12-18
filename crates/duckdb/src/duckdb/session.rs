//! A DuckDB session: the session thread, statements, parameters, and the catalog.

use std::sync::Arc;

use async_trait::async_trait;
use duckdb::{Connection, InterruptHandle, ToSql};

use super::*;
use crate::catalog::{Catalog, Columns, Relation, RelationKind, Schema};
use crate::connector::worker::{Blocking, Worker, control_sql};
use crate::grid::RowWriter;
use crate::sink::{Flow, ResultSink};
use crate::sql::{
    Dialect, changes_state, changes_without_result, counts_rows, is_plain_read, quote_identifier,
};
use crate::text;
use crate::trace::{self, TraceContext};
use crate::{
    Canceller, CatalogRead, ExecError, Fix, ResetOutcome, Session, SessionContext, StatementEnd,
    TransactionCommand, TransactionState, check_stop,
};

/// The connection in the session thread. `database` names the catalog of the
/// connection, which the catalog read needs to tell the schemas of the attached
/// databases apart.
pub(super) struct DuckdbThread<'a> {
    pub(super) conn: &'a Connection,
    pub(super) database: String,
    pub(super) transaction: TransactionState,
}

impl Blocking for DuckdbThread<'_> {
    fn apply_context(
        &mut self,
        context: &SessionContext,
        trace: &Option<TraceContext>,
    ) -> Result<(), ExecError> {
        apply_context(self.conn, context, trace)
    }

    fn run_setup(&mut self, sql: &str, trace: &Option<TraceContext>) -> Result<(), ExecError> {
        trace::observe_blocking(trace, sql, || self.conn.execute_batch(sql)).map_err(exec_error)
    }

    fn run(
        &mut self,
        sql: &str,
        parameters: &[crate::sql::parameters::Parameter],
        sink: ResultSink,
    ) -> Result<StatementEnd, ExecError> {
        let result = run(self.conn, sql, parameters, sink);
        self.transaction = next_state(self.transaction, sql, &result);
        result
    }

    fn transaction_state(&mut self) -> TransactionState {
        self.transaction
    }

    fn control(
        &mut self,
        command: TransactionCommand,
        trace: &Option<TraceContext>,
    ) -> Result<(), ExecError> {
        let sql = control_sql(command);
        let result = trace::observe_blocking(trace, sql, || self.conn.execute_batch(sql))
            .map_err(exec_error);
        if result.is_ok() {
            self.transaction = match command {
                TransactionCommand::Begin => TransactionState::Open,
                TransactionCommand::Commit | TransactionCommand::Rollback => TransactionState::None,
            };
        }
        result
    }

    fn read_catalog(&mut self, trace: &Option<TraceContext>) -> Result<Catalog, ExecError> {
        read_catalog(self.conn, &self.database, trace).map_err(exec_error)
    }

    fn read_columns(
        &mut self,
        schema: &str,
        relation: &str,
        trace: &Option<TraceContext>,
    ) -> Result<Vec<String>, ExecError> {
        read_columns(self.conn, &self.database, schema, relation, trace).map_err(exec_error)
    }
}

/// Applies the schema of a console. `read_only` cannot change an open database, so a
/// writable connection keeps it in the runner, which refuses a changing statement.
fn apply_context(
    conn: &Connection,
    context: &SessionContext,
    trace: &Option<TraceContext>,
) -> Result<(), ExecError> {
    let sql = match &context.schema {
        Some(schema) => format!("SET schema = {}", quote_identifier(schema, Dialect::DuckDb)),
        None => "RESET schema".to_owned(),
    };
    trace::observe_blocking(trace, &sql, || conn.execute_batch(&sql)).map_err(exec_error)
}

fn run(
    conn: &Connection,
    sql: &str,
    parameters: &[crate::sql::parameters::Parameter],
    mut sink: ResultSink,
) -> Result<StatementEnd, ExecError> {
    let mut statement = conn.prepare(sql).map_err(exec_error)?;
    let values: Vec<Box<dyn ToSql>> = parameters.iter().map(parameter_value).collect();
    check_stop(&sink)?;
    // The prepared statement tells the shape, but DuckDB answers every row change with
    // one `Count` column, also under `WITH`: a change without `RETURNING` goes through
    // `execute`, because the `Count` row belongs to the statement, not to the user.
    if statement.column_count() == 0 || changes_without_result(sql, Dialect::DuckDb) {
        let bound = values.iter().map(|value| value.as_ref() as &dyn ToSql);
        let changed = statement
            .execute(duckdb::params_from_iter(bound))
            .map_err(exec_error)?;
        let changed = counts_rows(sql, Dialect::DuckDb).then_some(changed as u64);
        let (rows, limit) = sink.finish_blocking();
        return Ok(StatementEnd {
            rows,
            has_columns: false,
            changed,
            limit,
        });
    }
    let bound = values.iter().map(|value| value.as_ref() as &dyn ToSql);
    // The stream keeps the result on the server side, so the row cap stops a large read
    // before the client holds every row.
    let batches = statement
        .stream_arrow(duckdb::params_from_iter(bound))
        .map_err(exec_error)?;
    let schema = batches.get_schema();
    let kinds: Vec<ColumnKind> = schema
        .fields()
        .iter()
        .map(|field| column_kind(field.data_type()))
        .collect();
    sink.set_typed_columns_blocking(
        schema.fields().iter().map(|f| f.name().clone()).collect(),
        schema
            .fields()
            .iter()
            .map(|f| Some(sql_type(f.data_type())))
            .collect(),
    );
    let read_only = is_plain_read(sql, Dialect::DuckDb);
    let mut cells = RowWriter::default();
    let mut storing = true;
    let mut stopped = false;
    for batch in batches {
        let batch = batch.map_err(exec_error)?;
        if !storing {
            continue;
        }
        for row in 0..batch.num_rows() {
            for (index, kind) in kinds.iter().enumerate() {
                write_cell(&mut cells, batch.column(index).as_ref(), row, *kind);
            }
            if sink.push_blocking(cells.finish()) != Flow::Continue {
                // A read ends in the client. A change that returns rows runs to its end,
                // because only the database can finish it.
                if read_only {
                    stopped = true;
                    break;
                }
                storing = false;
            }
        }
        if stopped {
            break;
        }
    }
    let (rows, limit) = sink.finish_blocking();
    Ok(StatementEnd {
        rows,
        has_columns: true,
        changed: None,
        limit,
    })
}

fn read_catalog(
    conn: &Connection,
    database: &str,
    trace: &Option<TraceContext>,
) -> duckdb::Result<Catalog> {
    // The current schema is the one of the session, which a console changes with
    // `SET schema`, as PostgreSQL reads it. A name with a dot is a schema of an attached
    // database.
    let anchor = crate::sql::quote_literal(database, Dialect::DuckDb);
    let sql = format!(
        "SELECT CASE WHEN current_database() = {anchor} THEN current_schema() \
         ELSE current_database() || '.' || current_schema() END"
    );
    let current: Option<String> =
        trace::observe_blocking(trace, &sql, || conn.query_row(&sql, [], |row| row.get(0)))?;
    // `duckdb_schemas`, `duckdb_tables`, and `duckdb_views` list the objects of every
    // database the session attached, and a schema name alone cannot reach one of its
    // schemas: a schema of another database keeps the `catalog.schema` name. The
    // catalogs of DuckDB itself stay out.
    let sql = format!(
        "SELECT CASE WHEN database_name = {anchor} THEN schema_name \
           ELSE database_name || '.' || schema_name END, database_name, schema_name \
         FROM duckdb_schemas() \
         WHERE database_name NOT IN ('system', 'temp') \
           AND schema_name NOT IN ('information_schema', 'pg_catalog') \
         ORDER BY 1"
    );
    let names: Vec<(String, String, String)> = trace::observe_blocking(trace, &sql, || {
        let mut statement = conn.prepare(&sql)?;
        let names = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?;
        names.collect()
    })?;

    let mut schemas = Vec::with_capacity(names.len());
    for (name, catalog, schema) in names {
        let catalog = crate::sql::quote_literal(&catalog, Dialect::DuckDb);
        let schema = crate::sql::quote_literal(&schema, Dialect::DuckDb);
        let sql = format!(
            "SELECT table_name, 'table' FROM duckdb_tables() \
             WHERE database_name = {catalog} AND schema_name = {schema} \
             UNION ALL \
             SELECT view_name, 'view' FROM duckdb_views() \
             WHERE database_name = {catalog} AND schema_name = {schema} AND NOT internal \
             ORDER BY 1"
        );
        let relations = trace::observe_blocking(trace, &sql, || {
            let mut statement = conn.prepare(&sql)?;
            let relations = statement.query_map([], |row| {
                let kind: String = row.get(1)?;
                Ok(Relation {
                    name: row.get(0)?,
                    kind: if kind == "view" {
                        RelationKind::View
                    } else {
                        RelationKind::Table
                    },
                    columns: Columns::NotLoaded,
                    foreign_keys: Vec::new(),
                    referencing: Vec::new(),
                    notes: Vec::new(),
                    comment: None,
                })
            })?;
            relations.collect()
        })?;
        schemas.push(Schema {
            name,
            relations,
            ..Schema::default()
        });
    }
    Ok(Catalog {
        schemas,
        current_schema: Some(current.unwrap_or_else(|| MAIN_SCHEMA.to_owned())),
    })
}

fn read_columns(
    conn: &Connection,
    database: &str,
    schema: &str,
    relation: &str,
    trace: &Option<TraceContext>,
) -> duckdb::Result<Vec<String>> {
    // A schema name with a dot is the `catalog.schema` name of an attached database.
    let (catalog, schema) = match schema.split_once('.') {
        Some((catalog, schema)) => (catalog, schema),
        None => (database, schema),
    };
    let sql = "SELECT column_name FROM duckdb_columns() \
               WHERE database_name = ?3 AND schema_name = ?2 AND table_name = ?1 \
               ORDER BY column_index";
    trace::observe_blocking(
        trace,
        format_args!("{sql}\nParameters: ?1={relation:?}, ?2={schema:?}, ?3={catalog:?}"),
        || {
            let mut statement = conn.prepare(sql)?;
            let names = statement.query_map((relation, schema, catalog), |row| row.get(0))?;
            names.collect()
        },
    )
}

pub(super) struct Interrupt(pub(super) Arc<InterruptHandle>);

#[async_trait]
impl Canceller for Interrupt {
    async fn cancel(&self) -> Result<(), String> {
        self.cancel_traced(None).await
    }
    async fn cancel_traced(&self, trace: Option<TraceContext>) -> Result<(), String> {
        trace::observe(trace, "duckdb_interrupt", async {
            self.0.interrupt();
            Ok(())
        })
        .await
    }
}

pub(super) struct DuckdbSession {
    pub(super) trace: Option<TraceContext>,
    pub(super) worker: Worker,
    pub(super) interrupt: Arc<Interrupt>,
    /// True when the database of the session lives in memory, so the session stays.
    pub(super) memory: bool,
    /// The read-only choice of the connection arrives at each reservation. A DuckDB
    /// connection cannot change its access mode, so a write is refused here.
    pub(super) read_only: bool,
    /// True for a read-only target. The view of a data file lives in a writable database
    /// in memory, so only this refusal protects it.
    pub(super) read_only_target: bool,
}

impl DuckdbSession {
    /// Refuses a statement that changes data on a read-only connection. A connection
    /// that opened its file with `access_mode = READ_ONLY` already refuses it.
    fn refuse_write(&self, sql: &str) -> Result<(), ExecError> {
        if self.read_only && changes_state(sql, Dialect::DuckDb) {
            return Err(ExecError::new(text::DUCKDB_READ_ONLY).fix(Some(Fix::ReadOnly)));
        }
        Ok(())
    }
}

#[async_trait]
impl Session for DuckdbSession {
    fn set_trace_context(&mut self, trace: Option<TraceContext>) {
        self.trace = trace.clone();
        self.worker.set_trace_context(trace);
    }

    fn canceller(&self) -> Arc<dyn Canceller> {
        trace::canceller(self.interrupt.clone(), &self.trace)
    }

    async fn apply_context(&mut self, context: &SessionContext) -> Result<(), ExecError> {
        self.read_only = context.read_only || self.read_only_target;
        self.worker.apply_context(context).await
    }

    async fn run(&mut self, sql: &str, sink: ResultSink) -> Result<StatementEnd, ExecError> {
        self.refuse_write(sql)?;
        self.worker.run(sql, &[], sink).await
    }

    async fn run_parameters(
        &mut self,
        sql: &str,
        parameters: &[crate::sql::parameters::Parameter],
        sink: ResultSink,
    ) -> Result<StatementEnd, ExecError> {
        self.refuse_write(sql)?;
        self.worker.run(sql, parameters, sink).await
    }

    async fn transaction_state(&mut self) -> TransactionState {
        self.worker.transaction_state().await
    }

    async fn control(&mut self, command: TransactionCommand) -> Result<(), ExecError> {
        self.worker.control(command).await
    }

    async fn run_setup(&mut self, sql: &str) -> Result<(), ExecError> {
        self.worker.run_setup(sql).await
    }

    /// A new connection is the only cleanup that removes temporary tables. A database
    /// in memory lives in this session, so the session stays and the cleanup keeps it.
    async fn reset(&mut self) -> ResetOutcome {
        if self.memory {
            ResetOutcome::Clean
        } else {
            ResetOutcome::Discard
        }
    }
}

#[async_trait]
impl CatalogRead for DuckdbSession {
    async fn read_catalog(&mut self) -> Result<Catalog, ExecError> {
        self.worker.read_catalog().await
    }

    async fn read_columns(
        &mut self,
        schema: &str,
        relation: &str,
    ) -> Result<Vec<String>, ExecError> {
        self.worker.read_columns(schema, relation).await
    }
}
