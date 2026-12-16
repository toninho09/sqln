// Tests of the HTTP client that the connectors share: the host that receives the
// credentials of a connection.

use sqln_session::connector::http::same_host;

#[test]
fn the_same_host_keeps_the_credentials_in_one_place() {
    assert!(same_host(
        "https://trino.example.com:443",
        "https://trino.example.com/v1/statement/1"
    ));
    assert!(same_host(
        "http://127.0.0.1:18088",
        "http://127.0.0.1:8080/v1/statement/1"
    ));
    assert!(same_host(
        "http://127.0.0.1:18088",
        "http://127.0.0.1:18088/v1/statement/1"
    ));
    assert!(!same_host(
        "http://127.0.0.1:18088",
        "http://127.0.0.2:18088/v1/statement/1"
    ));
    assert!(!same_host(
        "http://127.0.0.1:18088",
        "https://127.0.0.1:18088/v1/statement/1"
    ));
    assert!(!same_host("http://127.0.0.1:18088", "not a URI"));
}
