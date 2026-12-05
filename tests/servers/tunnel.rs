//! A connection through a command before it. A thread of the test listens on the local
//! port of the command in place of `ssh`.

use sqln::connector::target::{Address, Tls};
use sqln_testkit::forwarding_command;

use super::tls::{certs, tls_servers, user_of};
use super::*;

/// Connects through a command that forwards to `server`, runs a statement, and sends a
/// stop request, which opens a new connection.
fn connect_through(uri: &str, server: u16, change: impl FnOnce(&mut Definition)) {
    let mut definition = Definition::new("tunnel", Source::Network(parse_uri(uri).unwrap()));
    definition.pre_connect = Some(forwarding_command(server));
    change(&mut definition);
    let connector = sqln::connector::open(&definition);
    runtime().block_on(async {
        let mut session = connector.connect().await.unwrap();
        one_value(&mut session, "SELECT 1").await.unwrap();
        session.canceller().cancel().await.unwrap();
    });
}

#[test]
fn a_command_before_the_connection_carries_the_session_and_the_stop() {
    for server in servers() {
        let Address::Tcp { port, .. } = parse_uri(&server.uri).unwrap().address else {
            panic!("the test server has a port");
        };
        // Only the command reaches the server, because this host does not exist.
        connect_through(&server.uri, port, |definition| {
            let Source::Network(target) = &mut definition.source else {
                unreachable!()
            };
            target.address = Address::Tcp {
                host: "db.invalid".into(),
                port,
            };
            target.tls = Tls::Disabled;
        });
    }
}

#[test]
fn a_command_before_the_connection_keeps_the_host_name_for_tls() {
    let Some(folder) = certs() else {
        println!("skipped: SQLN_TEST_TLS is not set");
        return;
    };
    let ca = folder.join("ca.crt");
    for server in tls_servers() {
        let user = user_of(&server);
        let scheme = server.scheme;
        // Nothing listens on port 1, and the certificate names only `localhost`.
        let uri = format!(
            "{scheme}://{user}:spike@localhost:1/spike?sslmode=verify-full&sslrootcert={}",
            ca.display()
        );
        connect_through(&uri, server.port, |_| {});
    }
}
