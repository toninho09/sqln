//! The target of a DuckDB connection: where the database lives.

use std::path::{Path, PathBuf};

use super::target::Secret;

/// Where a DuckDB database lives.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DuckdbSource {
    File(PathBuf),
    /// A data file. The connector opens one database in memory with a view of the file.
    Data(PathBuf),
    /// A data file at a URL. The connector opens one database in memory with a view of the
    /// file, and the extension of DuckDB that reads the scheme reads it in place.
    DataUrl(DataUrl),
    /// One database in memory. It lives while the pool holds its only session, and a
    /// disconnect or the end of the application loses it.
    Memory,
}

impl DuckdbSource {
    /// Reads a path: a data file gets a view, and any other path is a database file.
    pub fn of(path: PathBuf) -> Self {
        if DataFormat::of(&path).is_some() {
            Self::Data(path)
        } else {
            Self::File(path)
        }
    }
}

/// The compression of a data file, from the last suffix of its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Compression {
    Gzip,
    Zstd,
}

impl Compression {
    /// Returns the name without its compression suffix, and the compression.
    fn strip(name: &str) -> (&str, Option<Self>) {
        let lower = name.to_ascii_lowercase();
        if let Some(base) = lower.strip_suffix(".gz") {
            return (&name[..base.len()], Some(Self::Gzip));
        }
        if let Some(base) = lower.strip_suffix(".zst") {
            return (&name[..base.len()], Some(Self::Zstd));
        }
        (name, None)
    }
}

/// The format of a data file, from the suffix of its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DataFormat {
    Csv,
    Tsv,
    Json,
    Parquet,
}

impl DataFormat {
    /// Reads the name of a data file: an optional `.gz` or `.zst`, then the suffix of the
    /// format. The case of the suffix does not matter.
    pub fn of(path: &Path) -> Option<Self> {
        Self::of_name(path.file_name()?.to_str()?)
    }

    pub fn of_name(name: &str) -> Option<Self> {
        let (base, _) = Compression::strip(name);
        let suffix = base.rsplit_once('.')?.1.to_ascii_lowercase();
        match suffix.as_str() {
            "csv" => Some(Self::Csv),
            "tsv" => Some(Self::Tsv),
            "json" | "jsonl" | "ndjson" => Some(Self::Json),
            "parquet" => Some(Self::Parquet),
            _ => None,
        }
    }

    /// The compression of a data file, from the last suffix of its name.
    pub fn compression(path: &Path) -> Option<Compression> {
        Compression::strip(path.file_name()?.to_str()?).1
    }

    /// The name of a data file without its compression suffix and its format suffix.
    /// DuckDB reads one compression layer, so a second suffix stays in the name.
    pub fn stem(path: &Path) -> Option<String> {
        let name = path.file_name()?.to_str()?;
        Self::of_name(name)?;
        let (base, _) = Compression::strip(name);
        let (stem, _) = base.rsplit_once('.')?;
        Some(stem.to_owned())
    }
}

/// The scheme of the URL of a data file, and the extension of DuckDB that reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DataScheme {
    Http,
    Https,
    S3,
    Gs,
    Azure,
    Hf,
}

impl DataScheme {
    pub const NAMES: &'static str = "http, https, s3, gs, azure, or hf";

    pub fn of(scheme: &str) -> Option<Self> {
        match scheme.to_ascii_lowercase().as_str() {
            "http" => Some(Self::Http),
            "https" => Some(Self::Https),
            "s3" | "s3a" | "s3n" => Some(Self::S3),
            "gs" => Some(Self::Gs),
            "azure" | "abfs" | "abfss" => Some(Self::Azure),
            "hf" => Some(Self::Hf),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Http => "http",
            Self::Https => "https",
            Self::S3 => "s3",
            Self::Gs => "gs",
            Self::Azure => "azure",
            Self::Hf => "hf",
        }
    }

    /// The extension of DuckDB that reads the scheme.
    pub fn extension(self) -> Extension {
        match self {
            Self::Http | Self::Https | Self::S3 | Self::Gs | Self::Hf => Extension::Httpfs,
            Self::Azure => Extension::Azure,
        }
    }

