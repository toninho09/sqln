//! Reading a connection text: the target of the command line and the URI of a network database.

use std::path::{Path, PathBuf};

use super::*;
use crate::connector::duckdb::DataFormat;
use crate::text;

/// The scheme that marks a DuckDB target.
const DUCKDB_SCHEME: &str = "duckdb:";

/// Reads the target of the command line. A text with a scheme is a URI. A text with the
/// `duckdb:` scheme, or the path of a data file, is a DuckDB target. Any other text is
/// the path of a SQLite file.
pub fn open_target(text: &str) -> Result<OpenTarget, String> {
    if let Some(rest) = text.strip_prefix(DUCKDB_SCHEME) {
        // `duckdb:` names the empty text, and `duckdb::memory:` keeps `:memory:`. Both
        // open one database in memory.
        return Ok(OpenTarget::Duckdb(rest.to_owned()));
    }
    if text.contains("://") {
        parse_uri_options(text).map(|(target, options)| OpenTarget::Network {
            target: Box::new(target),
            options,
        })
    } else if DataFormat::of(Path::new(text)).is_some() {
        Ok(OpenTarget::Duckdb(text.to_owned()))
    } else {
        Ok(OpenTarget::File(PathBuf::from(text)))
    }
}

impl NetworkTarget {
    /// Returns true when the command line asks for a password or a token.
    pub fn needs_password(&self) -> bool {
        self.engine.needs_password()
            || match self.engine {
                Engine::Prometheus | Engine::Loki => match self.http.auth {
                    HttpAuth::Basic => !self.user.is_empty(),
                    HttpAuth::Bearer | HttpAuth::Header => true,
                },
                _ => false,
            }
    }

    /// Returns the prompt when the password field holds a token or a header value.
    pub fn secret_prompt(&self) -> Option<String> {
        let api = matches!(self.engine, Engine::Prometheus | Engine::Loki);
        if api && self.http.auth == HttpAuth::Header {
            Some(format!(
                "{} Authorization header value: ",
                self.engine.label()
            ))
        } else if self.engine.uses_token() || api && self.http.auth == HttpAuth::Bearer {
            Some(text::token_prompt(self.engine.label()))
        } else {
            None
        }
    }

    /// The host and the port of the TCP connection to `host` and `port`. With a command
    /// before the connection, the command forwards a local port. The host name stays for
    /// TLS and for the password.
    pub fn dial<'a>(&self, host: &'a str, port: u16) -> (&'a str, u16) {
        match self.local_port {
            Some(local) => ("127.0.0.1", local),
            None => (host, port),
        }
    }

    /// Returns a name for the interface. It never holds the password.
    pub fn label(&self) -> String {
        let place = match &self.address {
            Address::Tcp { host, port } => format!("{host}:{port}"),
            Address::Socket(path) => path.display().to_string(),
        };
        match &self.database {
            Some(database) => format!("{place}/{database}"),
            None => place,
        }
    }
}

pub(crate) fn percent_decode(text: &str, name: &str) -> Result<String, String> {
    let bytes = text.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] != b'%' {
            decoded.push(bytes[index]);
            index += 1;
            continue;
        }
        let code = bytes
            .get(index + 1..index + 3)
            .and_then(|code| std::str::from_utf8(code).ok())
            .and_then(|code| u8::from_str_radix(code, 16).ok())
            .ok_or_else(|| format!("The {name} has a bad percent code."))?;
        decoded.push(code);
        index += 3;
    }
    String::from_utf8(decoded).map_err(|_| format!("The {name} is not valid UTF-8."))
}

