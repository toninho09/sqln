//! The Kafka text: SASL, the registry, the consumer group, and the command lines.

use super::*;

// The tests below need no server.

#[test]
fn a_kafka_text_reads_sasl_and_the_registry() {
    let target = parse_uri(
        "kafka://ana:pw@broker.example:9093?sasl=scram-sha-256&registry=https://sr.example",
    )
    .unwrap();
    assert_eq!(target.engine, Engine::Kafka);
    assert_eq!(target.user, "ana");
    assert_eq!(target.kafka.sasl, Sasl::ScramSha256);
    let registry = target.kafka.registry.clone().unwrap();
    assert_eq!(registry.url, "https://sr.example");
    // Kafka uses only the first attempt of the automatic mode.
    assert_eq!(target.tls, sqln::connector::target::Tls::Auto);
    assert!(matches!(
        target.first_tls(),
        sqln::connector::target::Tls::Verify(_)
    ));

    let local = parse_uri("kafka://127.0.0.1").unwrap();
    assert_eq!(local.kafka.sasl, Sasl::ScramSha512, "the default mechanism");
    assert_eq!(local.label(), "127.0.0.1:9092");
    assert!(matches!(
        local.first_tls(),
        sqln::connector::target::Tls::Disabled
    ));
    let always = parse_uri("kafkas://127.0.0.1").unwrap();
    assert!(matches!(
        always.tls,
        sqln::connector::target::Tls::Verify(_)
    ));
}

#[test]
fn a_kafka_text_refuses_what_kafka_does_not_have() {
    for (text, part) in [
        ("kafka://127.0.0.1/db", "no database"),
        ("kafka:///?socket=/tmp/k.sock", "socket"),
        ("kafka://127.0.0.1?sasl=gssapi", "sasl must be"),
        ("redis://127.0.0.1?sasl=plain", "only for kafka"),
        ("kafkas://127.0.0.1?sslmode=disable", "always uses TLS"),
    ] {
        let error = parse_uri(text).unwrap_err();
        assert!(error.contains(part), "{text}: {error}");
    }
}

#[test]
fn a_kafka_text_reads_the_consumer_group() {
    let target = parse_uri("kafka://127.0.0.1?group=team-a.reader").unwrap();
    assert_eq!(target.kafka.group.as_deref(), Some("team-a.reader"));
    assert_eq!(target.kafka.read_group(), "team-a.reader");
    let target = parse_uri("kafka://127.0.0.1?group=").unwrap();
    assert_eq!(target.kafka.group, None, "an empty group keeps the default");
    assert_eq!(target.kafka.read_group(), "sqln-read");
    for (text, part) in [
        ("kafka://127.0.0.1?group=a%20b", "space"),
        ("kafka://127.0.0.1?group=a%1Bb", "control"),
        ("redis://127.0.0.1?group=a", "only for kafka"),
    ] {
        let error = parse_uri(text).unwrap_err();
        assert!(error.contains(part), "{text}: {error}");
    }
}

#[test]
fn each_line_is_one_kafka_command_and_only_tail_is_continuous() {
    let text = "TOPICS\n# a note\nCONSUME orders WHERE key = 'a;b'\n\nTAIL orders\n";
    let found: Vec<&str> = split(text, Dialect::Kafka)
        .iter()
        .map(|statement| statement.text(text))
        .collect();
    assert_eq!(
        found,
        ["TOPICS", "CONSUME orders WHERE key = 'a;b'", "TAIL orders"]
    );
    assert!(is_continuous("tail orders", Dialect::Kafka));
    assert!(is_continuous("# note\nTAIL orders", Dialect::Kafka));
    assert!(!is_continuous("CONSUME orders", Dialect::Kafka));
    assert!(!is_continuous("TAIL orders", Dialect::Postgres));
    for read in [
        "TOPICS",
        "CONSUME t",
        "GROUP g",
        "GROUPS",
        "PARTITIONS t",
        "TAIL t",
    ] {
        assert!(!changes_state(read, Dialect::Kafka), "{read}");
    }
    assert!(
        changes_state("DELETE t", Dialect::Kafka),
        "an unknown command asks first"
    );
}

#[test]
fn the_list_holds_commands_then_names_then_clauses() {
    let commands: Vec<String> = labels("CO").into_iter().map(|item| item.0).collect();
    assert_eq!(commands, ["CONSUME"]);
    let topics = labels("CONSUME ord");
    assert!(topics.contains(&("orders".to_owned(), "orders".to_owned())));
    assert!(
        topics.contains(&("order events".to_owned(), "\"order events\"".to_owned())),
        "a name with a space gets quotes: {topics:?}"
    );
    assert_eq!(
        labels("GROUP bi"),
        [("billing".to_owned(), "billing".to_owned())]
    );
    let clauses: Vec<String> = labels("CONSUME orders WH")
        .into_iter()
        .map(|item| item.0)
        .collect();
    // The line list holds all filter words, and WHEN starts a CASE in the filter.
    assert_eq!(clauses, ["WHEN", "WHERE"]);
    assert!(labels("TOPICS x").is_empty(), "TOPICS takes no name");
    assert_eq!(labels("SEL"), [("SELECT".to_owned(), "SELECT".to_owned())]);
}