    /// True when the scheme takes the credentials of a bucket. S3 and GS also read the
    /// access key before `@` in the URL, and never the secret key.
    pub fn is_bucket(self) -> bool {
        matches!(self, Self::S3 | Self::Gs | Self::Azure)
    }

    /// True when SQLN can copy the file with a plain request.
    pub fn is_http(self) -> bool {
        matches!(self, Self::Http | Self::Https)
    }
}

/// An extension of DuckDB that a connection needs, and that the computer installs from
/// extensions.duckdb.org with the consent of the user.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Extension {
    Httpfs,
    Azure,
}

impl Extension {
    pub fn name(self) -> &'static str {
        match self {
            Self::Httpfs => "httpfs",
            Self::Azure => "azure",
        }
    }

    pub fn of(name: &str) -> Option<Self> {
        match name {
            "httpfs" => Some(Self::Httpfs),
            "azure" => Some(Self::Azure),
            _ => None,
        }
    }

    /// The settings that give the extension the credentials of a bucket, in order.
    /// Azure reads the secret key in its connection string, and it has no region.
    /// The reason to refuse the storage keys. The connection string of Azure joins its
    /// parts with `;` and `=`, so an access key with them could add a part, such as
    /// another endpoint that would receive the secret.
    pub fn refusal(self, storage: &Storage) -> Option<&'static str> {
        let joins = |c: char| c == ';' || c == '=' || c.is_whitespace() || c.is_control();
        (self == Self::Azure && storage.access_key.contains(joins)).then_some(
            "The Azure account name cannot hold ;, =, spaces, or control characters. Check the access key.",
        )
    }

    pub fn settings(self, storage: &Storage) -> Vec<(&'static str, String)> {
        let (key, secret, region, endpoint) = match self {
            Self::Httpfs => (
                "s3_access_key_id",
                "s3_secret_access_key",
                "s3_region",
                "s3_endpoint",
            ),
            Self::Azure => (
                "azure_account_name",
                "azure_storage_connection_string",
                "",
                "azure_endpoint",
            ),
        };
        let mut settings = vec![(key, storage.access_key.clone())];
        if let Some(value) = storage.secret.as_ref().map(Secret::expose) {
            let value = match self {
                Self::Httpfs => value.to_owned(),
                Self::Azure => format!("AccountName={};AccountKey={value}", storage.access_key),
            };
            settings.push((secret, value));
        }
        // Azure has no region: the name of its setting stays empty.
        if !region.is_empty()
            && let Some(value) = &storage.region
        {
            settings.push((region, value.clone()));
        }
        if let Some(value) = &storage.endpoint {
            settings.push((endpoint, value.clone()));
        }
        settings
    }
}

/// A data file at a URL. `url` has no user information: `user` holds the one of an
/// `http` or `https` URL, and `access_key` holds the access key of a bucket.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DataUrl {
    pub scheme: DataScheme,
    /// The URL without its user information.
    pub url: String,
    /// The user information of an `http` or `https` URL, such as `user:password`.
    pub user: Option<Secret>,
    /// The access key that came before `@` in the URL of a bucket.
    pub access_key: Option<String>,
    /// The host, with its port when the URL has one.
    pub host: String,
}

