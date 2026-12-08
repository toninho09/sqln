//! Cassandra and ScyllaDB connector over the ScyllaDB driver. Each session of SQLN has its
//! own driver session, so `USE` and the keyspace of a console stay in that session. The
//! driver finds the nodes of the cluster from the host of the connection. CQL has no
//! transactions and no cancel, so a stop ends the wait only.

mod errors;
mod values;

use std::num::NonZeroUsize;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use futures_util::StreamExt as _;
use scylla::client::execution_profile::ExecutionProfile;
use scylla::client::session::Session as DriverSession;
use scylla::client::session_builder::SessionBuilder;
use scylla::client::{PoolSize, pager::QueryPager};
use scylla::value::{CqlValue, Row};
use tokio_util::sync::CancellationToken;

use self::errors::{connect_error, exec_error};
use crate::catalog::{Catalog, Columns, Relation, RelationKind, Schema};
use crate::connector::target::{Address, NetworkTarget, Tls};
use crate::connector::{
    Canceller, Capabilities, CatalogRead, ConnectError, Connector, ErrorKind, ExecError, Fix,
    Namespace, ResetOutcome, Session, SessionContext, StatementEnd, TransactionCommand,
    TransactionState, check_stop, tls,
};
use crate::grid::RowWriter;
use crate::sink::{Flow, ResultSink};
use crate::sql::parameters::Parameter;
use crate::sql::{Dialect, cql};
use crate::text;
use crate::trace::{self, TraceContext};

const KEYSPACES_SQL: &str = "SELECT keyspace_name FROM system_schema.keyspaces";
const TABLES_SQL: &str = "SELECT keyspace_name, table_name FROM system_schema.tables";
const VIEWS_SQL: &str = "SELECT keyspace_name, view_name FROM system_schema.views";
const COLUMNS_SQL: &str = "SELECT column_name, kind, position FROM system_schema.columns \
     WHERE keyspace_name = ? AND table_name = ?";

pub struct CassandraConnector {
    target: NetworkTarget,
}

impl CassandraConnector {
    pub fn new(target: NetworkTarget) -> Self {
        Self { target }
    }

    /// Builds the driver session. Each one has one connection to each node.
    async fn open(&self) -> Result<DriverSession, ConnectError> {
        let Address::Tcp { host, port } = &self.target.address else {
            return Err(ConnectError::new(text::socket_refused(
                self.target.engine.label(),
            )));
        };
        let (dial_host, dial_port) = self.target.dial(host, *port);
        let node = if dial_host.contains(':') {
            format!("[{dial_host}]:{dial_port}")
        } else {
            format!("{dial_host}:{dial_port}")
        };
        // SQLN applies its own statement time limit, so the driver has none.
        let profile = ExecutionProfile::builder().request_timeout(None).build();
        let mut builder = SessionBuilder::new()
            .known_node(node)
            .pool_size(PoolSize::PerHost(NonZeroUsize::MIN))
            .fetch_schema_metadata(false)
            .default_execution_profile_handle(profile.into_handle());
        if !self.target.user.is_empty() {
            let password = self
                .target
                .password
                .as_ref()
                .map_or("", |password| password.expose());
            builder = builder.user(&self.target.user, password);
        }
        // The driver gives no clear signal of a server without TLS, so the automatic mode
        // makes only its first attempt, as in Kafka and MongoDB.
        if let Tls::Verify(files) = self.target.first_tls() {
            let config = tls::node_client_config(&files, host)?;
            builder = builder.tls_context(Some(Arc::new(config)));
        }
        if let Some(keyspace) = &self.target.database {
            builder = builder.use_keyspace(keyspace, true);
        }
        builder
            .build()
            .await
            .map_err(|error| connect_error(&error, &self.target.address))
    }
}

