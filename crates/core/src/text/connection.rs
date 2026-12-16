//! The connection form, credentials, trust, and connection changes.

use super::{HintPart, OPTION_CONNECT_WITHOUT_TLS, count, plural};

pub const FORM_GENERAL: &str = "General";
pub const FORM_ADDRESS: &str = "Address";
pub const FORM_CREDENTIALS: &str = "Credentials";
pub const FORM_SECURITY: &str = "Security";
pub const FORM_OPTIONS: &str = "Options";
pub const DISCONNECTED: &str = "Disconnected.";
pub const SESSION_IN_USE: &str =
    "A session is still in use: a running statement, an open transaction, or a pinned console.";
pub const NOT_CONNECTED: &str = "This connection has no open session.";
pub const FORM_TESTING: &str = "Testing the connection.";
pub const FORM_TEST_EXTENSION: &str = "The test waits for the DuckDB extension.";
pub const SCHEMA_LIST_READING: &str = "Reading the names.";
pub const NO_SCHEMA_MATCH: &str = "No name has this text.";
pub const FORM_TEST_OK: &str = "The connection works.";
pub fn form_file_missing(path: &str) -> String {
    format!("The file does not exist. Save asks before it creates the file: {path}")
}
pub const FORM_NO_CURRENT_FOLDER: &str =
    "SQLN cannot read the current folder. Write the full path of the file.";
pub const FORM_NAME_TAKEN: &str = "Another connection has this name.";
pub const FORM_NEEDS_NAME: &str = "The connection needs a name.";
pub const FORM_NEEDS_HOST: &str = "The connection needs a host.";
pub const FORM_NEEDS_USER: &str = "The connection needs a user.";
pub const FORM_NEEDS_FILE: &str = "SQLite needs a file.";
pub const FORM_URI_KIND: &str = "The connection text is for another database type.";
pub const FORM_POOL_ZERO: &str = "The pool limit must be 1 or more.";
pub const FORM_CLIENT_PAIR: &str = "A client certificate needs its file and its key.";
pub const FORM_TLS_FILES: &str = "TLS files need a connection with TLS.";
pub const FORM_TLS_FILES_AUTO: &str = "TLS files need the value \"Verify the certificate\".";
pub const FORM_CONNECTED: &str = "This connection is connected. Disconnect it or release its pinned console to change access, TLS, or the pool.";
pub const FIELD_KIND: &str = "Type";
pub const FIELD_NAME: &str = "Name";
pub const FIELD_FOLDER: &str = "Folder";
pub const FIELD_SCOPE: &str = "Scope";
pub const FIELD_ENTRY: &str = "Entry";
pub const FIELD_URI: &str = "URI";
pub const FIELD_HOST: &str = "Host or socket";
pub const FIELD_PORT: &str = "Port";
pub const FIELD_DATABASE: &str = "Database";
pub const FIELD_CATALOG: &str = "Catalog";
pub const FIELD_KEYSPACE: &str = "Keyspace";
pub const FIELD_WAREHOUSE: &str = "Warehouse";
pub const FIELD_TOKEN: &str = "Token";
pub const FIELD_SCHEMAS: &str = "Schemas";
pub const FIELD_DATABASES: &str = "Databases";
pub const FIELD_KEYSPACES: &str = "Keyspaces";
pub const FIELD_USER: &str = "User";
pub const FIELD_PASSWORD: &str = "Password";
pub const FIELD_CREDENTIAL: &str = "Credential";
pub const VALUE_VAULT: &str = "System vault";
pub const VALUE_SESSION: &str = "Session only";
pub const TITLE_TRUST: &str = "Confirm destination";
pub const TITLE_PROJECT_TRUST: &str = "Confirm project path";
pub const TITLE_COMMAND_TRUST: &str = "Confirm command";
pub const TITLE_VAULT: &str = "System vault";
pub const TITLE_PASSWORD: &str = "Password";
pub const OPTION_CONFIRM_DESTINATION: &str = "Confirm";
pub const OPTION_CONFIRM_COMMAND: &str = "Trust command";
pub const OPTION_SESSION: &str = "Use for this session";
pub const SAVE_IN_VAULT: &str = "Save in the system vault";
pub const BUTTON_CONNECT: &str = "Connect";
pub const AUTH_WAIT: &str = "Preparing credentials. The interface remains available.";
pub const AUTH_PROJECT_LABEL: &str = "Project";
pub const AUTH_COMMAND_LABEL: &str = "Command";
pub const AUTH_CANCELLED: &str = "Credential request canceled. No SQL starts from this request.";
pub fn delete_password_question(name: &str) -> String {
    format!(
        "Delete the saved password of {name}?\n\nOther copies of the project can use the same password."
    )
}

