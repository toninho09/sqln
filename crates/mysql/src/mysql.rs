//! MySQL connector. The text protocol keeps the text of the database in each value.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use async_trait::async_trait;
use mysql_async::prelude::Queryable;
use mysql_async::{Conn, Error as DriverError, Opts};
use tokio::time::timeout;

use super::auto_tls::AutoTls;
use super::target::{Address, NetworkTarget};
use super::{
    Canceller, Capabilities, ConnectError, Connector, Namespace, Session, TransactionState,
    describe,
};
use crate::sql::Dialect;

mod cells;
mod connect;
mod error;
mod session;

use cells::*;
use connect::*;
use error::*;
use session::*;

/// `ER_QUERY_INTERRUPTED`: `KILL QUERY` stopped the statement.
const QUERY_INTERRUPTED: u16 = 1317;
/// The value of a binary column in the character set field of the protocol.
const BINARY_CHARSET: u16 = 63;
const TCP_KEEPALIVE: Duration = Duration::from_secs(30);
/// A statement with no effect. Its answer has the state of the transaction.
const STATUS_REQUEST: &str = "DO 0";
const CATALOG_SQL: &str = concat!(
    "SELECT s.SCHEMA_NAME, t.TABLE_NAME, t.TABLE_TYPE \
    FROM information_schema.SCHEMATA s \
    LEFT JOIN information_schema.TABLES t ON t.TABLE_SCHEMA = s.SCHEMA_NAME \
    WHERE ",
    sqln_sql::mysql_user_schemas!("s.SCHEMA_NAME"),
    " ORDER BY 1, 2"
);
/// The routines and triggers of each schema of `CATALOG_SQL`.
const OBJECTS_SQL: &str = concat!(
    "SELECT ROUTINE_SCHEMA, ROUTINE_NAME, LOWER(ROUTINE_TYPE), '' \
    FROM information_schema.ROUTINES \
    WHERE ",
    sqln_sql::mysql_user_schemas!("ROUTINE_SCHEMA"),
    " UNION ALL \
    SELECT TRIGGER_SCHEMA, TRIGGER_NAME, 'trigger', EVENT_OBJECT_TABLE \
    FROM information_schema.TRIGGERS \
    WHERE ",
    sqln_sql::mysql_user_schemas!("TRIGGER_SCHEMA")
);
/// The name, the type, the comment of each column, and whether it is in the primary key.
const COLUMNS_SQL: &str = "\
    SELECT COLUMN_NAME, COLUMN_TYPE, COLUMN_COMMENT, COLUMN_KEY = 'PRI' \
    FROM information_schema.COLUMNS \
    WHERE TABLE_SCHEMA = ? AND TABLE_NAME = ? ORDER BY ORDINAL_POSITION";
/// A view has the word `VIEW` as its comment, so a view gets no comment.
const RELATION_COMMENT_SQL: &str = "\
    SELECT CASE WHEN TABLE_TYPE = 'VIEW' THEN '' ELSE TABLE_COMMENT END \
    FROM information_schema.TABLES WHERE TABLE_SCHEMA = ? AND TABLE_NAME = ?";
const FOREIGN_KEYS_SQL: &str = "\
    SELECT CONSTRAINT_NAME, REFERENCED_TABLE_SCHEMA, REFERENCED_TABLE_NAME, COLUMN_NAME, \
    REFERENCED_COLUMN_NAME FROM information_schema.KEY_COLUMN_USAGE \
    WHERE TABLE_SCHEMA = ? AND TABLE_NAME = ? AND REFERENCED_TABLE_NAME IS NOT NULL \
    ORDER BY CONSTRAINT_NAME, ORDINAL_POSITION";
/// The keys of other tables that reach a relation, with the shape of `FOREIGN_KEYS_SQL`:
/// the column of the relation comes before the column of the other table.
const REFERENCING_KEYS_SQL: &str = "\
    SELECT CONSTRAINT_NAME, TABLE_SCHEMA, TABLE_NAME, REFERENCED_COLUMN_NAME, COLUMN_NAME \
    FROM information_schema.KEY_COLUMN_USAGE \
    WHERE REFERENCED_TABLE_SCHEMA = ? AND REFERENCED_TABLE_NAME = ? \
    ORDER BY TABLE_SCHEMA, TABLE_NAME, CONSTRAINT_NAME, ORDINAL_POSITION";