#[async_trait]
impl Connector for CassandraConnector {
    fn dialect(&self) -> Dialect {
        Dialect::Cassandra
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            namespace: Namespace::Database,
            transactions: false,
            table_filters: true,
            data_edit: false,
            parameters: true,
            single_session: false,
        }
    }

    async fn connect(&self) -> Result<Box<dyn Session>, ConnectError> {
        let session = self.open().await?;
        Ok(Box::new(CassandraSession {
            session,
            canceller: Arc::new(CassandraCanceller::default()),
            start_keyspace: self.target.database.clone(),
            read_only: false,
            trace: None,
        }))
    }
}

/// Ends the wait of the statement in progress. CQL has no cancel, so the server can still
/// complete the statement.
#[derive(Default)]
struct CassandraCanceller {
    running: Mutex<Option<CancellationToken>>,
}

impl CassandraCanceller {
    fn running(&self) -> std::sync::MutexGuard<'_, Option<CancellationToken>> {
        self.running
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn start(&self) -> CancellationToken {
        let token = CancellationToken::new();
        *self.running() = Some(token.clone());
        token
    }

    fn end(&self) {
        *self.running() = None;
    }
}

#[async_trait]
impl Canceller for CassandraCanceller {
    async fn cancel(&self) -> Result<(), String> {
        if let Some(token) = self.running().as_ref() {
            token.cancel();
        }
        Ok(())
    }
}

struct CassandraSession {
    session: DriverSession,
    canceller: Arc<CassandraCanceller>,
    /// The keyspace of the connection. The cleanup returns to it.
    start_keyspace: Option<String>,
    read_only: bool,
    trace: Option<TraceContext>,
}

/// Returns true for a keyspace of the server, which the explorer hides.
fn is_system(keyspace: &str) -> bool {
    keyspace == "system" || keyspace.starts_with("system_")
}

/// Returns the text of a cell of a catalog read.
fn cell(value: Option<&CqlValue>) -> Option<String> {
    value.map(values::scalar)
}

impl CassandraSession {
    fn keyspace(&self) -> Option<String> {
        self.session
            .get_keyspace()
            .map(|keyspace| keyspace.as_str().to_owned())
    }

    async fn use_keyspace(&self, keyspace: &str) -> Result<(), ExecError> {
        if self.keyspace().as_deref() == Some(keyspace) {
            return Ok(());
        }
        self.session
            .use_keyspace(keyspace, true)
            .await
            .map_err(|error| exec_error(errors::use_keyspace(&error), &error))
    }

    /// Sends a statement, with its values when it has parameters.
    async fn send(
        &self,
        sql: &str,
        parameters: &[Parameter],
        sink: &mut ResultSink,
    ) -> Result<QueryPager, ExecError> {
        if parameters.is_empty() {
            check_stop(sink)?;
            return self
                .session
                .query_iter(sql, ())
                .await
                .map_err(|error| exec_error(errors::pager(&error), &error));
        }
        // The preparation is its own request, so a stop can come after it.
        let prepared = self
            .session
            .prepare(sql)
            .await
            .map_err(|error| exec_error(errors::prepare(&error), &error))?;
        let markers: Vec<_> = prepared
            .get_variable_col_specs()
            .iter()
            .map(|spec| spec.typ())
            .collect();
        let bound = values::bind(&markers, parameters)?;
        check_stop(sink)?;
        self.session
            .execute_iter(prepared, bound)
            .await
            .map_err(|error| exec_error(errors::pager(&error), &error))
    }

