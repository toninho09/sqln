// The connection form with a connection text.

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
