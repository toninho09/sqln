//! The checks of a config file and of its connections, before a load uses them.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use super::*;
use crate::connector::target::{
    Engine, cloud_id_address, consumer_group, http_header, mongodb_params, topic_filter,
    warehouse_id,
};
use crate::connector::{token, tunnel};
use crate::store::Scope;

pub(super) fn validate(file: &ConfigFile, scope: Scope) -> Result<(), String> {
    if file.version != VERSION {
        return Err(format!("The version must be {VERSION}."));
    }
    let preferences = &file.preferences;
    for (name, value) in [
        ("pageSize", preferences.page_size),
        ("rowCap", preferences.row_cap),
        ("gridBudgetBytes", preferences.grid_budget_bytes),
        ("undoLimitBytes", preferences.undo_limit_bytes),
    ] {
        if value == Some(0) {
            return Err(format!("{name} needs 1 or more."));
        }
    }
    if preferences.max_scan == Some(0) {
        return Err("maxScan needs 1 or more.".to_owned());
    }
    if preferences.batch_messages == Some(0) || preferences.batch_bytes == Some(0) {
        return Err("batchMessages and batchBytes need 1 or more.".to_owned());
    }
    if let Some(export) = &preferences.export {
        if scope == Scope::Project {
            return Err("export is valid only in the global file.".to_owned());
        }
        if export.batch == 0 {
            return Err("export.batch needs 1 or more.".to_owned());
        }
    }
    if let Some(import) = &preferences.import {
        if scope == Scope::Project {
            return Err("import is valid only in the global file.".to_owned());
        }
        if import.batch == 0 {
            return Err("import.batch needs 1 or more.".to_owned());
        }
        if import.record_mib == 0 {
            return Err("import.recordMib needs 1 or more.".to_owned());
        }
    }
    let mut ids = HashSet::new();
    let mut names = HashSet::new();
    for entry in &file.connections {
        let name = entry.name.trim().to_lowercase();
        if entry.id.trim().is_empty() || name.is_empty() {
            return Err("A connection needs an id and a name.".to_owned());
        }
        if !ids.insert(entry.id.clone()) {
            return Err(format!("Two connections use the id {}.", entry.id));
        }
        if !names.insert(name) {
            return Err(format!("Two connections use the name {}.", entry.name));
        }
        validate_entry(entry, scope)
            .map_err(|reason| format!("Connection {}: {reason}", entry.name))?;
    }
    Ok(())
}

/// A folder of the explorer. Each folder belongs to the file of one scope.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct FolderRef {
    pub scope: Scope,
    pub name: String,
}

/// Returns the reason that a folder name is not valid.
pub fn folder_error(name: &str) -> Option<&'static str> {
    if name.trim().is_empty() {
        Some("A folder needs a name.")
    } else if name.trim() != name {
        Some("A folder name cannot start or end with a space.")
    } else if name.chars().any(char::is_control) {
        Some("A folder name cannot hold control characters.")
    } else {
        None
    }
}

fn non_empty(value: Option<&String>) -> bool {
    value.is_some_and(|text| !text.trim().is_empty())
}

/// Checks a connection of any kind.
fn validate_entry(entry: &ConnectionEntry, scope: Scope) -> Result<(), String> {
    validate_common(entry, scope)?;
    validate_mask_columns(entry)?;
    validate_startup_sql(entry)?;
    match entry.kind.engine() {
        None => validate_file_entry(entry),
        Some(engine) => validate_network_entry(entry, engine),
    }
}

/// Checks the fields that every kind of connection has.
fn validate_common(entry: &ConnectionEntry, scope: Scope) -> Result<(), String> {
    if entry.credential == CredentialName::GlobalPlainText && scope == Scope::Project {
        return Err("globalPlainText is valid only in the global file.".to_owned());
    }
    if entry.pool.max_connections == 0 {
        return Err("pool.maxConnections needs 1 or more.".to_owned());
    }
    if [
        entry.sql_timeout_seconds,
        entry.connect_timeout_seconds,
        entry.idle_timeout_seconds,
    ]
    .contains(&Some(0))
    {
        return Err("A timeout needs 1 or more seconds.".to_owned());
    }
    if let Some(error) = entry.folder.as_deref().and_then(folder_error) {
        return Err(format!("folder: {error}"));
    }
    if let Some(command) = &entry.pre_connect {
        let Some(engine) = entry.kind.engine() else {
            return Err("preConnect is valid only for network connections.".to_owned());
        };
        let host = entry
            .cloud_id
            .as_deref()
            .and_then(|cloud_id| cloud_id_address(cloud_id).ok())
            .map(|(host, _)| host)
            .or_else(|| entry.host.clone())
            .unwrap_or_default();
        tunnel::check(command, engine, &host).map_err(|error| format!("preConnect: {error}"))?;
    }
    if let Some(command) = &entry.password_command {
        let Some(engine) = entry.kind.engine() else {
            return Err("passwordCommand is valid only for network connections.".to_owned());
        };
        token::check(command, engine).map_err(|error| format!("passwordCommand: {error}"))?;
        if entry.pre_connect.is_some() {
            return Err(format!(
                "passwordCommand: {}",
                crate::text::PASSWORD_COMMAND_PRE_CONNECT
            ));
        }
    }
    Ok(())
}