/// The values of the query part of a connection text.
#[derive(Default)]
struct Parameters {
    tls_mode: Option<String>,
    ca: Option<PathBuf>,
    certificate: Option<PathBuf>,
    key: Option<PathBuf>,
    socket: Option<PathBuf>,
    sasl: Option<Sasl>,
    registry: Option<String>,
    group: Option<String>,
    topics: Vec<String>,
    warehouse: Option<String>,
    mongodb: Vec<(String, String)>,
    /// The `tls` parameter of a MongoDB text.
    mongodb_tls: Option<bool>,
    /// The `auth=apikey` parameter of an Elasticsearch text.
    api_key: bool,
    cloud_id: Option<String>,
    /// The `auth=basic`, `auth=bearer`, or `auth=header` parameter. Elasticsearch takes
    /// `basic` too, as its mode without an API key.
    http_auth: Option<HttpAuth>,
    /// The `header=<Name>: <value>` parameter of a Prometheus or a Loki text.
    http_header: Option<String>,
    options: ConnectionOptions,
}

impl Parameters {
    pub(super) fn parse(query: &str) -> Result<Self, String> {
        let mut parameters = Self::default();
        for pair in query.split('&').filter(|pair| !pair.is_empty()) {
            let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
            let value = percent_decode(value, name)?;
            match name {
                "sslmode" => parameters.tls_mode = Some(value.to_ascii_lowercase()),
                "sslrootcert" => parameters.ca = Some(value.into()),
                "sslcert" => parameters.certificate = Some(value.into()),
                "sslkey" => parameters.key = Some(value.into()),
                "host" | "socket" if value.starts_with('/') => {
                    parameters.socket = Some(value.into());
                }
                "sasl" => {
                    parameters.sasl = Some(
                        Sasl::parse(&value)
                            .ok_or("sasl must be plain, scram-sha-256, or scram-sha-512.")?,
                    );
                }
                "registry" if !value.is_empty() => parameters.registry = Some(value),
                "group" => parameters.group = consumer_group(&value)?,
                "topics" => parameters.topics = topic_filter(&value)?,
                "warehouse" => parameters.warehouse = Some(warehouse_id(&value)?),
                "auth" => {
                    let value = value.to_ascii_lowercase();
                    (parameters.api_key, parameters.http_auth) = match value.as_str() {
                        "apikey" => (true, None),
                        "basic" => (false, Some(HttpAuth::Basic)),
                        "bearer" => (false, Some(HttpAuth::Bearer)),
                        "header" => (false, Some(HttpAuth::Header)),
                        _ => {
                            return Err("auth must be basic, apikey, bearer, or header.".to_owned());
                        }
                    };
                }
                "cloud_id" if !value.is_empty() => parameters.cloud_id = Some(value),
                "header" if !value.is_empty() => parameters.http_header = Some(value),
                "tls" | "ssl" => {
                    parameters.mongodb_tls = Some(match value.as_str() {
                        "true" => true,
                        "false" => false,
                        _ => return Err(format!("{name} must be true or false.")),
                    });
                }
                other if MONGODB_PARAMS.contains(&other) => {
                    parameters.mongodb.push((other.to_owned(), value));
                }
                other => match OptionName::from_param(other) {
                    Some(option) => parameters.options.set(option, &value, other)?,
                    None => return Err(format!("Unknown connection parameter: {other}")),
                },
            }
        }
        Ok(parameters)
    }

    /// Without `sslmode` and without TLS files, the mode is `Auto`. TLS files without
    /// `sslmode` ask for TLS.
    pub(super) fn tls(self) -> Result<Tls, String> {
        let client = match (self.certificate, self.key) {
            (Some(certificate), Some(key)) => Some(ClientCertificate { certificate, key }),
            (None, None) => None,
            _ => return Err("A client certificate needs sslcert and sslkey.".to_owned()),
        };
        let wanted = match self.tls_mode.as_deref() {
            None if self.ca.is_none() && client.is_none() => return Ok(Tls::Auto),
            None => true,
            Some("disable") => false,
            Some("require" | "verify-ca" | "verify-full") => true,
            Some(mode) => {
                return Err(format!(
                    "sslmode={mode} can fall back to a connection without TLS after any \
                     TLS error. Use disable or verify-full, or omit sslmode."
                ));
            }
        };
        if wanted {
            return Ok(Tls::Verify(TlsFiles {
                ca: self.ca,
                client,
            }));
        }
        if self.ca.is_some() || client.is_some() {
            return Err("TLS files need a connection with TLS.".to_owned());
        }
        Ok(Tls::Disabled)
    }
}