    /// Runs one statement and sends its rows. A page of a table tab skips its first rows.
    async fn read(
        &self,
        sql: &str,
        parameters: &[Parameter],
        sink: &mut ResultSink,
    ) -> Result<bool, ExecError> {
        let page = cql::parse_page(sql);
        let statement = page.map_or(sql, |page| page.select);
        let pager = self.send(statement, parameters, sink).await?;
        let specs = pager.column_specs();
        if specs.len() == 0 {
            return Ok(false);
        }
        let names = specs.iter().map(|spec| spec.name().to_owned()).collect();
        let types = specs
            .iter()
            .map(|spec| Some(spec.typ().to_string()))
            .collect();
        sink.set_typed_columns(names, types).await;
        let mut rows = pager
            .rows_stream::<Row>()
            .map_err(|error| ExecError::new(error.to_string()))?;
        let (mut skip, mut left) = page.map_or((0, usize::MAX), |page| (page.offset, page.count));
        let mut writer = RowWriter::default();
        while left > 0
            && let Some(row) = rows.next().await
        {
            let row = row.map_err(|error| exec_error(errors::next_row(&error), &error))?;
            if skip > 0 {
                skip -= 1;
                continue;
            }
            left -= 1;
            for value in &row.columns {
                values::push_cell(&mut writer, value.as_ref());
            }
            // The rest of the pages stay unread.
            if sink.push(writer.finish()).await != Flow::Continue {
                break;
            }
        }
        Ok(true)
    }

    /// Runs a catalog read and returns its cells as text.
    async fn query(
        &self,
        sql: &str,
        values: (&str, &str),
        bound: bool,
    ) -> Result<Vec<Vec<Option<String>>>, ExecError> {
        trace::observe(self.trace.clone(), sql, async {
            let pager = if bound {
                self.session.query_iter(sql, values).await
            } else {
                self.session.query_iter(sql, ()).await
            }
            .map_err(|error| exec_error(errors::pager(&error), &error))?;
            let mut rows = pager
                .rows_stream::<Row>()
                .map_err(|error| ExecError::new(error.to_string()))?;
            let mut cells = Vec::new();
            while let Some(row) = rows.next().await {
                let row = row.map_err(|error| exec_error(errors::next_row(&error), &error))?;
                cells.push(
                    row.columns
                        .iter()
                        .map(|value| cell(value.as_ref()))
                        .collect(),
                );
            }
            Ok(cells)
        })
        .await
    }

    async fn read_all(&self, sql: &str) -> Result<Vec<Vec<Option<String>>>, ExecError> {
        self.query(sql, ("", ""), false).await
    }
}

/// Returns the first two cells of each row that has both.
fn pairs(rows: Vec<Vec<Option<String>>>) -> impl Iterator<Item = (String, String)> {
    rows.into_iter().filter_map(|row| {
        let mut cells = row.into_iter();
        Some((cells.next()??, cells.next()??))
    })
}

/// The place of a column kind in the order of a table: the partition key, the clustering
/// columns, the static columns, and the other columns.
fn kind_order(kind: &str) -> u8 {
    match kind {
        "partition_key" => 0,
        "clustering" => 1,
        "static" => 2,
        _ => 3,
    }
}

#[async_trait]
impl Session for CassandraSession {
    fn set_trace_context(&mut self, trace: Option<TraceContext>) {
        self.trace = trace;
    }

    fn canceller(&self) -> Arc<dyn Canceller> {
        trace::canceller(self.canceller.clone(), &self.trace)
    }

    async fn apply_context(&mut self, context: &SessionContext) -> Result<(), ExecError> {
        self.read_only = context.read_only;
        match context.schema.as_ref().or(self.start_keyspace.as_ref()) {
            Some(keyspace) => self.use_keyspace(keyspace).await,
            None => Ok(()),
        }
    }

    async fn run(&mut self, sql: &str, sink: ResultSink) -> Result<StatementEnd, ExecError> {
        self.run_parameters(sql, &[], sink).await
    }

    async fn run_parameters(
        &mut self,
        sql: &str,
        parameters: &[Parameter],
        mut sink: ResultSink,
    ) -> Result<StatementEnd, ExecError> {
        if self.read_only && cql::changes_state(sql) {
            return Err(
                ExecError::with_kind(ErrorKind::Permission, text::CASSANDRA_READ_ONLY)
                    .fix(Some(Fix::ReadOnly)),
            );
        }
        let command = crate::sql::parameters::command(sql, parameters);
        let stop = self.canceller.start();
        let read = trace::observe(self.trace.clone(), command, async {
            tokio::select! {
                read = self.read(sql, parameters, &mut sink) => read,
                () = stop.cancelled() => Err(ExecError::with_kind(
                    ErrorKind::Canceled,
                    text::CASSANDRA_CANCELED,
                )),
            }
        })
        .await;
        self.canceller.end();
        let (rows, limit) = sink.finish().await;
        read.map(|has_columns| StatementEnd {
            rows,
            has_columns,
            changed: None,
            limit,
        })
    }