impl DataUrl {
    /// Reads the text of a URL. The error is the reason of the refusal.
    pub fn parse(text: &str) -> Result<Self, String> {
        let text = text.trim();
        // The address reaches the screen and the saved file, so it holds no control
        // character.
        if text.contains(char::is_control) {
            return Err("The address has a control character.".to_owned());
        }
        let (scheme, rest) = text
            .split_once("://")
            .filter(|(scheme, _)| !scheme.is_empty())
            .ok_or_else(|| "The address has no scheme.".to_owned())?;
        let kind = DataScheme::of(scheme).ok_or_else(|| {
            format!(
                "The scheme {scheme} does not read a data file. Use {}.",
                DataScheme::NAMES
            )
        })?;
        let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
        let authority = &rest[..authority_end];
        // The `@` of an Azure address joins the container and the account, so it is no
        // user information.
        let information = match kind {
            DataScheme::Azure => None,
            _ => authority.split_once('@'),
        };
        let (user, access_key, after) = match information {
            Some((information, _)) => match kind {
                DataScheme::Http | DataScheme::Https => {
                    super::target::percent_decode(information, "HTTP credentials")?;
                    (
                        Some(Secret::new(information)),
                        None,
                        &rest[information.len() + 1..],
                    )
                }
                DataScheme::Hf => {
                    return Err(
                        "An hf URL takes no user information. The dataset must be public."
                            .to_owned(),
                    );
                }
                _ => {
                    if information.contains(':') {
                        return Err(format!(
                            "The user information of a {} URL holds an access key only. Use the Secret key field or --storage-key-file for the secret.",
                            kind.name()
                        ));
                    }
                    (
                        None,
                        Some(information.to_owned()),
                        &rest[information.len() + 1..],
                    )
                }
            },
            None => (None, None, rest),
        };
        let host = after.split(['/', '?', '#']).next().unwrap_or_default();
        if host.is_empty() {
            return Err("The address has no host.".to_owned());
        }
        // A second `@` would make a client read other user information than DuckDB.
        if host.contains(|c: char| c.is_whitespace() || c == '\\' || c == '*')
            || (kind != DataScheme::Azure && host.contains('@'))
        {
            return Err("The address has an invalid host.".to_owned());
        }
        let path_end = after.find(['?', '#']).unwrap_or(after.len());
        let path = after[..path_end]
            .find('/')
            .map_or("", |start| &after[start..path_end]);
        // A bucket path can hold `*` and `**` as a pattern: the view reads every file that
        // matches. The other characters of a pattern, and a pattern in another scheme,
        // could read a file that the user did not name.
        let glob_allowed = kind.is_bucket();
        if path.contains(['?', '[']) || (path.contains('*') && !glob_allowed) {
            return Err(if glob_allowed {
                "DuckDB reads ? and [ in a path as a pattern. Use * or ** for many files, or an address without them."
            } else {
                "DuckDB reads *, ?, and [ in a path as a pattern. Use an address without them."
            }
            .to_owned());
        }
        let file_name = path
            .rsplit('/')
            .next()
            .filter(|segment| !segment.is_empty())
            .ok_or_else(|| "The address has no file name.".to_owned())?;
        if file_name.contains(['\\', ':', '\0']) {
            return Err("The address has an invalid file name.".to_owned());
        }
        DataFormat::of_name(file_name).ok_or_else(|| {
            "The address has no data suffix (csv, tsv, json, jsonl, ndjson, parquet, each with or without .gz or .zst)."
                .to_owned()
        })?;
        // DuckDB uses the Azure URL scheme to select Blob Storage or Data Lake Storage.
        let scheme = if kind == DataScheme::Azure {
            scheme.to_ascii_lowercase()
        } else {
            kind.name().to_owned()
        };
        Ok(Self {
            scheme: kind,
            url: format!("{scheme}://{after}"),
            user,
            access_key,
            host: host.to_owned(),
        })
    }

    /// The HTTP Basic value for a URL that has user information.
    pub fn basic_auth(&self) -> Option<Secret> {
        use base64::Engine as _;

        let user = self.user.as_ref()?;
        let (name, password) = user.expose().split_once(':').unwrap_or((user.expose(), ""));
        let name = super::target::percent_decode(name, "HTTP user").ok()?;
        let password = super::target::percent_decode(password, "HTTP password").ok()?;
        let value = base64::engine::general_purpose::STANDARD.encode(format!("{name}:{password}"));
        Some(Secret::new(format!("Basic {value}")))
    }

    /// The URL with its user information, for the form and configuration.
    pub fn text(&self) -> String {
        let Some(user) = &self.user else {
            return self.url.clone();
        };
        let (_, rest) = self.url.split_once("://").unwrap_or_default();
        format!("{}://{}@{rest}", self.scheme.name(), user.expose())
    }

    /// True when the path holds `*` or `**`, so the view reads every file that matches.
    pub fn is_glob(&self) -> bool {
        self.path().contains('*')
    }

    /// The path of the URL, from the `/` after the host, without `?` and `#`.
    fn path(&self) -> &str {
        let (_, rest) = self.url.split_once("://").unwrap_or_default();
        let rest = &rest[..rest.find(['?', '#']).unwrap_or(rest.len())];
        rest.find('/').map_or("", |start| &rest[start..])
    }