fn split_port(place: &str) -> Result<(&str, Option<u16>), String> {
    let (host, port) = match place.strip_prefix('[') {
        Some(rest) => {
            let (host, after) = rest.split_once(']').ok_or("The IPv6 address has no end.")?;
            (host, after.strip_prefix(':'))
        }
        None => match place.split_once(':') {
            Some((host, port)) => (host, Some(port)),
            None => (place, None),
        },
    };
    let port = port
        .filter(|port| !port.is_empty())
        .map(|port| {
            port.parse()
                .map_err(|_| "The port is not valid.".to_owned())
        })
        .transpose()?;
    Ok((host, port))
}

/// Replaces each character of the password of a connection text, so that a screen can
/// show the text. The cursor of a field stays valid, because the length does not change.
pub fn hide_uri_password(uri: &str, mask: char) -> String {
    let Some((scheme, rest)) = uri.split_once("://") else {
        return uri.to_owned();
    };
    let authority_end = rest.find(['/', '?']).unwrap_or(rest.len());
    let (authority, tail) = rest.split_at(authority_end);
    let Some((credentials, place)) = authority.rsplit_once('@') else {
        return match authority.split_once(':') {
            // The user can be in the middle of the password, before the `@`.
            Some((user, typed)) if !typed.is_empty() && !tail.starts_with('/') => {
                let hidden: String = typed.chars().map(|_| mask).collect();
                format!("{scheme}://{user}:{hidden}{tail}")
            }
            _ => uri.to_owned(),
        };
    };
    let Some((user, password)) = credentials.split_once(':') else {
        return uri.to_owned();
    };
    let hidden: String = password.chars().map(|_| mask).collect();
    format!("{scheme}://{user}:{hidden}@{place}{tail}")
}

/// Reads `postgres://user:password@host:port/database?sslmode=verify-full`. The
/// connection form uses it, so the options of the command line are refused.
/// The error text never holds the text of the input, because it can hold a password.
pub fn parse_uri(uri: &str) -> Result<NetworkTarget, String> {
    let (target, options) = parse_uri_options(uri)?;
    match OptionName::ALL.into_iter().find(|name| options.has(*name)) {
        Some(name) => Err(format!(
            "{} is valid only on the command line. Use the form fields.",
            name.param().unwrap_or(name.flag())
        )),
        None => Ok(target),
    }
}