/// A session call that gets no answer in this time counts as lost.
const SESSION_LIMIT: Duration = Duration::from_secs(5);

pub struct MySqlConnector {
    target: NetworkTarget,
    auto_tls: AutoTls,
    /// The dialect of the modes that the last session read from the server.
    dialect: Mutex<Dialect>,
    /// True after the first session read the mode.
    mode_read: AtomicBool,
}

impl MySqlConnector {
    pub fn new(target: NetworkTarget) -> Self {
        Self {
            target,
            auto_tls: AutoTls::default(),
            dialect: Mutex::new(Dialect::MySql),
            mode_read: AtomicBool::new(false),
        }
    }
}

/// Returns the dialect of the modes of the session that change the lexical rules:
/// `NO_BACKSLASH_ESCAPES` and `ANSI_QUOTES`. A failed read fails the session: the checks
/// of a text cannot guess the mode.
async fn read_dialect(conn: &mut Conn, address: &Address) -> Result<Dialect, ConnectError> {
    let mode = conn
        .query_first::<String, _>("SELECT @@SESSION.sql_mode")
        .await
        .map_err(|error| connect_error(&error, address))?
        .unwrap_or_default();
    let has = |name: &str| mode.split(',').any(|item| item.eq_ignore_ascii_case(name));
    Ok(Dialect::mysql_with_modes(
        has("NO_BACKSLASH_ESCAPES"),
        has("ANSI_QUOTES"),
    ))
}

/// Opens one session with the resolved TLS mode of `target`.
async fn connect_once(target: NetworkTarget) -> Result<MySqlSession, ConnectError> {
    let options = driver_options(&target)?;
    let conn = Conn::new(options.clone())
        .await
        .map_err(|error| connect_error(&error, &target.address))?;
    let canceller = Arc::new(MySqlCanceller {
        options,
        connection: conn.id(),
    });
    Ok(MySqlSession {
        conn: Some(conn),
        canceller,
        database: target.database,
        transaction: TransactionState::None,
        running: false,
        status_is_current: true,
        connect_notice: None,
        trace: None,
        dialect: Dialect::MySql,
    })
}

#[async_trait]
impl Connector for MySqlConnector {
    fn dialect(&self) -> Dialect {
        *self.dialect.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn dialect_known(&self) -> bool {
        self.mode_read.load(Ordering::Relaxed)
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            namespace: Namespace::Database,
            transactions: true,
            parameters: true,
            startup_sql: true,
            ..Capabilities::default()
        }
    }

    async fn connect(&self) -> Result<Box<dyn Session>, ConnectError> {
        let (mut session, notice) = self.auto_tls.connect(&self.target, connect_once).await?;
        session.connect_notice = notice;
        let dialect = read_dialect(session.conn(), &self.target.address).await?;
        *self.dialect.lock().unwrap_or_else(PoisonError::into_inner) = dialect;
        self.mode_read.store(true, Ordering::Relaxed);
        // The local value keeps the mode of this session, also when two sessions open
        // together.
        session.dialect = dialect;
        Ok(Box::new(session))
    }

    async fn release(&self) {
        self.auto_tls.forget();
    }

    fn allow_plain_tls(&self) {
        self.auto_tls.allow_plain();
    }
}

struct MySqlCanceller {
    options: Opts,
    connection: u32,
}

impl MySqlCanceller {
    async fn kill_query(
        &self,
        trace: Option<crate::trace::TraceContext>,
    ) -> Result<(), DriverError> {
        let mut conn = Conn::new(self.options.clone()).await?;
        let sql = format!("KILL QUERY {}", self.connection);
        crate::trace::observe(trace, &sql, conn.query_drop(&sql)).await?;
        conn.disconnect().await
    }
}

#[async_trait]
impl Canceller for MySqlCanceller {
    async fn cancel(&self) -> Result<(), String> {
        self.cancel_traced(None).await
    }