    /// The name of the file, without `?` and `#`. A pattern gives its last segment.
    pub fn file_name(&self) -> &str {
        let (_, rest) = self.url.split_once("://").unwrap_or_default();
        let path = &rest[..rest.find(['?', '#']).unwrap_or(rest.len())];
        path.rsplit('/').next().unwrap_or_default()
    }

    pub fn format(&self) -> DataFormat {
        DataFormat::of_name(self.file_name()).unwrap_or(DataFormat::Csv)
    }

    /// The extension of DuckDB that reads the URL, when the computer must install it.
    pub fn extension(&self) -> Extension {
        self.scheme.extension()
    }

    /// The name of the file without its suffixes: the base of the name of the view. A
    /// pattern has no file name, so its folder before the first `*` gives the base, and the
    /// host gives it when that folder is the bucket.
    pub fn stem(&self) -> String {
        if !self.is_glob() {
            return DataFormat::stem(Path::new(self.file_name())).unwrap_or_default();
        }
        self.path()
            .split('/')
            .take_while(|segment| !segment.contains('*'))
            .filter(|segment| !segment.is_empty())
            .last()
            .map_or_else(|| self.host.clone(), str::to_owned)
    }

    /// The name that a saved connection takes: the file name, or the base of a pattern.
    pub fn label(&self) -> String {
        if self.is_glob() {
            self.stem()
        } else {
            self.file_name().to_owned()
        }
    }
}

/// The credentials of a bucket. The secret key stays in memory only: a saved connection
/// keeps a reference to the vault.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Storage {
    pub access_key: String,
    pub secret: Option<Secret>,
    pub region: Option<String>,
    pub endpoint: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DuckdbTarget {
    pub source: DuckdbSource,
    pub allow_create: bool,
    /// The only way to make a DuckDB connection read-only. The engine applies it when the
    /// database opens, and a session cannot change it later.
    pub read_only: bool,
    /// The credentials of the bucket of a data file at a URL.
    pub storage: Option<Storage>,
}

impl DuckdbTarget {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            source: DuckdbSource::of(path.into()),
            allow_create: false,
            read_only: false,
            storage: None,
        }
    }

    pub fn in_memory() -> Self {
        Self {
            source: DuckdbSource::Memory,
            allow_create: false,
            read_only: false,
            storage: None,
        }
    }

    /// Returns the storage key in use. The key field takes precedence over the URL.
    pub fn storage_access_key(&self) -> Option<&str> {
        let DuckdbSource::DataUrl(url) = &self.source else {
            return None;
        };
        self.storage
            .as_ref()
            .map(|storage| storage.access_key.as_str())
            .or(url.access_key.as_deref())
    }

    /// True when the database lives in memory: also the view of a data file.
    pub fn is_memory(&self) -> bool {
        !matches!(self.source, DuckdbSource::File(_))
    }

    /// The path of the file of the source. A database in memory has the `:memory:` text,
    /// which never reaches the driver. A URL is a path without its user information.
    pub fn path(&self) -> &Path {
        match &self.source {
            DuckdbSource::File(path) | DuckdbSource::Data(path) => path,
            DuckdbSource::DataUrl(url) => Path::new(&url.url),
            DuckdbSource::Memory => Path::new(":memory:"),
        }
    }

    /// True when the file of the source exists. A database in memory has no file.
    pub fn source_exists(&self) -> bool {
        matches!(&self.source, DuckdbSource::File(path) if path.exists())
    }

    /// The text of the place of the source.
    pub fn file_display(&self) -> String {
        match &self.source {
            DuckdbSource::File(path) | DuckdbSource::Data(path) => path.display().to_string(),
            DuckdbSource::DataUrl(url) => url.text(),
            DuckdbSource::Memory => ":memory:".to_owned(),
        }
    }
}

/// Reads the text of a DuckDB file field. An empty text and `:memory:` open one database
/// in memory, and a text with a scheme is a data file at a URL. The error is the reason
/// of the refusal of the URL.
pub fn file_source(text: &str) -> Result<DuckdbSource, String> {
    let text = text.trim();
    if text.is_empty() || text.eq_ignore_ascii_case(":memory:") {
        return Ok(DuckdbSource::Memory);
    }
    if text.contains("://") {
        return DataUrl::parse(text).map(DuckdbSource::DataUrl);
    }
    Ok(DuckdbSource::of(PathBuf::from(text)))
}
