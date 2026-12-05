//! Measures the filter of a Kafka read on messages built in memory, as `read.rs` of the
//! driver examines each message: the JSON of the key and of the value only when the
//! filter needs them, then the filter. The last row adds the handoff of the blocking
//! pool, once per batch of 256 messages, as a read pays it. It prints one table and never
//! fails: it has no target, and the numbers vary by machine. The target is in
//! `tests/latency.rs`, on the same messages and the same examination.
//!
//! Run all of it with `make bench`. Run a part with
//! `cargo bench --bench kafka_filter -- <part of a name>`.
//!
//! No broker and no environment variable: the messages never leave the process.
#![allow(clippy::unwrap_used, clippy::expect_used)] // Test code: a panic is a failure.

#[path = "measure/kafka_messages.rs"]
mod kafka_messages;
mod measure;

use kafka_messages::{MATCHES, MESSAGES, batches, examine, messages, needs, parse_filter};
use measure::{Bench, print_header};
use sqln::connector::kafka::filter::Evaluation;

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
            let needs = needs(None);
            let parsed = messages
                .iter()
                .enumerate()
                .filter(|(index, (key, value))| {
                    examine(*index, key, value, None, needs, &evaluation)
                })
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
            let needs = needs(Some(&parsed));
            let matched = messages
                .iter()
                .enumerate()
                .filter(|(index, (key, value))| {
                    examine(*index, key, value, Some(&parsed), needs, &evaluation)
                })
                .count();
            assert_eq!(matched, MATCHES);
            matched
        });
    }
    // The handoff of the blocking pool, paid once per batch instead of once per message.
    bench.rate(
        "kafka/read 256 messages per blocking task, value.total > 10",
        amount,
        || {
            let runtime = tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .build()
                .unwrap();
            (runtime, messages())
        },
        |(runtime, data)| {
            let parsed = parse_filter("value.total > 10");
            let matched = batches(runtime, data, &parsed, &Evaluation::default());
            assert_eq!(matched, MATCHES);
            matched as u64
        },
    );
}
