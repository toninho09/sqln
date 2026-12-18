//! Views and the form of each definition.

use super::*;

#[test]
fn the_navigator_opens_a_view_and_its_columns() {
    let (mut f, _) = kept_sessions(KeyboardMode::Conventional);
    f.navigator();
    f.code(KeyCode::Right);
    f.pump_sees("public");
    f.code(KeyCode::Down);
    f.code(KeyCode::Down);
    f.code(KeyCode::Right);
    f.assert_sees("▸ active_us… (view)");
    f.assert_sees("Order Items");
}

#[test]
fn a_form_for_a_network_definition_keeps_each_value() {
    let mut target = local_target();
    target.tls = Tls::Verify(TlsFiles {
        ca: Some("ca.pem".into()),
        client: Some(ClientCertificate {
            certificate: "c.pem".into(),
            key: "k.pem".into(),
        }),
    });
    let mut definition = Definition::new("kept", Source::Network(target));
    definition.read_only = true;
    definition.max_connections = 2;
    definition.connect_timeout = Duration::from_secs(9);
    let form = ConnectionForm::editing(1, &definition, false);
    assert_eq!(form.definition().unwrap(), definition);
}

#[test]
fn a_form_for_a_socket_keeps_the_address() {
    let mut target = local_target();
    target.address = Address::Socket("/tmp/db.sock".into());
    let definition = Definition::new("socket", Source::Network(target));
    let form = ConnectionForm::editing(1, &definition, false);
    assert_eq!(form.definition().unwrap(), definition);
}

#[test]
fn a_form_for_a_sqlite_definition_keeps_each_value() {
    let mut target = SqliteTarget::new("data.db");
    target.foreign_keys = Some(true);
    target.busy_timeout = Duration::from_secs(9);
    let mut definition = Definition::new("file", Source::Sqlite(target));
    definition.read_only = true;
    definition.max_connections = 1;
    let form = ConnectionForm::editing(1, &definition, false);
    assert_eq!(form.definition().unwrap(), definition);
}

#[test]
fn the_summary_of_a_definition_holds_no_password() {
    let definition = Definition::new("kept", Source::Network(local_target()));
    assert!(!definition.summary().contains("hunter2-secret"));
    assert!(!format!("{definition:?}").contains("hunter2-secret"));
}
