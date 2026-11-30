//! The messages and the examination of the Kafka filter report and of its latency target.
//! The messages are built in memory, so no broker and no environment variable take part.
#![allow(clippy::unwrap_used, clippy::expect_used)] // Test code: a panic is a failure.

use std::sync::Arc;

use sqln::connector::kafka::command::{Cursor, tokenize};
use sqln::connector::kafka::decode::Decoded;
use sqln::connector::kafka::filter::{Evaluation, Filter, Message, Meta, Needs, parse};

/// The messages of one run.
pub(crate) const MESSAGES: usize = 100_000;
/// The messages that match each filter: one in four.
pub(crate) const MATCHES: usize = MESSAGES / 4;
/// The messages of one batch of a read when the connection sets no number.
pub(crate) const BATCH: usize = 256;
/// The bytes of the value of each message.
const VALUE_BYTES: std::ops::RangeInclusive<usize> = 50..=100;

/// Reads a filter as a statement does. The filter must read the whole text.
pub(crate) fn parse_filter(text: &str) -> Filter {
    let tokens = tokenize(text).unwrap();
    let mut cursor = Cursor::new(&tokens, text.len());
    let filter = parse(&mut cursor).unwrap();
    assert!(cursor.peek().is_none(), "the filter must read all words");
    filter
}

/// Builds the messages of a run: the key and the value as text, before the JSON. One
/// message in four matches each filter: its key starts with `order-`, its total is 50,
/// and its customer is Ana. The others have `refund-`, 5, and Bia.
pub(crate) fn messages() -> Arc<Vec<(Decoded, Decoded)>> {
    let messages = (0..MESSAGES)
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
        .collect::<Vec<_>>();
    Arc::new(messages)
}

/// The needs of a filter, as a read computes them once per batch. Without a filter, the
/// baseline reads the value as every `value.*` filter does.
pub(crate) fn needs(filter: Option<&Filter>) -> Needs {
    match filter {
        Some(filter) => filter.needs(),
        None => Needs {
            value: true,
            ..Needs::default()
        },
    }
}

/// Examines one message as a read does, without the row: the JSON of the key and of the
/// value only when `needs` reads them, their text only for a text condition, then the
/// filter. Without a filter, it returns whether the value holds JSON.
pub(crate) fn examine(
    index: usize,
    key: &Decoded,
    value: &Decoded,
    filter: Option<&Filter>,
    needs: Needs,
    evaluation: &Evaluation,
) -> bool {
    evaluation.check().unwrap();
    let key_json = needs.key.then(|| key.json()).flatten();
    let value_json = needs.value.then(|| value.json()).flatten();
    let message = Message {
        partition: 0,
        offset: index as i64,
        timestamp: Some(1_700_000_000_000 + index as i64),
        key: needs.key_text.then(|| key.text()).flatten(),
        key_json: key_json.as_deref(),
        value: needs.value_text.then(|| value.text()).flatten(),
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

/// Counts the matches of a filter in the messages, in one blocking task per batch, as a
/// read hands its batches to the blocking pool.
pub(crate) fn batches(
    runtime: &tokio::runtime::Runtime,
    data: &Arc<Vec<(Decoded, Decoded)>>,
    filter: &Filter,
    evaluation: &Evaluation,
) -> usize {
    let needs = needs(Some(filter));
    let filter = Arc::new(filter.clone());
    runtime.block_on(async {
        let mut matched = 0;
        for start in (0..data.len()).step_by(BATCH) {
            let (data, filter, evaluation) =
                (Arc::clone(data), Arc::clone(&filter), evaluation.clone());
            matched += tokio::task::spawn_blocking(move || {
                let end = (start + BATCH).min(data.len());
                (start..end)
                    .filter(|index| {
                        let (key, value) = &data[*index];
                        examine(*index, key, value, Some(&filter), needs, &evaluation)
                    })
                    .count()
            })
            .await
            .unwrap();
        }
        matched
    })
}