    async fn cancel_traced(&self, trace: Option<crate::trace::TraceContext>) -> Result<(), String> {
        match timeout(SESSION_LIMIT, self.kill_query(trace)).await {
            Ok(Ok(())) => Ok(()),
            Ok(Err(error)) => Err(describe(&error)),
            Err(_) => Err("The cancel request got no answer.".to_owned()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grid::{Row, RowWriter, Value};
    use crate::target::{DatabricksOptions, Engine, KafkaOptions, Secret, Tls};
    use crate::{ErrorKind, Fix};
    use mysql_async::Column;
    use mysql_async::consts::ColumnType;
    use mysql_common::io::ParseBuf;
    use mysql_common::proto::MyDeserialize;
    use std::path::PathBuf;

    /// The character set of the text columns: `utf8_general_ci`.
    const TEXT_CHARSET: u16 = 33;

    /// Builds a target of the tests: a MySQL connection with the given address and TLS.
    fn target(address: Address, tls: Tls) -> NetworkTarget {
        NetworkTarget {
            engine: Engine::MySql,
            address,
            user: "user".to_owned(),
            password: Some(Secret::new("secret")),
            database: Some("shop".to_owned()),
            tls,
            kafka: KafkaOptions::default(),
            databricks: DatabricksOptions::default(),
            mongodb: Default::default(),
            elastic: Default::default(),
            http: Default::default(),
            local_port: None,
        }
    }

    /// A server error of the tests, as the server sends it.
    fn server_error(code: u16, message: &str) -> DriverError {
        DriverError::Server(mysql_async::ServerError {
            code,
            state: "42000".to_owned(),
            message: message.to_owned(),
        })
    }

    /// A failure of the socket of the connection.
    fn io_error() -> DriverError {
        DriverError::Io(mysql_async::IoError::Io(std::io::Error::other("closed")))
    }

    /// Builds a column of a result from the bytes of its definition, which the server
    /// sends the same way since MySQL 4.1: the catalog, five strings, and fixed fields.
    fn column(kind: ColumnType, charset: u16) -> Column {
        let mut bytes = Vec::new();
        for part in ["def", "", "", "", "c", "c"] {
            bytes.push(u8::try_from(part.len()).unwrap());
            bytes.extend_from_slice(part.as_bytes());
        }
        bytes.push(0x0c);
        bytes.extend_from_slice(&charset.to_le_bytes());
        bytes.extend_from_slice(&0u32.to_le_bytes());
        bytes.push(u8::from(kind));
        bytes.extend_from_slice(&0u16.to_le_bytes());
        bytes.push(0);
        bytes.extend_from_slice(&[0, 0]);
        Column::deserialize((), &mut ParseBuf(&bytes)).unwrap()
    }

    /// Writes one value of the driver in a row and returns the row, ready to read.
    fn written(column: &Column, value: Option<&mysql_async::Value>) -> Row {
        let mut writer = RowWriter::default();
        write_cell(&mut writer, value, column);
        writer.finish()
    }

    fn address() -> Address {
        Address::Tcp {
            host: "127.0.0.1".to_owned(),
            port: 3306,
        }
    }

    #[test]
    fn configuration_codes_give_their_fix() {
        let cases = [
            (1049, Some(Fix::Database)),
            (1130, Some(Fix::ServerRule)),
            (1040, Some(Fix::PoolLimit)),
            (1203, Some(Fix::PoolLimit)),
            (1142, Some(Fix::Privilege)),
            (1792, Some(Fix::ReadOnly)),
            (1290, Some(Fix::ServerReadOnly)),
            (1064, None),
        ];
        for (code, fix) in cases {
            let error = connect_error(&server_error(code, ""), &address());
            assert_eq!(error.fix, fix, "code {code}");
        }
        // In a statement, `1049` is a name of the SQL, not the database of the connection.
        assert_eq!(exec_error(&server_error(1049, ""), "USE x").fix, None);
        assert_eq!(
            exec_error(&server_error(1792, ""), "INSERT").fix,
            Some(Fix::ReadOnly)
        );
    }

    #[test]
    fn a_refused_port_asks_for_the_port() {
        let refused = DriverError::Io(mysql_async::IoError::Io(std::io::Error::from(
            std::io::ErrorKind::ConnectionRefused,
        )));
        assert_eq!(connect_error(&refused, &address()).fix, Some(Fix::Port));
        assert_eq!(connect_error(&io_error(), &address()).fix, None);
    }

    #[test]
    fn server_codes_give_their_kind() {
        let cases = [
            (1054, ErrorKind::Syntax),
            (1064, ErrorKind::Syntax),
            (1146, ErrorKind::Syntax),
            (1049, ErrorKind::Syntax),
            (1142, ErrorKind::Permission),
            (1045, ErrorKind::Auth),
            (1317, ErrorKind::Canceled),
            (3024, ErrorKind::Timeout),
            (1040, ErrorKind::Resource),
            (1235, ErrorKind::Unsupported),
            (2006, ErrorKind::Connection),
            (9999, ErrorKind::Other),
        ];
        for (code, kind) in cases {
            assert_eq!(code_kind(code), kind, "code {code}");
            assert_eq!(error_kind(&server_error(code, "")), kind, "code {code}");
        }
    }

    #[test]
    fn a_failure_of_the_socket_or_of_the_driver_ends_the_connection() {
        assert_eq!(error_kind(&io_error()), ErrorKind::Connection);
        let closed = DriverError::Driver(mysql_async::DriverError::ConnectionClosed);
        assert_eq!(error_kind(&closed), ErrorKind::Connection);
        let mixed = DriverError::Driver(mysql_async::DriverError::MixedParams);
        assert_eq!(error_kind(&mixed), ErrorKind::Other);
    }

    #[test]
    fn a_wrong_password_is_refused_and_keeps_the_text_of_the_driver() {
        for code in [1045, 1698] {
            let error = connect_error(&server_error(code, "Access denied for 'user'"), &address());
            assert!(error.password_refused, "code {code}");
            assert_eq!(error.kind, ErrorKind::Auth, "code {code}");
            assert!(error.message.contains("Access denied"), "{}", error.message);
        }
        let error = connect_error(&server_error(1064, "Syntax error"), &address());
        assert!(!error.password_refused);
        assert_eq!(error.kind, ErrorKind::Syntax);
        let error = connect_error(&io_error(), &address());
        assert!(!error.password_refused);
        assert_eq!(error.kind, ErrorKind::Connection);
    }

    #[test]
    fn a_syntax_error_carries_its_offset_in_the_statement() {
        let sql = "SELECT FORM t";
        let error = exec_error(
            &server_error(
                1064,
                "You have an error in your SQL syntax; near 'FORM' at line 1",
            ),
            sql,
        );
        assert_eq!(error.offset, Some(7));
        assert_eq!(error.kind, ErrorKind::Syntax);
        assert!(error.message.ends_with("(1064)"), "{}", error.message);
        let error = exec_error(&io_error(), sql);
        assert_eq!(error.offset, None);
        assert_eq!(error.kind, ErrorKind::Connection);
    }

    #[test]
    fn a_message_without_a_place_gives_no_offset() {
        assert_eq!(syntax_offset("Connection reset", "SELECT 1"), None);
        assert_eq!(syntax_offset("near 'FORM' somewhere", "SELECT 1"), None);
        assert_eq!(syntax_offset("near 'FORM' at line x", "SELECT 1"), None);
        // The text of the error is not on that line of the statement.
        assert_eq!(syntax_offset("near 'FORM' at line 1", "SELECT 1"), None);
        // A line beyond the statement has no place either.
        assert_eq!(syntax_offset("near 'SELECT' at line 9", "SELECT 1"), None);
    }

    #[test]
    fn only_a_server_error_has_a_code() {
        assert_eq!(server_code(&server_error(1317, "")), Some(1317));
        assert_eq!(server_code(&io_error()), None);
    }

    #[test]
    fn a_tcp_target_becomes_the_options_of_the_driver() {
        let target = target(
            Address::Tcp {
                host: "db".to_owned(),
                port: 3307,
            },
            Tls::Disabled,
        );
        let options = driver_options(&target).unwrap();
        assert_eq!(options.ip_or_hostname(), "db");
        assert_eq!(options.tcp_port(), 3307);
        assert_eq!(options.user(), Some("user"));
        assert_eq!(options.pass(), Some("secret"));
        assert_eq!(options.db_name(), Some("shop"));
        assert_eq!(options.socket(), None);
        assert_eq!(options.tcp_keepalive(), Some(TCP_KEEPALIVE));
        // The driver can move to a local socket that the user did not ask for.
        assert!(!options.prefer_socket());
        assert_eq!(options.ssl_opts(), None);
    }

    #[test]
    fn a_socket_target_without_a_database_stays_in_the_options() {
        let mut target = target(
            Address::Socket(PathBuf::from("/tmp/mysql.sock")),
            Tls::Disabled,
        );
        target.database = None;
        target.password = None;
        let options = driver_options(&target).unwrap();
        assert_eq!(options.socket(), Some("/tmp/mysql.sock"));
        assert_eq!(options.db_name(), None);
        assert_eq!(options.pass(), None);
    }

    #[test]
    fn the_connector_speaks_mysql() {
        let connector = MySqlConnector::new(target(
            Address::Tcp {
                host: "db".to_owned(),
                port: 3306,
            },
            Tls::Disabled,
        ));
        assert_eq!(connector.dialect(), Dialect::MySql);
        let capabilities = connector.capabilities();
        assert_eq!(capabilities.namespace, Namespace::Database);
        assert!(capabilities.transactions);
        assert!(capabilities.parameters);
    }

    #[test]
    fn numbers_and_binaries_come_from_the_column_type() {
        assert!(is_number(&column(
            ColumnType::MYSQL_TYPE_LONGLONG,
            BINARY_CHARSET
        )));
        assert!(is_number(&column(
            ColumnType::MYSQL_TYPE_NEWDECIMAL,
            TEXT_CHARSET
        )));
        assert!(is_number(&column(
            ColumnType::MYSQL_TYPE_YEAR,
            TEXT_CHARSET
        )));
        assert!(!is_number(&column(
            ColumnType::MYSQL_TYPE_VARCHAR,
            TEXT_CHARSET
        )));
        // Numbers also report the binary character set, so the type comes first.
        assert!(!is_binary(&column(
            ColumnType::MYSQL_TYPE_LONGLONG,
            BINARY_CHARSET
        )));
        assert!(is_binary(&column(
            ColumnType::MYSQL_TYPE_VAR_STRING,
            BINARY_CHARSET
        )));
        assert!(is_binary(&column(
            ColumnType::MYSQL_TYPE_BLOB,
            BINARY_CHARSET
        )));
        assert!(!is_binary(&column(
            ColumnType::MYSQL_TYPE_BLOB,
            TEXT_CHARSET
        )));
    }

    #[test]
    fn null_values_stay_null() {
        let column = column(ColumnType::MYSQL_TYPE_VARCHAR, TEXT_CHARSET);
        for value in [None, Some(mysql_async::Value::NULL)] {
            assert_eq!(written(&column, value.as_ref()).get(0), Some(Value::Null));
        }
    }

    #[test]
    fn numbers_render_as_numbers_only_in_number_columns() {
        let number = column(ColumnType::MYSQL_TYPE_LONGLONG, TEXT_CHARSET);
        let value = Some(mysql_async::Value::Int(5));
        assert_eq!(
            written(&number, value.as_ref()).get(0),
            Some(Value::Number("5"))
        );
        let text = column(ColumnType::MYSQL_TYPE_VARCHAR, TEXT_CHARSET);
        assert_eq!(
            written(&text, value.as_ref()).get(0),
            Some(Value::Text("5"))
        );
        // A date quotes its SQL text, which the trim of the quotes removes.
        let date = Some(mysql_async::Value::Date(2024, 1, 2, 3, 4, 5, 0));
        assert_eq!(
            written(&text, date.as_ref()).get(0),
            Some(Value::Text("2024-01-02 03:04:05"))
        );
    }

    #[test]
    fn bytes_follow_the_column_type_and_the_encoding() {
        let text = column(ColumnType::MYSQL_TYPE_VARCHAR, TEXT_CHARSET);
        let bytes = Some(mysql_async::Value::Bytes(b"abc".to_vec()));
        assert_eq!(
            written(&text, bytes.as_ref()).get(0),
            Some(Value::Text("abc"))
        );
        let number = column(ColumnType::MYSQL_TYPE_LONG, TEXT_CHARSET);
        let digits = Some(mysql_async::Value::Bytes(b"123".to_vec()));
        assert_eq!(
            written(&number, digits.as_ref()).get(0),
            Some(Value::Number("123"))
        );
        // A binary column keeps the bytes, with a text that reads as text.
        let binary = column(ColumnType::MYSQL_TYPE_BLOB, BINARY_CHARSET);
        match written(&binary, bytes.as_ref()).get(0) {
            Some(Value::Binary(value)) => {
                assert_eq!(value.text(), Some("abc"));
                assert_eq!(value.bytes(), b"abc".as_slice());
            }
            other => panic!("expected binary text, got {other:?}"),
        }
        // Bytes that are not text stay bytes.
        let broken = Some(mysql_async::Value::Bytes(vec![0xff, 0xfe]));
        match written(&text, broken.as_ref()).get(0) {
            Some(Value::Binary(value)) => {
                assert_eq!(value.text(), None);
                assert_eq!(value.bytes(), &[0xff, 0xfe][..]);
            }
            other => panic!("expected binary bytes, got {other:?}"),
        }
    }
}