/// Reads a connection text of the command line, with its connection options.
pub fn parse_uri_options(uri: &str) -> Result<(NetworkTarget, ConnectionOptions), String> {
    let (scheme, rest) = uri
        .split_once("://")
        .ok_or("The connection text needs a scheme.")?;
    let scheme = scheme.to_ascii_lowercase();
    let engine = match scheme.as_str() {
        "postgres" | "postgresql" => Engine::Postgres,
        "mysql" | "mariadb" => Engine::MySql,
        "redis" | "rediss" | "valkey" | "valkeys" => Engine::Redis,
        "kafka" | "kafkas" => Engine::Kafka,
        "databricks" => Engine::Databricks,
        "clickhouse" => Engine::ClickHouse,
        "trino" => Engine::Trino,
        "libsql" => Engine::Libsql,
        "mongodb" | "mongodb+srv" => Engine::Mongodb,
        "elasticsearch" | "opensearch" => Engine::Elasticsearch,
        "cassandra" | "scylladb" => Engine::Cassandra,
        "prometheus" => Engine::Prometheus,
        "loki" => Engine::Loki,
        _ => {
            return Err(
                "The scheme must be postgres, mysql, redis, kafka, databricks, \
                 clickhouse, trino, libsql, mongodb, mongodb+srv, elasticsearch, opensearch, \
                 cassandra, scylladb, prometheus, or loki. Prefix a data file address with duckdb:."
                    .to_owned(),
            );
        }
    };
    let srv = scheme == "mongodb+srv";
    let (location, query) = rest.split_once('?').unwrap_or((rest, ""));
    let (authority, path) = location.split_once('/').unwrap_or((location, ""));
    // A password can hold `@` only in percent form, so the last one ends the user part.
    let (credentials, place) = authority.rsplit_once('@').unwrap_or(("", authority));
    let (user, password) = match credentials.split_once(':') {
        Some((user, password)) => (user, Some(password)),
        None => (credentials, None),
    };
    let user = percent_decode(user, "user")?;
    if user.is_empty() && engine.needs_user() {
        return Err("The connection text needs a user.".to_owned());
    }
    let password = password
        .map(|password| percent_decode(password, "password"))
        .transpose()?
        .map(Secret::new);
    let database = (!path.is_empty())
        .then(|| percent_decode(path, "database"))
        .transpose()?;
    if database
        .as_deref()
        .is_some_and(|name| !engine.accepts_database(name))
    {
        return Err(engine.database_error().to_owned());
    }

    let mut parameters = Parameters::parse(query)?;
    if engine != Engine::Kafka
        && (parameters.sasl.is_some()
            || parameters.registry.is_some()
            || parameters.group.is_some()
            || !parameters.topics.is_empty())
    {
        return Err("sasl, registry, group, and topics are valid only for kafka.".to_owned());
    }
    if parameters.socket.is_some() && !engine.accepts_socket() {
        return Err(text::socket_refused(engine.label()));
    }
    let databricks = match (engine, parameters.warehouse.take()) {
        (Engine::Databricks, Some(warehouse)) => DatabricksOptions { warehouse },
        (Engine::Databricks, None) => return Err(text::DATABRICKS_NO_WAREHOUSE.to_owned()),
        (_, Some(_)) => return Err("warehouse is valid only for databricks.".to_owned()),
        (_, None) => DatabricksOptions::default(),
    };
    let mongodb = mongodb_options(engine, srv, place, &mut parameters)?;
    let (elastic, place) = elastic_options(engine, place, &mut parameters)?;
    let http = http_options(engine, &mut parameters)?;
    let place = place.as_str();
    let kafka = KafkaOptions {
        sasl: parameters.sasl.take().unwrap_or_default(),
        registry: parameters.registry.take().map(|url| {
            Box::new(Registry {
                url,
                user: String::new(),
                password: None,
            })
        }),
        group: parameters.group.take(),
        topics: std::mem::take(&mut parameters.topics),
        max_scan: None,
        batch_messages: None,
        batch_bytes: None,
    };
    if matches!(scheme.as_str(), "rediss" | "valkeys" | "kafkas") {
        if parameters.tls_mode.as_deref() == Some("disable") {
            return Err("This scheme always uses TLS, so sslmode=disable is not valid.".to_owned());
        }
        parameters.tls_mode = Some("verify-full".to_owned());
    }
    let (host, port) = split_port(place)?;
    let host = percent_decode(host, "host")?;
    let address = match parameters.socket.take() {
        Some(path) if host.is_empty() => Address::Socket(path),
        Some(_) => return Err("Use a host or a socket, not both.".to_owned()),
        None if host.is_empty() => return Err("The connection text needs a host.".to_owned()),
        None => Address::Tcp {
            host,
            port: port.unwrap_or(engine.default_port()),
        },
    };
    let options = std::mem::take(&mut parameters.options);
    let tls = parameters.tls()?;
    let target = NetworkTarget {
        engine,
        address,
        user,
        password,
        database,
        tls,
        kafka,
        databricks,
        mongodb,
        elastic,
        http,
        local_port: None,
    };
    Ok((target, options))
}

/// Reads the part of the text of a Prometheus or a Loki connection: `auth=basic|bearer|header`
/// and `header=<Name>: <value>`.
fn http_options(engine: Engine, parameters: &mut Parameters) -> Result<HttpOptions, String> {
    let header = parameters.http_header.take();
    let auth = parameters.http_auth.take();
    if !matches!(engine, Engine::Prometheus | Engine::Loki) {
        if auth.is_some_and(|auth| auth != HttpAuth::Basic) || header.is_some() {
            return Err("bearer and header are valid only for prometheus and loki.".to_owned());
        }
        if auth.is_some() && engine != Engine::Elasticsearch {
            return Err(
                "auth=basic is valid only for elasticsearch, prometheus, and loki.".to_owned(),
            );
        }
        return Ok(HttpOptions::default());
    }
    if let Some(header) = &header {
        http_header(header)?;
    }
    Ok(HttpOptions {
        auth: auth.unwrap_or_default(),
        header: header.map(String::into_boxed_str),
    })
}