pub const AUTH_CHANGED: &str = "The connection or form changed. Start the operation again.";
pub const AUTH_SAVE_FAILED: &str =
    "The password is not saved. It stays in memory. Retry explicitly, or use it for this session.";
pub const AUTH_REFERENCE_FAILED: &str = "The vault holds the password, but SQLN cannot save its reference. Retry, or use it for this session.";
pub const AUTH_PLAIN_WARNING: &str = "Without a vault, SQLN can save the password in credentials.json, in the global folder. That file stores it in plain text.";
pub const AUTH_PASSWORD_ACCEPTED: &str =
    "The database accepts the password. Start the operation again.";
pub const AUTH_REFUSED_HINT: &[HintPart] = &[
    ("", "The database refused the last password"),
    ("Enter", "connects"),
    ("Esc", "cancels"),
];
pub const AUTH_SUSPENDED: &str = "The database refused the password again. SQLN stops new attempts on this connection.\nThe next action of yours asks for a password. A password that the database accepts, or a change to the connection, ends this state.";
pub const TITLE_PASSWORD_REFUSED: &str = "Password refused";
pub const TITLE_MIGRATION: &str = "Move the password to the vault";
pub const TITLE_DELETE_PASSWORD: &str = "Delete saved password";
pub const MIGRATION_QUESTION: &str = "This computer has a system vault now, and credentials.json holds this password in plain text.\nMove it to the vault?";
pub const MIGRATION_VERIFIED: &str = "The vault holds the password, and SQLN read it back.\nRemove the plain text copy from credentials.json?";
pub const MIGRATION_INCOMPLETE: &str =
    "The migration is not complete. The plain text password stays in credentials.json.";
pub const OPTION_MIGRATE: &str = "Move to the vault";
pub const OPTION_KEEP_PLAIN: &str = "Keep the plain text copy";
pub const OPTION_REMOVE_PLAIN: &str = "Remove the plain text copy";
pub const OPTION_SAVE_PLAIN: &str = "Save in plain text";
pub const OPTION_DELETE_PASSWORD: &str = "Delete password";
pub const OPTION_KEEP_PASSWORD: &str = "Keep password";
pub const SAVE_IN_PLAIN_TEXT: &str = "Save in plain text in credentials.json";
pub const PASSWORD_DELETED: &str = "The saved password is deleted.";
pub const PASSWORD_NOT_FOUND: &str = "This connection has no saved password.";
pub const AUTH_TRUST_BODY: &str = "Confirm this destination before SQLN sends credentials. A new project path also needs confirmation.";
pub const AUTH_COMMAND_BODY: &str =
    "SQLN runs this command on your computer before it connects. Trust it only if you know it.";
pub const AUTH_PASSWORD_HINT: &[HintPart] = &[
    ("Enter", "connects"),
    ("Tab", "changes field"),
    ("Esc", "cancels"),
];
pub const FIELD_TLS: &str = "TLS";
pub const FIELD_CA: &str = "CA file";
pub const FIELD_CLIENT_CERTIFICATE: &str = "Client certificate";
pub const FIELD_CLIENT_KEY: &str = "Client key";
pub const FIELD_FILE: &str = "File";
pub const FIELD_STORAGE_KEY: &str = "Access key";
pub const FORM_STORAGE_NEEDS_KEY: &str = "Storage settings need an access key.";
pub const FIELD_STORAGE_SECRET: &str = "Secret key";
pub const FIELD_STORAGE_REGION: &str = "Region";
pub const FIELD_STORAGE_ENDPOINT: &str = "Endpoint";
pub const TITLE_NETWORK_FILE: &str = "Network file";
pub const TITLE_COPY_FILE: &str = "Copy the file";
pub const OPTION_DOWNLOAD: &str = "Download";
pub const OPTION_COPY_FILE: &str = "Copy the file";
pub const STATUS_DOWNLOADING_EXTENSION: &str = "Downloading the DuckDB extension";
/// The limit of a copy of a data file from the network without a second question.
pub const URL_COPY_LIMIT: u64 = 1 << 30;

