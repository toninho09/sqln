//! Builds the client of the MongoDB driver from a connection target.

use std::fs;
use std::io::Write as _;
use std::path::PathBuf;
use std::time::Duration;

use mongodb::Client;
use mongodb::options::{ClientOptions, Tls as DriverTls, TlsOptions};

use crate::connector::target::{Address, NetworkTarget, Tls};
use crate::connector::{ConnectError, ErrorKind, describe, tls};
use crate::text;

/// The time that the driver waits for a server before a command fails.
const SERVER_WAIT: Duration = Duration::from_secs(15);

/// Writes a part of the connection text in percent form.
fn percent(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// Builds the connection text of the driver. The database goes in the path, so it is
/// also the authentication database without `authSource`, as in `mongosh`.
fn connection_text(target: &NetworkTarget) -> Result<String, ConnectError> {
    let Address::Tcp { host, port } = &target.address else {
        return Err(ConnectError::new(
            "A MongoDB connection needs a host, not a socket.",
        ));
    };
    let options = &target.mongodb;
    let mut text = if options.srv {
        "mongodb+srv://".to_owned()
    } else {
        "mongodb://".to_owned()
    };
    if !target.user.is_empty() {
        text.push_str(&percent(&target.user));
        if let Some(password) = &target.password {
            text.push(':');
            text.push_str(&percent(password.expose()));
        }
        text.push('@');
    }
    let host = if host.contains(':') {
        format!("[{host}]")
    } else {
        percent(host)
    };
    text.push_str(&host);
    if !options.srv {
        text.push_str(&format!(":{port}"));
    }
    text.push('/');
    if let Some(database) = &target.database {
        text.push_str(&percent(database));
    }
    let params: Vec<String> = options
        .params
        .iter()
        .map(|(name, value)| format!("{name}={}", percent(value)))
        .collect();
    if !params.is_empty() {
        text.push('?');
        text.push_str(&params.join("&"));
    }
    Ok(text)
}

/// A file with the system roots that exists while the driver reads it. The driver reads
/// the roots only from a file, and it reads the file when the client starts.
struct RootsFile {
    folder: PathBuf,
    path: PathBuf,
}

impl RootsFile {
    fn write() -> Result<Self, ConnectError> {
        let pem = tls::roots_pem();
        if pem.is_empty() {
            return Err(ConnectError::new(text::MONGODB_NO_ROOTS));
        }
        let folder = std::env::temp_dir().join(format!("sqln-{}", uuid::Uuid::new_v4()));
        let fail = |error: std::io::Error| {
            ConnectError::new(format!("Cannot write the root certificates: {error}"))
        };
        fs::create_dir(&folder).map_err(fail)?;
        let file = Self {
            path: folder.join("roots.pem"),
            folder,
        };
        let mut handle = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&file.path)
            .map_err(fail)?;
        handle.write_all(pem.as_bytes()).map_err(fail)?;
        Ok(file)
    }
}

impl Drop for RootsFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
        let _ = fs::remove_dir(&self.folder);
    }
}

/// Returns the TLS options of the first attempt. Without a CA file, the system roots
/// verify the server, as in the Kafka connector.
fn tls_options(target: &NetworkTarget) -> Result<(DriverTls, Option<RootsFile>), ConnectError> {
    let files = match target.tls.first_try(&target.address) {
        Tls::Disabled | Tls::Auto => return Ok((DriverTls::Disabled, None)),
        Tls::Verify(files) => files,
    };
    let cert_key = match &files.client {
        None => None,
        Some(client) if client.certificate == client.key => Some(client.certificate.clone()),
        Some(_) => return Err(ConnectError::new(text::MONGODB_CLIENT_FILE)),
    };
    let (ca, roots) = match &files.ca {
        Some(ca) => (ca.clone(), None),
        None => {
            let roots = RootsFile::write()?;
            (roots.path.clone(), Some(roots))
        }
    };
    let options = TlsOptions::builder()
        .ca_file_path(ca)
        .cert_key_file_path(cert_key)
        .build();
    Ok((DriverTls::Enabled(options), roots))
}

/// Builds the client. The driver starts its connections later, at the first command.
pub async fn client(target: &NetworkTarget) -> Result<Client, ConnectError> {
    let text = connection_text(target)?;
    // The error text of the parser can hold the connection text, so it stays out.
    let mut options = ClientOptions::parse(&text).await.map_err(|error| {
        let kind = match *error.kind {
            mongodb::error::ErrorKind::DnsResolve { .. } => ErrorKind::Connection,
            _ => ErrorKind::Other,
        };
        let detail = match *error.kind {
            mongodb::error::ErrorKind::DnsResolve { ref message, .. } => message.clone(),
            _ => "SQLN could not read the MongoDB connection settings.".to_owned(),
        };
        ConnectError::new(detail).kind(kind)
    })?;
    let mongodb = &target.mongodb;
    if options.app_name.is_none() {
        options.app_name = Some("sqln".to_owned());
    }
    // `mongosh` talks to one server directly, unless the text names a replica set.
    if !mongodb.srv
        && mongodb.param("replicaSet").is_none()
        && mongodb.param("directConnection").is_none()
    {
        options.direct_connection = Some(true);
    }
    options.server_selection_timeout = Some(SERVER_WAIT);
    let (tls, roots) = tls_options(target)?;
    options.tls = Some(tls);
    let client = Client::with_options(options)
        .map_err(|error| ConnectError::new(describe(&error)).kind(ErrorKind::Connection));
    drop(roots);
    client
}