/// Checks the text of a free header: `Name: value`, where the name is an HTTP token.
pub fn http_header(header: &str) -> Result<(String, String), String> {
    let (name, value) = header
        .split_once(':')
        .ok_or_else(|| text::HTTP_BAD_HEADER.to_owned())?;
    let name = name.trim();
    let value = value.trim();
    if name.eq_ignore_ascii_case("Authorization") {
        return Err(
            "Set auth=header and supply the Authorization value as the password.".to_owned(),
        );
    }
    if name.is_empty()
        || !name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
        || value.is_empty()
    {
        return Err(text::HTTP_BAD_HEADER.to_owned());
    }
    Ok((name.to_owned(), value.to_owned()))
}

/// Reads the Elasticsearch part of a connection text. A Cloud ID gives the host, so the
/// text has no host, and the connection always uses TLS. It returns the place of the
/// host.
fn elastic_options(
    engine: Engine,
    place: &str,
    parameters: &mut Parameters,
) -> Result<(ElasticOptions, String), String> {
    if engine != Engine::Elasticsearch {
        if parameters.api_key || parameters.cloud_id.is_some() {
            return Err("auth and cloud_id are valid only for elasticsearch.".to_owned());
        }
        return Ok((ElasticOptions::default(), place.to_owned()));
    }
    let Some(cloud_id) = parameters.cloud_id.take() else {
        return Ok((
            ElasticOptions {
                api_key: parameters.api_key,
                cloud_id: None,
            },
            place.to_owned(),
        ));
    };
    if !place.is_empty() {
        return Err(text::ELASTIC_CLOUD_ID_AND_HOST.to_owned());
    }
    if parameters.tls_mode.as_deref() == Some("disable") {
        return Err("A Cloud ID always uses TLS, so sslmode=disable is not valid.".to_owned());
    }
    let (host, port) = cloud_id_address(&cloud_id)?;
    parameters.tls_mode = Some("verify-full".to_owned());
    let place = if host.contains(':') {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    };
    Ok((
        ElasticOptions {
            api_key: parameters.api_key,
            cloud_id: Some(cloud_id),
        },
        place,
    ))
}

/// Reads the MongoDB part of a connection text. A text of another engine with MongoDB
/// parameters is refused.
fn mongodb_options(
    engine: Engine,
    srv: bool,
    place: &str,
    parameters: &mut Parameters,
) -> Result<MongoOptions, String> {
    if engine != Engine::Mongodb {
        if parameters.mongodb_tls.is_some() || !parameters.mongodb.is_empty() {
            return Err(format!(
                "tls and {} are valid only for mongodb.",
                MONGODB_PARAMS.join(", ")
            ));
        }
        return Ok(MongoOptions::default());
    }
    if place.contains(',') {
        return Err(text::MONGODB_ONE_HOST.to_owned());
    }
    if srv && split_port(place)?.1.is_some() {
        return Err("A mongodb+srv text has no port.".to_owned());
    }
    match parameters.mongodb_tls {
        Some(_) if parameters.tls_mode.is_some() => {
            return Err("Use tls or sslmode, not both.".to_owned());
        }
        Some(true) => parameters.tls_mode = Some("verify-full".to_owned()),
        Some(false) => parameters.tls_mode = Some("disable".to_owned()),
        // The SRV form uses TLS without a choice, as in the MongoDB drivers.
        None if srv && parameters.tls_mode.is_none() => {
            parameters.tls_mode = Some("verify-full".to_owned());
        }
        None => {}
    }
    let params = std::mem::take(&mut parameters.mongodb);
    mongodb_params(&params)?;
    Ok(MongoOptions { srv, params })
}