/// Checks a SQLite or a DuckDB connection.
fn validate_file_entry(entry: &ConnectionEntry) -> Result<(), String> {
    if !non_empty(entry.file.as_ref()) {
        return Err(match entry.kind {
            SourceKind::Duckdb => "A DuckDB connection needs a file.".to_owned(),
            _ => "A SQLite connection needs a file.".to_owned(),
        });
    }
    let duckdb_source =
        || crate::connector::duckdb::file_source(entry.file.as_deref().unwrap_or_default());
    if entry.kind == SourceKind::Duckdb
        && let Err(reason) = duckdb_source()
    {
        return Err(format!("file: {reason}"));
    }
    if let Some(storage) = &entry.storage {
        let bucket = matches!(
            duckdb_source(),
            Ok(crate::connector::duckdb::DuckdbSource::DataUrl(ref url)) if url.scheme.is_bucket()
        );
        if !bucket {
            return Err(
                "storage: Only a DuckDB connection with an s3, gs, or azure URL takes storage keys."
                    .to_owned(),
            );
        }
        if storage.access_key.trim().is_empty() {
            return Err("storage: The access key is empty.".to_owned());
        }
    }
    Ok(())
}

/// Checks the patterns of the hidden columns, which a connection of any kind has.
fn validate_mask_columns(entry: &ConnectionEntry) -> Result<(), String> {
    if entry.mask_columns.len() > 32
        || entry
            .mask_columns
            .iter()
            .any(|name| name.chars().count() > 128 || name.contains(char::is_control))
    {
        return Err(
            "maskColumns takes at most 32 names of 128 characters, without control characters."
                .to_owned(),
        );
    }
    Ok(())
}

/// Checks the statements that each session runs.
fn validate_startup_sql(entry: &ConnectionEntry) -> Result<(), String> {
    let Some(sql) = &entry.startup_sql else {
        return Ok(());
    };
    match entry
        .kind
        .startup_sql_refusal(sql, entry.read_only || entry.production)
    {
        Some(reason) => Err(reason.to_owned()),
        None => Ok(()),
    }
}

/// Checks a network connection.
fn validate_network_entry(entry: &ConnectionEntry, engine: Engine) -> Result<(), String> {
    validate_address(entry, engine)?;
    validate_engine_fields(entry, engine)?;
    validate_kafka(entry)?;
    validate_options(entry, engine)?;
    validate_tls(entry)
}

/// Checks the host, the user, the database, and the schemas.
fn validate_address(entry: &ConnectionEntry, engine: Engine) -> Result<(), String> {
    // A Cloud ID gives the host of an Elasticsearch connection.
    let has_host = non_empty(entry.host.as_ref()) || non_empty(entry.cloud_id.as_ref());
    if !has_host || (engine.needs_user() && !non_empty(entry.username.as_ref())) {
        return Err("A network connection needs host and username.".to_owned());
    }
    if entry
        .database
        .as_deref()
        .is_some_and(|name| !name.is_empty() && !engine.accepts_database(name))
    {
        return Err(engine.database_error().to_owned());
    }
    if !engine.accepts_socket()
        && entry
            .host
            .as_deref()
            .is_some_and(|host| host.starts_with('/'))
    {
        return Err(crate::text::socket_refused(engine.label()));
    }
    if matches!(engine, Engine::Kafka | Engine::Libsql) && !entry.schemas.is_empty() {
        return Err(format!("A {} connection has no schemas.", engine.label()));
    }
    if entry
        .schemas
        .iter()
        .any(|name| !engine.accepts_database(name))
    {
        return Err(match engine {
            Engine::Redis => "Each Redis database in schemas must be a number.".to_owned(),
            _ => format!("schemas: {}", engine.database_error()),
        });
    }
    Ok(())
}