    async fn transaction_state(&mut self) -> TransactionState {
        TransactionState::None
    }

    async fn control(&mut self, _: TransactionCommand) -> Result<(), ExecError> {
        Err(ExecError::with_kind(
            ErrorKind::Unsupported,
            text::CASSANDRA_NO_TRANSACTIONS,
        ))
    }

    /// Returns to the keyspace of the connection. A session without one cannot leave the
    /// keyspace of a `USE`, so it closes, as in MySQL.
    async fn reset(&mut self) -> ResetOutcome {
        self.read_only = false;
        match (&self.start_keyspace, self.keyspace()) {
            (_, None) => ResetOutcome::Clean,
            (Some(start), Some(_)) => match self.use_keyspace(start).await {
                Ok(()) => ResetOutcome::Clean,
                Err(_) => ResetOutcome::Discard,
            },
            (None, Some(_)) => ResetOutcome::Discard,
        }
    }
}

#[async_trait]
impl CatalogRead for CassandraSession {
    async fn read_catalog(&mut self) -> Result<Catalog, ExecError> {
        let current = self.keyspace();
        let visible = |name: &str| !is_system(name) || current.as_deref() == Some(name);
        let mut names: Vec<String> = self
            .read_all(KEYSPACES_SQL)
            .await?
            .into_iter()
            .filter_map(|row| row.into_iter().next().flatten())
            .filter(|name| visible(name))
            .collect();
        names.sort();
        let mut schemas: Vec<Schema> = names
            .into_iter()
            .map(|name| Schema {
                name,
                ..Schema::default()
            })
            .collect();
        let relations = [
            (TABLES_SQL, RelationKind::Table),
            (VIEWS_SQL, RelationKind::View),
        ];
        for (sql, kind) in relations {
            for (keyspace, name) in pairs(self.read_all(sql).await?) {
                if let Some(schema) = schemas.iter_mut().find(|schema| schema.name == keyspace) {
                    schema.relations.push(Relation {
                        name,
                        kind,
                        columns: Columns::NotLoaded,
                        foreign_keys: Vec::new(),
                        referencing: Vec::new(),
                        notes: Vec::new(),
                    });
                }
            }
        }
        for schema in &mut schemas {
            schema.relations.sort_by(|a, b| a.name.cmp(&b.name));
        }
        Ok(Catalog {
            schemas,
            current_schema: current,
        })
    }

    async fn read_columns(
        &mut self,
        schema: &str,
        relation: &str,
    ) -> Result<Vec<String>, ExecError> {
        let rows = self.query(COLUMNS_SQL, (schema, relation), true).await?;
        let mut columns: Vec<(u8, i64, String)> = rows
            .into_iter()
            .filter_map(|row| {
                let mut cells = row.into_iter();
                let name = cells.next()??;
                let kind = cells.next().flatten().unwrap_or_default();
                let position = cells
                    .next()
                    .flatten()
                    .and_then(|position| position.parse().ok())
                    .unwrap_or_default();
                Some((kind_order(&kind), position, name))
            })
            .collect();
        // The key columns keep their order in the key: `position` is the index in the
        // partition key and in the clustering key. The other columns have the order of
        // their names, as `cqlsh` shows them.
        columns.sort_by(|a, b| {
            a.0.cmp(&b.0).then(if a.0 < 2 {
                a.1.cmp(&b.1)
            } else {
                a.2.cmp(&b.2)
            })
        });
        Ok(columns.into_iter().map(|(_, _, name)| name).collect())
    }
}