/// The byte limit after the copy has the required approval.
pub fn url_copy_limit(size: Option<u64>) -> u64 {
    size.unwrap_or(u64::MAX).max(URL_COPY_LIMIT)
}

/// The question of the DuckDB extension that reads a data file in place.
pub fn network_file(url: &str, extension: &str) -> String {
    format!(
        "The connection reads {url}.\nSQLN needs the DuckDB extension {extension} to read it in place. Download it from extensions.duckdb.org?\nSQLN installs it in the DuckDB extension folder of this user."
    )
}

/// The size of a data file for a question. A server does not always inform it.
pub fn network_file_size(size: Option<u64>) -> String {
    match size {
        Some(size) => format!("Size of the file: {}.", super::common::byte_size(size)),
        None => "The server does not inform the size of the file.".to_owned(),
    }
}

/// The question of a copy after a failed download of the extension.
pub fn network_file_download_failed(reason: &str) -> String {
    format!(
        "The download of the DuckDB extension failed: {reason}\nCopy the file to a temporary folder instead? SQLN removes the copy when the connection closes."
    )
}

/// The second question of a copy, for a large file or a file of an unknown size.
pub fn network_file_copy(size: Option<u64>) -> String {
    format!(
        "Copy the file to a temporary folder?\n{} SQLN removes the copy when the connection closes.",
        network_file_size(size)
    )
}

/// The reason of a connection that needs a DuckDB extension that is not installed.
pub fn extension_missing(extension: &str, url: &str) -> String {
    format!("The DuckDB extension {extension} is not installed. SQLN needs it to read {url}.")
}

/// The reason of a failed download of an extension.
pub fn extension_download_reason(reason: &str) -> String {
    format!("The download of the DuckDB extension failed: {reason}")
}

/// The failure of a download of an extension, with the next action.
pub fn extension_download_failed(reason: &str) -> String {
    format!(
        "{} Install the extension in this computer, then connect again.",
        extension_download_reason(reason)
    )
}

/// The question of a download of an extension, for the commands without the interface.
pub fn extension_download_question(extension: &str) -> String {
    format!(
        "The DuckDB extension {extension} is not installed. Download it from extensions.duckdb.org?"
    )
}

/// The question of the secret key of a bucket on the terminal.
pub fn storage_secret_prompt(key: &str, host: &str, endpoint: Option<&str>) -> String {
    use crate::grid::printable;

    // The secret goes to the endpoint, which a project file can set, so it shows.
    match endpoint {
        Some(endpoint) => format!(
            "Secret key for {} at {} via {}: ",
            printable(key),
            printable(host),
            printable(endpoint)
        ),
        None => format!("Secret key for {} at {}: ", printable(key), printable(host)),
    }
}

/// The progress of a copy of a data file.
pub fn url_copy_progress(bytes: u64, total: Option<u64>) -> String {
    match total {
        Some(total) if total >= bytes && total > 0 => {
            let percent = bytes * 100 / total;
            format!(
                "Copying the file: {percent}% ({} of {}).",
                super::common::byte_size(bytes),
                super::common::byte_size(total)
            )
        }
        Some(total) => format!(
            "Copying the file: {} of {}.",
            super::common::byte_size(bytes),
            super::common::byte_size(total)
        ),
        None => format!("Copying the file: {}.", super::common::byte_size(bytes)),
    }
}

pub const URL_COPY_START_FAILED: &str =
    "SQLN cannot create a temporary folder for the copy. Check access to the temporary folder.";

pub fn url_copy_stopping() -> &'static str {
    "Stopping the copy…"
}
pub const FIELD_FOREIGN_KEYS: &str = "foreign_keys";
pub const FIELD_BUSY: &str = "Lock limit (seconds)";
pub const FIELD_POOL: &str = "Pool limit";
pub const FIELD_READ_ONLY: &str = "Read only";
pub const FIELD_PRODUCTION: &str = "Production";
pub const FIELD_MASK_COLUMNS: &str = "Hide columns";
pub const FORM_MASK_COLUMNS_LONG: &str =
    "Hide columns takes at most 32 names of 128 characters, without control characters.";