/// Refuses the fields of one engine in a connection of another engine.
fn validate_engine_fields(entry: &ConnectionEntry, engine: Engine) -> Result<(), String> {
    let owned = [
        (
            Engine::Kafka,
            entry.sasl.is_some()
                || entry.schema_registry.is_some()
                || entry.consumer_group.is_some()
                || !entry.topics.is_empty()
                || entry.max_scan.is_some()
                || entry.batch_messages.is_some()
                || entry.batch_bytes.is_some(),
            "sasl, schemaRegistry, consumerGroup, topics, maxScan, batchMessages, and batchBytes are valid only for kafka.",
        ),
        (
            Engine::Mongodb,
            entry.srv || !entry.mongodb_options.is_empty(),
            "srv and mongodbOptions are valid only for mongodb.",
        ),
        (
            Engine::Elasticsearch,
            entry.elastic_auth.is_some() || entry.cloud_id.is_some(),
            "elasticAuth and cloudId are valid only for elasticsearch.",
        ),
        (
            Engine::Prometheus,
            entry.http_auth.is_some() || entry.http_header.is_some(),
            "promAuth and promHeader are valid only for prometheus.",
        ),
        (
            Engine::Loki,
            entry.loki_auth.is_some() || entry.loki_header.is_some(),
            "lokiAuth and lokiHeader are valid only for loki.",
        ),
        (
            Engine::Databricks,
            entry.warehouse.is_some(),
            "warehouse is valid only for databricks.",
        ),
    ];
    match owned
        .iter()
        .find(|(owner, used, _)| *used && *owner != engine)
    {
        Some((_, _, message)) => Err((*message).to_owned()),
        None => Ok(()),
    }
}

/// Checks the values of the Kafka fields.
fn validate_kafka(entry: &ConnectionEntry) -> Result<(), String> {
    if entry.max_scan == Some(0) {
        return Err(format!("maxScan: {}", crate::text::KAFKA_BAD_MAX_SCAN));
    }
    if entry.batch_messages == Some(0) || entry.batch_bytes == Some(0) {
        return Err("batchMessages and batchBytes need 1 or more.".to_owned());
    }
    consumer_group(entry.consumer_group.as_deref().unwrap_or_default())
        .map_err(|message| format!("consumerGroup: {message}"))?;
    // Each item is one pattern, so an item with a comma, a space, a control
    // character, or `!` alone is refused.
    for pattern in &entry.topics {
        if topic_filter(pattern).ok().as_deref() != Some(std::slice::from_ref(pattern)) {
            return Err(format!("topics: {}", crate::text::KAFKA_BAD_TOPICS));
        }
    }
    if let Some(registry) = &entry.schema_registry
        && !registry.url.starts_with("http://")
        && !registry.url.starts_with("https://")
    {
        return Err("schemaRegistry.url must start with http:// or https://.".to_owned());
    }
    Ok(())
}

/// Checks the values of the MongoDB, HTTP, Elasticsearch, and Databricks fields.
fn validate_options(entry: &ConnectionEntry, engine: Engine) -> Result<(), String> {
    mongodb_params(&mongodb_pairs(entry))
        .map_err(|message| format!("mongodbOptions: {message}"))?;
    for (key, header) in [
        ("promHeader", entry.http_header.as_ref()),
        ("lokiHeader", entry.loki_header.as_ref()),
    ] {
        if let Some(header) = header {
            http_header(header).map_err(|message| format!("{key}: {message}"))?;
        }
    }
    if let Some(cloud_id) = &entry.cloud_id {
        cloud_id_address(cloud_id).map_err(|message| format!("cloudId: {message}"))?;
        if entry
            .tls
            .as_ref()
            .is_some_and(|tls| tls.mode == TlsMode::Disabled)
        {
            return Err("cloudId always uses TLS, so tls.mode cannot be disabled.".to_owned());
        }
    }
    if engine == Engine::Databricks {
        warehouse_id(entry.warehouse.as_deref().unwrap_or_default())
            .map_err(|message| format!("warehouse: {message}"))?;
    }
    Ok(())
}

/// Checks the files of the `tls` object.
fn validate_tls(entry: &ConnectionEntry) -> Result<(), String> {
    let Some(tls) = &entry.tls else {
        return Ok(());
    };
    if tls.mode == TlsMode::Disabled
        && (tls.ca_file.is_some() || tls.client_cert.is_some() || tls.client_key.is_some())
    {
        return Err("TLS files need a connection with TLS.".to_owned());
    }
    if tls.client_cert.is_some() != tls.client_key.is_some() {
        return Err("A client certificate needs clientCert and clientKey.".to_owned());
    }
    Ok(())
}
