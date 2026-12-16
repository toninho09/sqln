// The connection form with a connection text.

use sqln_session::connector::target::SourceKind;
use sqln_ui::form::{ConnectionForm, Field};

#[test]
fn the_form_text_refuses_an_option_of_the_command_line() {
    let mut form = ConnectionForm::new();
    form.use_uri = true;
    form.focus_on(Field::Name);
    form.on_paste("app");
    form.focus_on(Field::Uri);
    form.on_paste("postgres://u@h/d?pool=2");
    let error = form.definition().unwrap_err();
    assert_eq!(error.field, Field::Uri);
    assert_eq!(
        error.message,
        "pool is valid only on the command line. Use the form fields."
    );
}

#[test]
fn an_edit_keeps_the_batch_of_a_kafka_connection_that_the_file_set() {
    use sqln_exec::connection::{Definition, Source};
    use sqln_session::connector::target::KafkaOptions;

    let mut target = sqln_session::connector::target::parse_uri("kafka://localhost:9092").unwrap();
    target.kafka = KafkaOptions {
        batch_messages: Some(16),
        batch_bytes: Some(4096),
        ..target.kafka.clone()
    };
    let definition = Definition::new("orders", Source::Network(target));
    let form = ConnectionForm::editing(1, &definition, false);
    let Source::Network(saved) = &form.definition().unwrap().source else {
        panic!("the source is a network address");
    };
    assert_eq!(saved.kafka.batch(), (16, 4096));
}

fn postgres_form() -> ConnectionForm {
    let mut form = ConnectionForm::new();
    for (field, value) in [
        (Field::Name, "rds"),
        (Field::Host, "db.internal"),
        (Field::User, "app"),
        (Field::Password, "typed"),
    ] {
        form.focus_on(field);
        form.on_paste(value);
    }
    form
}

#[test]
fn a_password_command_replaces_the_password_and_the_credential_fields() {
    let mut form = postgres_form();
    assert!(form.fields().contains(&Field::Password));
    assert!(form.fields().contains(&Field::Credential));
    form.focus_on(Field::PasswordCommand);
    form.on_paste("echo token");
    let fields = form.fields();
    assert!(!fields.contains(&Field::Password), "{fields:?}");
    assert!(!fields.contains(&Field::Credential), "{fields:?}");
    let definition = form.definition().unwrap();
    assert_eq!(definition.password_command.as_deref(), Some("echo token"));
    // The typed password does not go to the definition.
    assert!(definition.password().is_none());
}

#[test]
fn a_password_command_refuses_a_source_a_second_command_and_a_bad_line() {
    let mut form = postgres_form();
    form.focus_on(Field::PasswordCommand);
    form.on_paste("echo token");
    form.focus_on(Field::PreConnect);
    form.on_paste("ssh -L $SQLN_LOCAL_PORT:db:5432 bastion");
    let error = form.definition().unwrap_err();
    assert_eq!(error.field, Field::PasswordCommand);

    let mut redis = ConnectionForm::new();
    redis.kind = SourceKind::Redis;
    assert!(!redis.fields().contains(&Field::PasswordCommand));
}

#[test]
fn an_edit_keeps_the_password_command() {
    let mut form = postgres_form();
    form.focus_on(Field::PasswordCommand);
    form.on_paste("echo token");
    let definition = form.definition().unwrap();
    let edit = ConnectionForm::editing(1, &definition, false);
    assert_eq!(edit.text(Field::PasswordCommand), "echo token");
    assert_eq!(
        edit.definition().unwrap().password_command.as_deref(),
        Some("echo token")
    );
}

#[test]
fn the_hidden_columns_go_to_the_definition_and_back_to_an_edit() {
    let mut form = postgres_form();
    form.focus_on(Field::MaskColumns);
    form.on_paste("email, card_*, email");
    let definition = form.definition().unwrap();
    assert_eq!(definition.mask_columns, ["email", "card_*"]);
    let edit = ConnectionForm::editing(1, &definition, false);
    assert_eq!(edit.text(Field::MaskColumns), "email, card_*");
    assert_eq!(
        edit.definition().unwrap().mask_columns,
        definition.mask_columns
    );
}

#[test]
fn too_many_hidden_columns_are_refused_at_the_field() {
    let mut form = postgres_form();
    form.focus_on(Field::MaskColumns);
    form.on_paste(
        &(0..33)
            .map(|n| format!("c{n}"))
            .collect::<Vec<_>>()
            .join(","),
    );
    assert_eq!(form.definition().unwrap_err().field, Field::MaskColumns);
}

#[test]
fn the_startup_sql_goes_to_the_definition_and_a_read_only_connection_refuses_a_change() {
    let mut form = postgres_form();
    form.focus_on(Field::StartupSql);
    form.on_paste("SET search_path = app; SET TIME ZONE 'UTC'");
    let definition = form.definition().unwrap();
    assert_eq!(
        definition.startup_sql.as_deref(),
        Some("SET search_path = app; SET TIME ZONE 'UTC'")
    );
    let edit = ConnectionForm::editing(1, &definition, false);
    assert_eq!(
        edit.text(Field::StartupSql),
        "SET search_path = app; SET TIME ZONE 'UTC'"
    );

    form.read_only = true;
    form.focus_on(Field::StartupSql);
    form.on_paste("; DELETE FROM audit");
    let error = form.definition().unwrap_err();
    assert_eq!(error.field, Field::StartupSql);
    assert!(error.message.contains("read-only"), "{}", error.message);

    let mut redis = ConnectionForm::new();
    redis.kind = SourceKind::Redis;
    assert!(!redis.fields().contains(&Field::StartupSql));
}
