//! Measures the filter of a Kafka read on messages built in memory, as `read.rs` of the
//! driver examines each message: the JSON of the key and of the value only when the
//! filter needs them, then the filter. It prints one table and never fails: it has no
//! target, and the numbers vary by machine.
//!
//! Run all of it with `make bench`. Run a part with
//! `cargo bench --bench kafka_filter -- <part of a name>`.
//!
//! No broker and no environment variable: the messages never leave the process.
#![allow(clippy::unwrap_used, clippy::expect_used)] // Test code: a panic is a failure.

mod measure;

use measure::{Bench, print_header};
use sqln::connector::kafka::command::{Cursor, tokenize};
use sqln::connector::kafka::decode::Decoded;
use sqln::connector::kafka::filter::{Evaluation, Filter, Message, Meta, Needs, parse};

/// The messages of one run.
const MESSAGES: usize = 100_000;
/// The messages that match each filter: one in four.
const MATCHES: usize = MESSAGES / 4;
/// The bytes of the value of each message.
const VALUE_BYTES: std::ops::RangeInclusive<usize> = 50..=100;

/// Reads a filter as a statement does. The filter must read the whole text.
fn parse_filter(text: &str) -> Filter {
    let tokens = tokenize(text).unwrap();
    let mut cursor = Cursor::new(&tokens, text.len());
    let filter = parse(&mut cursor).unwrap();
    assert!(cursor.peek().is_none(), "the filter must read all words");
    filter
}

/// Builds the messages of a run: the key and the value as text, before the JSON. One
/// message in four matches each filter: its key starts with `order-`, its total is 50,
/// and its customer is Ana. The others have `refund-`, 5, and Bia.
fn messages() -> Vec<(Decoded, Decoded)> {
    (0..MESSAGES)
        .map(|i| {
            let matching = i % 4 == 0;
            let key = if matching {
                format!("order-{i}")
            } else {
                format!("refund-{i}")
            };
            let (total, name) = if matching { (50, "Ana") } else { (5, "Bia") };
            let value = format!(
                r#"{{"id": {i}, "total": {total}, "currency": "BRL", "customer": {{"name": "{name}"}}}}"#
            );
            assert!(
                VALUE_BYTES.contains(&value.len()),
                "{} bytes: {value}",
                value.len()
            );
            (Decoded::Text(key), Decoded::Text(value))
        })
        .collect()
}

/// Examines one message as a read does, without the row: the JSON of the key and of the
/// value only when the filter needs them, then the filter. Without a filter, it reads the
/// value as every `value.*` filter does, and returns whether the value holds JSON.
fn examine(
    index: usize,
    key: &Decoded,
    value: &Decoded,
    filter: Option<&Filter>,
    evaluation: &Evaluation,
) -> bool {
    evaluation.check().unwrap();
    let needs = match filter {
        Some(filter) => filter.needs(),
        None => Needs {
            value: true,
            ..Needs::default()
        },
    };
    let key_json = needs.key.then(|| key.json()).flatten();
    let value_json = needs.value.then(|| value.json()).flatten();
    let message = Message {
        partition: 0,
        offset: index as i64,
        timestamp: Some(1_700_000_000_000 + index as i64),
        key: key.text(),
        key_json: key_json.as_deref(),
        value: value.text(),
        json: value_json.as_deref(),
        headers: None,
        headers_json: None,
        schema: None,
        meta: Meta {
            now: 0,
            key_bytes: key.text().map(str::len),
            value_bytes: value.text().map(str::len),
        },
    };
    match filter {
        Some(filter) => filter.matches(&message, evaluation).unwrap(),
        None => message.json.is_some(),
    }
}

fn main() {
    let mut bench = Bench::from_args();
    let amount = (MESSAGES, "messages");
    print_header();
    bench.rate(
        "kafka/filter none, parse the value JSON",
        amount,
        messages,
        |messages| {
            let evaluation = Evaluation::default();
            let parsed = messages
                .iter()
                .enumerate()
                .filter(|(index, (key, value))| examine(*index, key, value, None, &evaluation))
                .count();
            assert_eq!(parsed, MESSAGES);
            parsed
        },
    );
    for (name, text) in [
        ("kafka/filter value.total > 10", "value.total > 10"),
        (
            "kafka/filter value.customer.name = 'Ana'",
            "value.customer.name = 'Ana'",
        ),
        ("kafka/filter value CONTAINS 'ana'", "value CONTAINS 'ana'"),
        (
            "kafka/filter key MATCHES '^order-'",
            "key MATCHES '^order-'",
        ),
    ] {
        let parsed = parse_filter(text);
        bench.rate(name, amount, messages, |messages| {
            let evaluation = Evaluation::default();
            let matched = messages
                .iter()
                .enumerate()
                .filter(|(index, (key, value))| {
                    examine(*index, key, value, Some(&parsed), &evaluation)
                })
                .count();
            assert_eq!(matched, MATCHES);
            matched
        });
    }
}