/// The note of a save whose hidden patterns match no loaded column.
pub fn mask_unmatched(patterns: &[String]) -> String {
    format!(
        "Saved. No loaded column matches the hidden pattern {}. Columns load as you open tables, so check the spelling.",
        patterns.join(", ")
    )
}
pub const FIELD_SRV: &str = "SRV record";
pub const FIELD_CLOUD_ID: &str = "Cloud ID";
pub const FIELD_AUTH: &str = "Sign in with";
pub const FIELD_API_KEY: &str = "API key";
pub const VALUE_AUTH_PASSWORD: &str = "User and password";
pub const VALUE_AUTH_API_KEY: &str = "API key";
pub const VALUE_AUTH_BEARER: &str = "Bearer token";
pub const VALUE_AUTH_HEADER: &str = "Authorization header";
pub const FIELD_HEADER: &str = "Header";
pub const FORM_CLOUD_ID_TLS: &str = "A Cloud ID always uses TLS. Choose Auto or Verify.";
pub const FIELD_CONNECT: &str = "Connect limit (seconds)";
pub const FIELD_SQL_TIMEOUT: &str = "Statement (s, 0 = none)";
pub const FIELD_PRE_CONNECT: &str = "Run before connecting";
pub const FIELD_PASSWORD_COMMAND: &str = "Password command";
pub const FIELD_IDLE_TIMEOUT: &str = "Idle limit (s, 0 = none)";
pub const BUTTON_TEST: &str = "Test connection";
pub const BUTTON_SAVE: &str = "Save";
pub const BUTTON_DISCONNECT: &str = "Disconnect";
pub const VALUE_POSTGRES: &str = "PostgreSQL";
pub const VALUE_MYSQL: &str = "MySQL";
pub const VALUE_REDIS: &str = "Redis/Valkey";
pub const VALUE_KAFKA: &str = "Kafka";
pub const VALUE_DATABRICKS: &str = "Databricks";
pub const VALUE_CLICKHOUSE: &str = "ClickHouse";
pub const VALUE_TRINO: &str = "Trino";
pub const VALUE_LIBSQL: &str = "libSQL/Turso";
pub const VALUE_MONGODB: &str = "MongoDB";
pub const VALUE_ELASTICSEARCH: &str = "Elasticsearch/OpenSearch";
pub const VALUE_PROMETHEUS: &str = "Prometheus";
pub const VALUE_LOKI: &str = "Loki";
pub const VALUE_CASSANDRA: &str = "Cassandra/ScyllaDB";
pub const CONNECTION_NOT_FOUND: &str = "Connection not found. Check --connection and --scope.";
pub const CONNECTION_AMBIGUOUS: &str =
    "The connection name is ambiguous. Set --scope global or --scope project.";
pub const VALUE_SQLITE: &str = "SQLite";
pub const VALUE_DUCKDB: &str = "DuckDB";
pub const VALUE_SCOPE_PROJECT: &str = "Project";
pub const VALUE_SCOPE_GLOBAL: &str = "Global";
pub const VALUE_FIELDS: &str = "Fields";
pub const VALUE_URI: &str = "URI";
pub const VALUE_TLS_AUTO: &str = "Automatic";
pub const VALUE_TLS_VERIFY: &str = "Verify the certificate";
pub const VALUE_TLS_OFF: &str = "Off";
pub const VALUE_DEFAULT: &str = "Default";
pub const VALUE_ON: &str = "On";
pub const VALUE_OFF: &str = "Off";
pub fn on_off(value: bool) -> &'static str {
    if value { VALUE_ON } else { VALUE_OFF }
}
pub fn default_value(value: &str) -> String {
    format!("{VALUE_DEFAULT}: {value}")
}
pub const TITLE_NEW_CONNECTION: &str = "New connection";
pub const TITLE_REMOVE_CONNECTION: &str = "Remove connection";
pub const TITLE_CHANGE_CONNECTION: &str = "Change connection";
pub const OPTION_CHANGE: &str = "Change connection";
pub const CONNECTION_CHANGE_BUSY: &str = "End the execution and the transaction before the change.";
pub const CONNECTION_CHANGE_PENDING: &str =
    "The connection change is in progress. Try again after it completes.";
pub const NO_OTHER_CONNECTION: &str = "No other connection is available.";

pub fn change_connection(
    name: &str,
    current: &str,
    target: &str,
    folder: &str,
    moves: bool,
) -> String {
    let files = if moves {
        "The files move to"
    } else {
        "The files stay in"
    };
    format!(
        "Move {name} from {current} to {target}?\n\n{files} {folder}.\n\
         SQLN saves the text first, and it runs no SQL.\n\
         The results and the schema choice end. The Messages history stays."
    )
}

