//! TLS of the network connectors. A server without a valid certificate fails.
//! This module has no path that skips the verification.

use std::fs;
use std::path::Path;
use std::sync::{Arc, OnceLock};

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::client::{WantsClientCert, WebPkiServerVerifier};
use rustls::crypto::CryptoProvider;
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, ServerName, UnixTime};
use rustls::{
    CertificateError, ClientConfig, ConfigBuilder as RustlsBuilder, DigitallySignedStruct,
    RootCertStore, SignatureScheme,
};

use super::ConnectError;
use super::target::TlsFiles;

type ConfigBuilder = RustlsBuilder<ClientConfig, WantsClientCert>;

/// Reads the roots of the system once, because the read can take 100 ms.
/// The MySQL driver stops at a root that it cannot read, so this list keeps valid roots.
pub fn system_roots() -> &'static [CertificateDer<'static>] {
    static ROOTS: OnceLock<Vec<CertificateDer<'static>>> = OnceLock::new();
    ROOTS.get_or_init(|| {
        let mut store = RootCertStore::empty();
        rustls_native_certs::load_native_certs()
            .certs
            .into_iter()
            .filter(|root| store.add(root.clone()).is_ok())
            .collect()
    })
}

/// Returns the roots of the system in PEM form, for drivers that read roots only from
/// PEM text or files, such as librdkafka and the MongoDB driver. The bundled roots of
/// the other connectors have no certificate form, so only the system roots go here.
pub fn roots_pem() -> &'static str {
    use base64::Engine as _;
    static PEM: OnceLock<String> = OnceLock::new();
    PEM.get_or_init(|| {
        let engine = base64::engine::general_purpose::STANDARD;
        let mut pem = String::new();
        for root in system_roots() {
            pem.push_str("-----BEGIN CERTIFICATE-----\n");
            let encoded = engine.encode(root.as_ref());
            for line in encoded.as_bytes().chunks(64) {
                pem.push_str(std::str::from_utf8(line).unwrap_or_default());
                pem.push('\n');
            }
            pem.push_str("-----END CERTIFICATE-----\n");
        }
        pem
    })
}

fn file_error(path: &Path, error: impl std::fmt::Display) -> ConnectError {
    ConnectError::new(format!("Cannot read {}: {error}", path.display()))
}

/// Reads all certificates of a PEM file.
pub fn read_certificates(path: &Path) -> Result<Vec<CertificateDer<'static>>, ConnectError> {
    let data = fs::read(path).map_err(|error| file_error(path, error))?;
    let certificates = CertificateDer::pem_slice_iter(&data)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| file_error(path, error))?;
    if certificates.is_empty() {
        return Err(file_error(path, "the file has no certificate"));
    }
    Ok(certificates)
}

fn roots(files: &TlsFiles) -> Result<RootCertStore, ConnectError> {
    let mut store = RootCertStore::empty();
    if let Some(ca) = &files.ca {
        for certificate in read_certificates(ca)? {
            store
                .add(certificate)
                .map_err(|error| file_error(ca, error))?;
        }
        return Ok(store);
    }
    store.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    store.add_parsable_certificates(system_roots().iter().cloned());
    Ok(store)
}

/// The TLS provider of SQLN.
#[expect(
    deprecated,
    reason = "ring has no post-quantum key exchange, and it stays the approved provider"
)]
pub fn ring_provider() -> CryptoProvider {
    rustls::crypto::ring::default_provider()
}

fn builder(store: RootCertStore) -> Result<ConfigBuilder, ConnectError> {
    let provider = Arc::new(ring_provider());
    Ok(ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|error| ConnectError::new(error.to_string()))?
        .with_root_certificates(store))
}

/// Makes `ring` the provider of the process. A driver that makes its own TLS
/// configuration, such as `mysql_async`, takes the provider of the process. The build
/// also has `aws-lc-rs`, so `rustls` cannot choose one without this call. A second call
/// changes nothing.
pub fn install_ring() {
    // An error tells that the process already has a provider.
    let _ = ring_provider().install_default();
}

/// Returns a configuration without roots. It accepts no server.
/// The driver needs one value even when it does not use TLS.
pub fn unused_client_config() -> Result<ClientConfig, ConnectError> {
    Ok(builder(RootCertStore::empty())?.with_no_client_auth())
}

/// Returns the client configuration of the PostgreSQL connector.
pub fn client_config(files: &TlsFiles) -> Result<ClientConfig, ConnectError> {
    with_client_auth(builder(roots(files)?)?, files)
}

/// Returns a client configuration for a driver that checks the certificate of each node
/// against the address of the node, as the ScyllaDB driver does. The certificate is valid
/// for the address of the node or for `host`, the host of the connection. The chain and
/// the dates always get a full check.
pub fn node_client_config(files: &TlsFiles, host: &str) -> Result<ClientConfig, ConnectError> {
    let provider = Arc::new(ring_provider());
    let inner =
        WebPkiServerVerifier::builder_with_provider(Arc::new(roots(files)?), provider.clone())
            .build()
            .map_err(|error| ConnectError::new(error.to_string()))?;
    let host = ServerName::try_from(host.to_owned()).ok();
    let builder = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|error| ConnectError::new(error.to_string()))?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(NodeVerifier { inner, host }));
    with_client_auth(builder, files)
}

/// Accepts the name of the node or the host of the connection. Each other check is the
/// check of `WebPkiServerVerifier`.
#[derive(Debug)]
struct NodeVerifier {
    inner: Arc<WebPkiServerVerifier>,
    host: Option<ServerName<'static>>,
}

impl ServerCertVerifier for NodeVerifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        server_name: &ServerName<'_>,
        ocsp_response: &[u8],
        now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        let verify = |name: &ServerName<'_>| {
            self.inner
                .verify_server_cert(end_entity, intermediates, name, ocsp_response, now)
        };
        match (verify(server_name), &self.host) {
            (
                Err(rustls::Error::InvalidCertificate(
                    CertificateError::NotValidForName
                    | CertificateError::NotValidForNameContext { .. },
                )),
                Some(host),
            ) => verify(host),
            (result, _) => result,
        }
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        self.inner.verify_tls12_signature(message, cert, dss)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        self.inner.verify_tls13_signature(message, cert, dss)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.inner.supported_verify_schemes()
    }
}

fn with_client_auth(
    builder: ConfigBuilder,
    files: &TlsFiles,
) -> Result<ClientConfig, ConnectError> {
    match &files.client {
        None => Ok(builder.with_no_client_auth()),
        Some(client) => {
            let chain = read_certificates(&client.certificate)?;
            let key = PrivateKeyDer::from_pem_file(&client.key)
                .map_err(|error| file_error(&client.key, error))?;
            builder
                .with_client_auth_cert(chain, key)
                .map_err(|error| ConnectError::new(error.to_string()))
        }
    }
}
