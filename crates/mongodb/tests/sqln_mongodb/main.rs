//! Tests of the MongoDB connector: the conversion of values without a server, and a real
//! server in `server.rs`.
#![allow(clippy::unwrap_used, clippy::expect_used)] // Test code: a panic is a failure.

mod server;

use std::sync::Arc;

use mongodb::bson::{Bson, doc};
use sqln_core::grid::{Budget, Row};
use sqln_core::sink::{ResultSink, SinkEvent, StatementKey};
use sqln_mongodb::{bson_document, json};
use sqln_sql::sql::mongodb::{Value, parse_value};
use tokio::sync::mpsc::{Receiver, channel};

pub(crate) fn new_sink(cap: usize) -> (ResultSink, Receiver<SinkEvent>) {
    let (events, inbox) = channel(1024);
    let key = StatementKey {
        console: 1,
        execution: 1,
        index: 0,
    };
    (
        ResultSink::new(key, events, Arc::new(Budget::new(1 << 30)), cap),
        inbox,
    )
}

/// Returns the columns and the rows that reached the sink.
pub(crate) fn received(inbox: &mut Receiver<SinkEvent>) -> (Vec<String>, Vec<Row>) {
    let (mut columns, mut rows) = (Vec::new(), Vec::new());
    while let Ok(event) = inbox.try_recv() {
        match event {
            SinkEvent::Columns { columns: names, .. } => columns = names,
            SinkEvent::Rows { rows: batch, .. } => rows.extend(batch),
            _ => {}
        }
    }
    (columns, rows)
}

fn converted(text: &str) -> mongodb::bson::Document {
    let Value::Document(fields) = parse_value(text).unwrap() else {
        panic!("the text is a document");
    };
    bson_document(&fields).unwrap()
}

#[test]
fn shell_values_become_bson_in_the_order_of_the_text() {
    let document = converted(
        "{z: 1, a: NumberLong('5'), d: NumberDecimal('1.50'), at: ISODate('2026-01-02'), \
         id: ObjectId('6553f1a2b4c5d6e7f8091a2b'), r: /x/mi, b: BinData(0, 'AQI='), \
         u: UUID('123e4567-e89b-12d3-a456-426614174000'), t: Timestamp(1, 2)}",
    );
    let keys: Vec<&str> = document.keys().map(String::as_str).collect();
    assert_eq!(keys, ["z", "a", "d", "at", "id", "r", "b", "u", "t"]);
    assert_eq!(document.get("z"), Some(&Bson::Int32(1)));
    assert_eq!(document.get("a"), Some(&Bson::Int64(5)));
    assert_eq!(
        document.get_datetime("at").unwrap().timestamp_millis(),
        1_767_312_000_000
    );
    let Some(Bson::RegularExpression(regex)) = document.get("r") else {
        panic!("r is a regular expression");
    };
    // BSON needs the options in alphabetical order.
    assert_eq!(regex.options.as_str(), "im");
}

#[test]
fn bad_texts_give_a_reason() {
    let Value::Document(fields) = parse_value("{at: ISODate('yesterday')}").unwrap() else {
        panic!("the text is a document");
    };
    assert!(bson_document(&fields).unwrap_err().contains("ISO 8601"));
    let Value::Document(fields) = parse_value("{d: NumberDecimal('abc')}").unwrap() else {
        panic!("the text is a document");
    };
    assert!(bson_document(&fields).is_err());
}

#[test]
fn documents_become_relaxed_extended_json_that_reads_back() {
    let document = doc! {
        "_id": mongodb::bson::oid::ObjectId::parse_str("6553f1a2b4c5d6e7f8091a2b").unwrap(),
        "name": "a\"b\n\u{1b}[31m",
        "n": 3,
        "big": 9_007_199_254_740_993_i64,
        "low": -9_007_199_254_740_992_i64,
        "plain": 9_007_199_254_740_991_i64,
        "x": 1.0,
        "nan": f64::NAN,
        "at": mongodb::bson::DateTime::from_millis(1_767_312_000_000),
        "old": mongodb::bson::DateTime::from_millis(-1),
        "nested": {"b": 2, "a": [1, Bson::Null, true]},
    };
    let text = json(&document);
    assert_eq!(
        text,
        "{\"_id\": {\"$oid\": \"6553f1a2b4c5d6e7f8091a2b\"}, \"name\": \"a\\\"b\\n\\u001b[31m\", \
         \"n\": 3, \"big\": {\"$numberLong\": \"9007199254740993\"}, \
         \"low\": {\"$numberLong\": \"-9007199254740992\"}, \"plain\": 9007199254740991, \"x\": 1.0, \"nan\": {\"$numberDouble\": \"NaN\"}, \
         \"at\": {\"$date\": \"2026-01-02T00:00:00Z\"}, \
         \"old\": {\"$date\": {\"$numberLong\": \"-1\"}}, \"nested\": {\"b\": 2, \"a\": [1, null, true]}}"
    );
    // The text of the grid reads back as the same document.
    assert_eq!(converted(&text).get("_id"), document.get("_id"));
    assert_eq!(converted(&text).get("at"), document.get("at"));
    assert_eq!(converted(&text).get("x"), Some(&Bson::Double(1.0)));
    assert_eq!(converted(&text).get("big"), document.get("big"));
    assert_eq!(converted(&text).get("low"), document.get("low"));
    // A plain Int64 reads back as a double with the same value.
    assert_eq!(
        converted(&text).get("plain"),
        Some(&Bson::Double(9_007_199_254_740_991.0))
    );
}