pub fn value_too_large(rows: usize) -> String {
    format!(
        "{} read. A value is larger than the data budget, so the read stopped.",
        plural(rows, "row")
    )
}

pub fn form_needs_number(label: &str) -> String {
    format!("{label} needs a number.")
}

pub fn remove_connection(name: &str, file: Option<&str>) -> String {
    let place = file.map_or_else(String::new, |file| format!(" from {file}"));
    format!(
        "Remove the definition of {name}{place}? Its open consoles stay, and they cannot run. The scripts of the connection stay on disk, in the list of scripts without a connection."
    )
}

pub fn connection_in_use(console: &str) -> String {
    format!("{console} has an execution or a transaction. End it first.")
}

pub fn value_title(column: &str, row: usize) -> String {
    format!(" {column} · row {} ", count(row + 1))
}

pub fn value_footer(chars: usize, kind: &str) -> String {
    format!(" {} · {kind} ", plural(chars, "character"))
}

pub const VALUE_TEXT: &str = "text";
pub const VALUE_JSON: &str = "JSON";
pub const VALUE_JSON_ORIGINAL: &str = "JSON, original";
pub const VALUE_NUMBER: &str = "number";
pub const VALUE_BINARY: &str = "binary";
pub const VALUE_NULL: &str = "NULL";

pub const CONNECT_LIMIT_ENDED: &str = "The connection time limit ended.";

pub const PRE_CONNECT_ENGINE: &str = "Kafka, MongoDB, and Cassandra cannot use a command before the connection: the server gives its own addresses.";
pub const PRE_CONNECT_SOCKET: &str = "A command before the connection needs a host, not a socket.";
pub const PRE_CONNECT_LINE: &str =
    "The command before the connection must be one line without control characters.";
pub const PRE_CONNECT_PORT: &str =
    "The command before the connection must use SQLN_LOCAL_PORT as its local port.";
pub const PRE_CONNECT_ADDRESS: &str =
    "An HTTP source with a command before the connection needs a host name, not an IP address.";

pub const PASSWORD_COMMAND_ENGINE: &str =
    "Only PostgreSQL and MySQL connections can take the password from a command.";
pub const PASSWORD_COMMAND_LINE: &str =
    "The password command must be one line without control characters.";
pub const PASSWORD_COMMAND_PRE_CONNECT: &str = "A password command cannot work with a command before the connection: the tunnel stays open, and the token changes at each session.";
pub const PASSWORD_COMMAND_LINE_OUTPUT: &str =
    "The password command wrote more than one line. A token is one line.";
pub const PASSWORD_COMMAND_EMPTY: &str = "The password command wrote no token.";
pub const PASSWORD_COMMAND_LONG: &str =
    "The password command wrote more than 16 KiB. A token is shorter.";
pub const PASSWORD_COMMAND_STOPPED: &str =
    "SQLN stopped the password command, because the connection closed.";
pub const PASSWORD_COMMAND_LIMIT: &str = "The password command did not end in time.";

pub fn password_command_no_start(error: &std::io::Error) -> String {
    format!("SQLN cannot start the password command: {error}")
}

/// The command ended with an error. `messages` are the first line of its standard error.
pub fn password_command_ended(status: &str, messages: &str) -> String {
    let ended = format!("The password command failed ({status}).");
    if messages.is_empty() {
        ended
    } else {
        format!("{ended} It wrote: {messages}")
    }
}

/// The server refused the token that the command wrote.
pub const PASSWORD_COMMAND_REFUSED: &str = "The server refused the token of the password command. Check the user, the region, and the TLS mode of the connection.";

pub const PRE_CONNECT_STOPPED: &str =
    "SQLN stopped the command before the connection, because the connection closed.";

pub fn pre_connect_no_port(error: &std::io::Error) -> String {
    format!("SQLN cannot find a free local port: {error}")
}

pub fn pre_connect_no_start(error: &std::io::Error) -> String {
    format!("SQLN cannot start the command before the connection: {error}")
}

/// The command ended before it opened its local port. `messages` are its last lines.
pub fn pre_connect_ended(status: &str, messages: &str) -> String {
    let ended = format!(
        "The command before the connection ended before it opened SQLN_LOCAL_PORT ({status})."
    );
    if messages.is_empty() {
        ended
    } else {
        format!("{ended} It wrote: {messages}")
    }
}

