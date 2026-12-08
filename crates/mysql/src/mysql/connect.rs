//! The driver options of a connection, and the errors of a connect.

use mysql_async::{ClientIdentity, Opts, OptsBuilder, SslOpts};

use super::*;
use crate::fix::network_fix;
use crate::target::{Address, NetworkTarget, Tls};
use crate::{ConnectError, Fix, TlsRefusal, describe, tls};

fn ssl_options(tls_mode: &Tls) -> Result<Option<SslOpts>, ConnectError> {
    let Tls::Verify(files) = tls_mode else {
        return Ok(None);
    };
    // The driver makes its own TLS configuration with the provider of the process.
    tls::install_ring();
    let mut options = SslOpts::default();
    options = match &files.ca {
        Some(ca) => {
            tls::read_certificates(ca)?;
            options
                .with_root_certs(vec![ca.clone().into()])
                .with_disable_built_in_roots(true)
        }
        None => options.with_root_certs(
            tls::system_roots()
                .iter()
                .map(|root| root.to_vec().into())
                .collect(),
        ),
    };
    if let Some(client) = &files.client {
        let identity =
            ClientIdentity::new(client.certificate.clone().into(), client.key.clone().into());
        options = options.with_client_identity(Some(identity));
    }
    Ok(Some(options))
}

/// `ER_SECURE_TRANSPORT_REQUIRED`: the server refuses a connection without TLS.
const SECURE_TRANSPORT_REQUIRED: u16 = 3159;

/// Do not write this value in a log: its debug text shows the password.
pub(super) fn connect_error(error: &mysql_async::Error, address: &Address) -> ConnectError {
    match error {
        // `1045` is a wrong password, and `1698` is an account that needs another one.
        mysql_async::Error::Server(server) if matches!(server.code, 1045 | 1698) => {
            ConnectError::refused_password(describe(error))
        }
        mysql_async::Error::Server(server) if server.code == SECURE_TRANSPORT_REQUIRED => {
            ConnectError::new(describe(error))
                .kind(error_kind(error))
                .tls_refused(TlsRefusal::ServerNeedsTls)
        }
        // The handshake of the server has no TLS flag.
        mysql_async::Error::Driver(mysql_async::DriverError::NoClientSslFlagFromServer) => {
            ConnectError::new(describe(error))
                .kind(error_kind(error))
                .tls_refused(TlsRefusal::ServerHasNoTls)
        }
        // `1049` is an unknown database. In a statement it is a name of the SQL instead.
        mysql_async::Error::Server(server) if server.code == 1049 => {
            ConnectError::new(describe(error))
                .kind(error_kind(error))
                .fix(Some(Fix::Database))
        }
        mysql_async::Error::Server(server) => ConnectError::new(describe(error))
            .kind(error_kind(error))
            .fix(code_fix(server.code)),
        _ => ConnectError::new(describe(error))
            .kind(error_kind(error))
            .fix(network_fix(error, address)),
    }
}

/// The configuration that can correct a server error code. See "Server Error Message
/// Reference" of MySQL. `1130` is a host that the server does not accept, and `1290`
/// is a server with `read_only`.
pub(super) fn code_fix(code: u16) -> Option<Fix> {
    match code {
        1130 => Some(Fix::ServerRule),
        1040 | 1203 => Some(Fix::PoolLimit),
        1044 | 1142 | 1143 | 1227 => Some(Fix::Privilege),
        1792 => Some(Fix::ReadOnly),
        1290 => Some(Fix::ServerReadOnly),
        _ => None,
    }
}

pub(super) fn driver_options(target: &NetworkTarget) -> Result<Opts, ConnectError> {
    let mut builder = OptsBuilder::default()
        .user(Some(target.user.clone()))
        .pass(
            target
                .password
                .as_ref()
                .map(|password| password.expose().to_owned()),
        )
        .db_name(target.database.clone())
        .tcp_keepalive(Some(TCP_KEEPALIVE))
        // The driver can move to a local socket that the user did not ask for.
        .prefer_socket(false);
    let mut ssl = ssl_options(&target.tls)?;
    builder = match &target.address {
        Address::Tcp { host, port } => {
            let (dial, dial_port) = target.dial(host, *port);
            if target.local_port.is_some() {
                // The certificate must still name the host of the connection.
                ssl = ssl.map(|ssl| ssl.with_danger_tls_hostname_override(Some(host.clone())));
            }
            builder.ip_or_hostname(dial.to_owned()).tcp_port(dial_port)
        }
        Address::Socket(path) => builder.socket(Some(path.display().to_string())),
    };
    builder = builder.ssl_opts(ssl);
    Ok(builder.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::target::{Tls, TlsFiles};
    use std::path::PathBuf;

    #[test]
    fn tls_off_gives_no_ssl_options() {
        assert!(ssl_options(&Tls::Disabled).unwrap().is_none());
    }

    #[test]
    fn without_a_ca_file_the_system_roots_verify_the_server() {
        let files = TlsFiles {
            ca: None,
            client: None,
        };
        let options = ssl_options(&Tls::Verify(files)).unwrap().unwrap();
        assert!(!options.disable_built_in_roots());
        assert!(!options.root_certs().is_empty());
    }

    #[test]
    fn a_missing_ca_file_fails_with_its_path() {
        let files = TlsFiles {
            ca: Some(PathBuf::from("/no/such/sqln-ca.pem")),
            client: None,
        };
        let error = ssl_options(&Tls::Verify(files)).unwrap_err();
        assert!(
            error.message.contains("/no/such/sqln-ca.pem"),
            "{}",
            error.message
        );
    }

    /// A certificate of a test CA. It signs nothing and holds no secret.
    const CA_CERTIFICATE: &str = "-----BEGIN CERTIFICATE-----\n\
        MIIBbjCCARSgAwIBAgIUb8NlWpCwO1tWQ2B5KyumFzpXWp8wCgYIKoZIzj0EAwIw\n\
        HDEaMBgGA1UEAwwRc3FsbiB1bml0IHRlc3QgQ0EwIBcNMjYxMTIwMDMyMDUxWhgP\n\
        MjEyNjEwMjcwMzIwNTFaMBwxGjAYBgNVBAMMEXNxbG4gdW5pdCB0ZXN0IENBMFkw\n\
        EwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAEo3CNXM2EKLkCgHXBjT7xNYfE6UVnu62L\n\
        zlKpKr2x4PkYIkz+DiSX1KUOkkRy9I0ekfCKzJ57hjdY34iLQh12DqMyMDAwHQYD\n\
        VR0OBBYEFLrXFwhSEAa62s5GtGg2OayfhNXRMA8GA1UdEwEB/wQFMAMBAf8wCgYI\n\
        KoZIzj0EAwIDSAAwRQIgNMwTUbzR/U1koSrjzlQmBKh+ch6n7uxW9oe1x3KRTm8C\n\
        IQCTEA2r9zd+lhetaFrcG08XzsWSAyjHV78aNAUAugov7g==\n\
        -----END CERTIFICATE-----";

    #[test]
    fn a_ca_file_replaces_the_roots_of_the_system() {
        let path = std::env::temp_dir().join(format!("sqln-mysql-ca-{}.pem", std::process::id()));
        std::fs::write(&path, CA_CERTIFICATE).unwrap();
        let files = TlsFiles {
            ca: Some(path.clone()),
            client: None,
        };
        let options = ssl_options(&Tls::Verify(files)).unwrap().unwrap();
        assert!(options.disable_built_in_roots());
        assert_eq!(options.root_certs().len(), 1);
        let _ = std::fs::remove_file(&path);
    }
}
