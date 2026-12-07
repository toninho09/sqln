//! Data files on the network for the commands without the interface: the keys of a
//! bucket, the download of the DuckDB extension that reads the file in place, and the
//! copy of the file when the download fails.

use std::fs::OpenOptions;
use std::path::PathBuf;

use tokio_util::sync::CancellationToken;
use zeroize::Zeroizing;

use super::{Access, Error, auth};
use crate::connection::{ConnectionKey, Definition, Source};
use crate::connector::duckdb::{DuckdbSource, Extension, Storage};
use crate::connector::target::Secret;
use crate::connector::{ConnectError, http};
use crate::creds::{Credentials, Identity, Lookup, PlainFile, SystemVault};
use crate::store::config;
use crate::ui::text;

/// A copy of a data file in a temporary folder. The copy leaves when the run ends.
pub(super) struct Copy {
    pub path: PathBuf,
    folder: PathBuf,
}

impl Drop for Copy {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

/// The data file on the network of a definition.
struct NetworkFile {
    extension: Extension,
    http: bool,
    url: String,
    name: String,
}

/// Gives a bucket its keys, then downloads the DuckDB extension that reads its file.
/// `--yes` authorizes each question. When the download fails and the file comes from a
/// server, it copies the file to a temporary folder.
pub(super) fn prepare(
    definition: &mut Definition,
    stored: Option<&config::Stored>,
    access: &Access,
    yes: bool,
) -> Result<Option<Copy>, Error> {
    let Some(file) = storage(definition, stored, access)? else {
        return Ok(None);
    };
    let installed = crate::connector::duckdb::extension_installed(file.extension);
    if installed.map_err(failure)? {
        return Ok(None);
    }
    if !yes {
        auth::confirm(
            &text::extension_download_question(file.extension.name()),
            "Use --yes to authorize the download.",
        )?;
    }
    let failed = match crate::connector::duckdb::install_extension(file.extension) {
        Ok(()) => false,
        Err(error) => {
            // The copy is the alternative of a server. A bucket reports the failure.
            if !file.http {
                return Err(Error::failed(text::extension_download_failed(
                    &error.message,
                )));
            }
            eprintln!("sqln: {}", text::extension_download_reason(&error.message));
            true
        }
    };
    if !failed {
        return Ok(None);
    }
    let size = head_size(&file.url)?;
    if !yes {
        auth::confirm(
            &text::network_file_copy(size),
            "Use --yes to authorize the copy.",
        )?;
    }
    let copy = copy(file, text::url_copy_limit(size))?;
    if let Source::Duckdb(target) = &mut definition.source
        && let Some(copy) = &copy
    {
        target.source = DuckdbSource::Data(copy.path.clone());
    }
    Ok(copy)
}

/// Applies the storage flags, then gives the bucket its secret key: `--storage-key-file`,
/// then `SQLN_PASSWORD`, then the vault, then a question on the terminal. It returns
/// the file of a URL that needs a DuckDB extension, or `None` for the other sources.
fn storage(
    definition: &mut Definition,
    stored: Option<&config::Stored>,
    access: &Access,
) -> Result<Option<NetworkFile>, Error> {
    let bucket = matches!(
        &definition.source,
        Source::Duckdb(target) if matches!(&target.source, DuckdbSource::DataUrl(url) if url.scheme.is_bucket())
    );
    let secret = if bucket {
        match secret_file(access)? {
            Some(secret) => Some(secret),
            None if access.storage_key.is_none() && access.storage_endpoint.is_none() => {
                match definition.password() {
                    Some(secret) => Some(secret),
                    None => saved_secret(definition, stored, access)?,
                }
            }
            None => None,
        }
    } else {
        None
    };
    let Source::Duckdb(target) = &mut definition.source else {
        return Ok(None);
    };
    let DuckdbSource::DataUrl(url) = &target.source else {
        return Ok(None);
    };
    let file = NetworkFile {
        extension: url.extension(),
        http: url.scheme.is_http(),
        url: url.text(),
        name: url.file_name().to_owned(),
    };
    if !url.scheme.is_bucket() {
        return Ok(Some(file));
    }
    let key = access
        .storage_key
        .as_deref()
        .or_else(|| target.storage_access_key())
        .unwrap_or_default()
        .to_owned();
    let storage = target.storage.get_or_insert_with(|| Storage {
        access_key: key.clone(),
        secret: None,
        region: None,
        endpoint: None,
    });
    storage.access_key = key.clone();
    if storage.region.is_none() || access.storage_region.is_some() {
        storage.region = access.storage_region.clone();
    }
    if storage.endpoint.is_none() || access.storage_endpoint.is_some() {
        storage.endpoint = access.storage_endpoint.clone();
    }
    storage.secret = None;
    let Some(secret) = secret else {
        let reference =
            stored.is_some_and(|stored| stored.credential != config::CredentialName::None);
        if let Some(mut terminal) = controlling_terminal() {
            let prompt = text::storage_secret_prompt(&key, &url.host, storage.endpoint.as_deref());
            storage.secret = crate::terminal::read_password_to(&prompt, &mut terminal)?;
        } else if reference {
            return Err(Error::failed(
                "The saved credential is not available. Set --storage-key-file or SQLN_PASSWORD.",
            ));
        }
        return Ok(Some(file));
    };
    storage.secret = Some(secret);
    Ok(Some(file))
}

/// The secret key of the vault or of the plain file of a saved connection.
fn saved_secret(
    definition: &Definition,
    stored: Option<&config::Stored>,
    access: &Access,
) -> Result<Option<Secret>, Error> {
    let reference = stored.is_some_and(|stored| stored.credential != config::CredentialName::None);
    let Some(identity) = stored.filter(|_| reference).and_then(|stored| {
        Identity::of(
            &ConnectionKey {
                scope: stored.scope,
                id: stored.id.clone(),
            },
            definition,
        )
    }) else {
        return Ok(None);
    };
    let mut credentials =
        Credentials::new(SystemVault::new()).with_plain(Some(PlainFile::new(&access.store.global)));
    match credentials.lookup(
        &identity,
        stored.is_some_and(|stored| stored.credential == config::CredentialName::Vault),
    ) {
        Ok(Lookup::Found(secret) | Lookup::Migrate(secret)) => Ok(Some(secret)),
        Ok(Lookup::Missing | Lookup::NoVault) => Ok(None),
        Err(error) => Err(Error::failed(format!(
            "{error} Use --storage-key-file or SQLN_PASSWORD."
        ))),
    }
}

/// The secret key of the flags or of the environment.
fn secret_file(access: &Access) -> Result<Option<Secret>, Error> {
    if let Some(path) = access
        .storage_key_file
        .as_ref()
        .or(access.password_file.as_ref())
    {
        let mut text = Zeroizing::new(std::fs::read_to_string(path).map_err(|_| {
            Error::failed(
                "SQLN cannot read the storage key file. Check its path, permissions, and UTF-8 encoding.",
            )
        })?);
        if text.ends_with('\n') {
            text.pop();
            if text.ends_with('\r') {
                text.pop();
            }
        }
        return Ok(Some(Secret::new(text.as_str())));
    }
    match std::env::var("SQLN_PASSWORD") {
        Ok(text) => {
            let text = Zeroizing::new(text);
            Ok(Some(Secret::new(text.as_str())))
        }
        Err(std::env::VarError::NotPresent) => Ok(None),
        Err(_) => Err(Error::failed("SQLN_PASSWORD must contain valid UTF-8.")),
    }
}

/// Opens the controlling terminal for a password question. `None` when there is none.
fn controlling_terminal() -> Option<std::fs::File> {
    #[cfg(unix)]
    {
        OpenOptions::new()
            .read(true)
            .write(true)
            .open("/dev/tty")
            .ok()
    }
    #[cfg(not(unix))]
    {
        None
    }
}

/// The size that the server informs, for the question of the copy.
fn head_size(url: &str) -> Result<Option<u64>, Error> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| Error::failed(error.to_string()))?;
    Ok(runtime.block_on(http::size(url)))
}

/// Copies the file to a temporary folder. The question of the copy informed the size.
fn copy(file: NetworkFile, limit: u64) -> Result<Option<Copy>, Error> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| Error::failed(error.to_string()))?;
    // The prefix of the copies of the interface: a run that a signal ends leaves its
    // folder, and the next start of the interface removes it.
    let folder = std::env::temp_dir().join(format!(
        "sqln-copy-{}-{}",
        std::process::id(),
        uuid::Uuid::new_v4()
    ));
    let path = folder.join(&file.name);
    let mut builder = std::fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder
        .create(&folder)
        .map_err(|_| Error::failed("SQLN cannot create the temporary folder of the copy."))?;
    let copy = Copy {
        path: path.clone(),
        folder,
    };
    runtime
        .block_on(http::copy_to_file(
            &file.url,
            &path,
            limit,
            CancellationToken::new(),
            |_, _| {},
        ))
        .map_err(|error| Error::failed(error.to_string()))?;
    Ok(Some(copy))
}

fn failure(error: ConnectError) -> Error {
    Error::failed(error.message)
}