/// The line that tells the user which configuration can correct a failure.
pub fn fix_hint(fix: crate::failure::Fix) -> String {
    use crate::failure::Fix;
    let advice = match fix {
        Fix::TlsOff => format!(
            "the server has no TLS. In the connection, set {FIELD_TLS} to {VALUE_TLS_AUTO} or {VALUE_TLS_OFF}."
        ),
        Fix::PlainFallback => format!(
            "the remote server has no TLS, so the password and the data would travel without encryption. In the interface, answer \"{OPTION_CONNECT_WITHOUT_TLS}\"; with --execute, describe, or watch, use --yes; or in the connection set {FIELD_TLS} to {VALUE_TLS_OFF}."
        ),
        Fix::TlsOn => format!(
            "the server needs TLS. In the connection, set {FIELD_TLS} to {VALUE_TLS_AUTO} or \"{VALUE_TLS_VERIFY}\"."
        ),
        Fix::CertificateIssuer => format!(
            "SQLN does not trust the authority of the server certificate. Set {FIELD_CA} to the certificate of that authority."
        ),
        Fix::CertificateName => format!(
            "the server certificate is for another name. Set {FIELD_HOST} to a name of the certificate."
        ),
        Fix::CertificateDate => "the server certificate is expired or not valid yet. Ask the administrator of the server for a new certificate, or check the clock of this computer.".to_owned(),
        Fix::Database => format!("the database does not exist. Change {FIELD_DATABASE}."),
        Fix::Host => format!("SQLN cannot find or reach this host. Change {FIELD_HOST}, or check the network."),
        Fix::Port => format!(
            "nothing accepts connections at this port. Change {FIELD_PORT}, or start the server."
        ),
        Fix::Socket => format!("the socket file does not exist. Change {FIELD_HOST}, or start the server."),
        Fix::PreConnect => format!(
            "check {FIELD_PRE_CONNECT} in the connection, or run the command in a shell."
        ),
        Fix::PasswordCommand => format!(
            "check {FIELD_PASSWORD_COMMAND} in the connection, or run the command in a shell."
        ),
        Fix::File => format!("SQLN cannot open the file. Change {FIELD_FILE}, or check its permissions."),
        Fix::ServerRule => format!(
            "a rule of the server refuses this user, host, or TLS mode, such as pg_hba.conf. Change {FIELD_USER} or {FIELD_TLS}, or ask the administrator of the server."
        ),
        Fix::PoolLimit => format!(
            "the server has no free connection. Lower {FIELD_POOL} in the connection, or close other clients."
        ),
        Fix::ConnectLimit => format!(
            "check {FIELD_HOST} and {FIELD_PORT}, or increase {FIELD_CONNECT} in the connection."
        ),
        Fix::ReadOnly => format!(
            "this connection is read only. Turn off {FIELD_READ_ONLY} in the connection to write."
        ),
        Fix::ServerReadOnly => "the server, the file, or the transaction is read only. Connect to a server that accepts writes, or end the read-only transaction.".to_owned(),
        Fix::Privilege => format!(
            "the user of this connection lacks the privilege. Change {FIELD_USER}, or ask the administrator for the privilege."
        ),
        Fix::SqlTimeout => format!(
            "increase \"{FIELD_SQL_TIMEOUT}\" in the connection, or make the statement faster."
        ),
        Fix::LockLimit => format!(
            "another process holds the lock of the file. Increase {FIELD_BUSY} in the connection, or close the other process."
        ),
    };
    format!("Hint: {advice}")
}

pub const STARTUP_SQL_UNSUPPORTED: &str = "This source does not run startup SQL.";
pub const FIELD_STARTUP_SQL: &str = "Startup SQL";
pub const STARTUP_SQL_HINT: &str = "Ctrl+S keep · Esc cancel";
pub const STARTUP_SQL_SOURCE: &str =
    "Startup SQL applies to PostgreSQL, MySQL, SQLite, and DuckDB connections.";
pub const STARTUP_SQL_LONG: &str =
    "Startup SQL takes at most 4096 characters, without control characters.";
pub const STARTUP_SQL_GUARDED: &str = "A read-only or production connection runs only SET, RESET, and USE of the session as startup SQL, because the startup runs before the session turns read-only.";

/// The failure of a statement of the startup SQL of a connection, numbered from 1.
pub fn startup_sql_failed(index: usize, error: &str) -> String {
    format!("Startup statement {index} failed: {error}")
}
