//! The tests of the Kafka filter: parsing and evaluation.

use super::super::command::{Cursor, tokenize};
use super::*;

fn filter(text: &str) -> Result<Filter, ExecError> {
    let tokens = tokenize(text).unwrap();
    let mut cursor = Cursor::new(&tokens, text.len());
    let filter = parse(&mut cursor)?;
    assert!(cursor.peek().is_none(), "the filter must read all words");
    Ok(filter)
}

const HEADERS: &str = r#"{"source":"web","tag":["a","b"]}"#;

fn check(text: &str, json: &str) -> bool {
    let json: Json = serde_json::from_str(json).unwrap();
    let headers: Json = serde_json::from_str(HEADERS).unwrap();
    let value = json.to_string();
    let message = Message {
        partition: 3,
        offset: 42,
        timestamp: Some(1_767_312_000_000),
        key: Some("Order-17"),
        value: Some(&value),
        json: Some(&json),
        headers: Some(HEADERS),
        headers_json: Some(&headers),
        schema: Some("value 7 avro"),
        ..Message::default()
    };
    filter(text)
        .unwrap()
        .matches(&message, &Evaluation::default())
        .unwrap()
}

#[test]
fn a_deep_filter_is_refused_before_the_stack_ends() {
    let deep = format!("{}value.a = 1{}", "(".repeat(5_000), ")".repeat(5_000));
    let error = filter(&deep).unwrap_err();
    assert_eq!(error.message, text::KAFKA_TOO_DEEP);
    let nots = format!("{}value.a = 1", "NOT ".repeat(5_000));
    assert_eq!(filter(&nots).unwrap_err().message, text::KAFKA_TOO_DEEP);
    // Many levels side by side are not deep.
    let wide = vec!["NOT (value.a = 1)"; 300].join(" AND ");
    assert!(filter(&wide).is_ok());
    let nested = format!("{}value.a = 1{}", "(".repeat(40), ")".repeat(40));
    assert!(filter(&nested).is_ok());
    // A quantifier nests its body. The first item has the name `end`.
    let names: String = (0..5_000)
        .map(|index| format!("ANY end{index} IN value.a SATISFIES "))
        .collect();
    let quantified = format!(
        "ANY end IN value.a SATISFIES {names}end = 1{}",
        " END".repeat(5_001)
    );
    assert_eq!(
        filter(&quantified).unwrap_err().message,
        text::KAFKA_TOO_DEEP
    );
}

#[test]
fn each_operator_compares_a_field_of_the_same_type() {
    let json = r#"{"total": 12.5, "name": "Ana", "paid": true, "items": [{"sku": "a"}]}"#;
    assert!(check("value.total = 12.5", json));
    assert!(check("value.total != 3", json));
    assert!(check("value.total < 13", json));
    assert!(check("value.total <= 12.5", json));
    assert!(check("value.total > 12", json));
    assert!(check("value.total >= 12.5", json));
    assert!(check("value.name = 'Ana'", json));
    assert!(check("value.name > 'A'", json));
    assert!(check("value.paid = true", json));
    assert!(check("value.items.0.sku = 'a'", json));
    assert!(
        !check("value.total = '12.5'", json),
        "a text is not a number"
    );
    assert!(check("value.paid > false", json), "true comes after false");
}

#[test]
fn a_missing_field_is_false_and_null_has_its_own_rule() {
    let json = r#"{"note": null, "name": "Ana"}"#;
    assert!(!check("value.missing = 1", json));
    assert!(!check("value.missing != 1", json));
    assert!(check("NOT value.missing = 1", json));
    assert!(check("value.note = null", json));
    assert!(!check("value.note != null", json));
    assert!(check("value.name != null", json));
    assert!(!check("value.note > 1", json));
    assert!(!check("value.missing = null", json));
}

#[test]
fn text_conditions_read_key_value_and_headers() {
    let json = r#"{"name": "Ana Silva"}"#;
    assert!(check("key = 'Order-17'", json));
    assert!(
        !check("key = 'order-17'", json),
        "the key compares with case"
    );
    assert!(check("key CONTAINS 'order'", json), "contains ignores case");
    assert!(check("value contains 'SILVA'", json));
    assert!(check("headers CONTAINS 'web'", json));
    assert!(check("key MATCHES '^Order-[0-9]+$'", json));
    assert!(!check("key MATCHES '^order'", json));
    assert!(check("key MATCHES '(?i)^order'", json));
}

#[test]
fn and_comes_before_or_and_parentheses_change_the_order() {
    let json = r#"{"a": 1, "b": 2}"#;
    assert!(check("value.a = 9 AND value.b = 9 OR value.a = 1", json));
    assert!(!check("value.a = 9 AND (value.b = 9 OR value.a = 1)", json));
    assert!(check("NOT (value.a = 9)", json));
}

#[test]
fn errors_give_the_position() {
    assert_eq!(filter("key MATCHES '('").unwrap_err().offset, Some(12));
    assert_eq!(filter("size = 1").unwrap_err().offset, Some(0));
    assert_eq!(filter("value.a ~ 1").unwrap_err().offset, Some(8));
    assert_eq!(filter("(value.a = 1").unwrap_err().offset, Some(12));
    assert_eq!(filter("partition > 'a'").unwrap_err().offset, Some(12));
    assert_eq!(filter("partition.a = 1").unwrap_err().offset, Some(0));
    assert_eq!(filter("value.a =").unwrap_err().offset, Some(9));
}

#[test]
fn brackets_read_an_item_and_a_negative_index_counts_from_the_end() {
    let json = r#"{"items": [{"sku": "a"}, {"sku": "b"}, {"sku": "c"}]}"#;
    assert!(check("value.items[0].sku = 'a'", json));
    assert!(check("value.items.0.sku = 'a'", json), "the dot form stays");
    assert!(check("value.items[-1].sku = 'c'", json));
    assert!(check("value.items[-3].sku = 'a'", json));
    assert!(!check("value.items[3].sku = 'a'", json));
    assert!(!check("value.items[-4].sku != 'a'", json));
    assert!(!check("value.items[0] = 1", r#"{"items": {"0": 1}}"#));
    assert!(check("value[1] = 2", "[1, 2]"));
}

#[test]
fn any_item_matches_when_one_item_matches() {
    let json = r#"{"items": [{"sku": "a", "n": 1}, {"sku": "b", "n": 5}], "empty": []}"#;
    assert!(check("value.items[*].sku = 'b'", json));
    assert!(!check("value.items[*].sku = 'z'", json));
    assert!(check("value.items[*].sku != 'a'", json), "one item differs");
    assert!(!check("NOT value.items[*].sku = 'a'", json));
    assert!(check("NOT value.items[*].sku = 'z'", json));
    assert!(check("value.items[*].n > 4", json));
    assert!(check("value.items[*].n <= 1", json));
    assert!(!check("value.items[*].n >= 6", json));
    assert!(!check("value.empty[*] = 1", json));
    assert!(
        !check("value.items[0].sku[*] = 'a'", json),
        "a text has no items"
    );
    let nested = r#"{"orders": [{"tags": ["x"]}, {"tags": ["y", "vip"]}]}"#;
    assert!(check("value.orders[*].tags[*] = 'vip'", nested));
    assert!(check("value.orders[-1].tags[*] = 'y'", nested));
}

#[test]
fn in_finds_an_item_of_the_same_type() {
    let json = r#"{"tags": ["vip", "eu"], "codes": [7, null, true], "name": "vip"}"#;
    assert!(check("'vip' IN value.tags", json));
    assert!(!check("'VIP' IN value.tags", json), "IN compares with case");
    assert!(check("7 IN value.codes", json));
    assert!(!check("'7' IN value.codes", json), "a text is not a number");
    assert!(check("null IN value.codes", json));
    assert!(check("true IN value.codes", json));
    assert!(!check("false IN value.codes", json));
    assert!(!check("'vip' IN value.name", json), "a text is not a list");
    assert!(!check("'vip' IN value.missing", json));
    assert!(check("'a' IN value", r#"["a"]"#));
    assert!(check("NOT 'us' IN value.tags AND 'eu' IN value.tags", json));
    assert!(check("value.name IN value.tags", json));
    assert!(check("'b' IN headers.tag", json));
}

#[test]
fn size_counts_the_items_of_a_list() {
    let json = r#"{"items": [1, 2, 3], "empty": [], "name": "abc", "o": {"a": 1}}"#;
    assert!(check("SIZE(value.items) = 3", json));
    assert!(check("size(value.items) != 2", json));
    assert!(check("SIZE(value.items) > 2", json));
    assert!(check("SIZE(value.items) >= 3", json));
    assert!(check("SIZE(value.items) < 4", json));
    assert!(check("SIZE(value.items) <= 3", json));
    assert!(check("SIZE(value.empty) = 0", json));
    assert!(!check("SIZE(value.name) = 3", json), "a text is not a list");
    assert!(!check("SIZE(value.o) = 1", json));
    assert!(!check("SIZE(value.missing) = 0", json));
    assert!(!check("SIZE(value.missing) != 0", json));
    assert!(check("SIZE(value) = 2", "[1, 2]"));
    assert!(check("(SIZE(value.items) = 3)", json));
}

#[test]
fn array_errors_give_the_position() {
    assert_eq!(filter("SIZE(value.a[*]) = 1").unwrap_err().offset, Some(5));
    assert_eq!(filter("SIZE value.a = 1").unwrap_err().offset, Some(0));
    assert_eq!(filter("SIZE(value.a = 1").unwrap_err().offset, Some(13));
    assert_eq!(filter("SIZE(value.a) = 'x'").unwrap_err().offset, Some(16));
    assert_eq!(
        filter("SIZE(value.a) CONTAINS 'x'").unwrap_err().offset,
        Some(14)
    );
    assert_eq!(filter("value.a[x] = 1").unwrap_err().offset, Some(0));
    assert_eq!(filter("value.a[1 = 1").unwrap_err().offset, Some(0));
    assert_eq!(filter("value.a[] = 1").unwrap_err().offset, Some(0));
    assert_eq!(filter("'a' IN partition").unwrap_err().offset, Some(7));
    assert_eq!(filter("1 IN").unwrap_err().offset, Some(4));
    assert!(filter("SIZE(value.a) = 1").unwrap().needs().value);
    assert!(filter("'a' in value.b").unwrap().needs().value);
}

#[test]
fn a_value_without_json_matches_only_text_conditions() {
    let message = Message {
        value: Some("plain text"),
        headers: Some("{}"),
        ..Message::default()
    };
    assert!(
        filter("value CONTAINS 'plain'")
            .unwrap()
            .matches(&message, &Evaluation::default())
            .unwrap()
    );
    assert!(
        !filter("value.a = 1")
            .unwrap()
            .matches(&message, &Evaluation::default())
            .unwrap()
    );
    assert!(
        !filter("'a' IN value")
            .unwrap()
            .matches(&message, &Evaluation::default())
            .unwrap()
    );
    assert!(
        !filter("SIZE(value) = 0")
            .unwrap()
            .matches(&message, &Evaluation::default())
            .unwrap()
    );
    assert!(
        !filter("key CONTAINS 'a'")
            .unwrap()
            .matches(&message, &Evaluation::default())
            .unwrap()
    );
    assert!(
        filter("value LIKE 'plain%'")
            .unwrap()
            .matches(&message, &Evaluation::default())
            .unwrap()
    );
    assert!(
        filter("value IS MISSING")
            .unwrap()
            .matches(&message, &Evaluation::default())
            .unwrap()
    );
}

#[test]
fn text_operators_read_a_text_field() {
    let json = r#"{"email": "Ana@X.com", "code": "100%", "n": 5, "tags": ["red", "blue"]}"#;
    assert!(check("value.email CONTAINS 'ana@'", json));
    assert!(check(r"value.email MATCHES '@X\\.com$'", json));
    assert!(check("value.email LIKE 'Ana@%'", json));
    assert!(
        !check("value.email LIKE 'ana@%'", json),
        "LIKE keeps the case"
    );
    assert!(check("value.email ILIKE 'ana@%.COM'", json));
    assert!(check("value.email LIKE '___@X.com'", json));
    assert!(!check("value.email LIKE '__@X.com'", json));
    assert!(check("value.email NOT LIKE '%.org'", json));
    assert!(check(r"value.code LIKE '100\\%'", json));
    assert!(!check(r"value.code LIKE '10\\%'", json));
    assert!(check("value.tags[*] LIKE 'bl%'", json));
    assert!(!check("value.n LIKE '5'", json), "a number is not a text");
    assert!(!check("value.missing CONTAINS 'a'", json));
    assert!(check("LOWER(value.email) = 'ana@x.com'", json));
    assert!(check("schema LIKE 'value %'", json));
}

#[test]
fn is_null_also_finds_an_absent_field_and_is_missing_only_an_absent_field() {
    let json = r#"{"note": null, "name": "Ana"}"#;
    assert!(check("value.note IS NULL", json));
    assert!(check("value.missing IS NULL", json));
    assert!(!check("value.name IS NULL", json));
    assert!(check("value.name IS NOT NULL", json));
    assert!(check("value.missing IS MISSING", json));
    assert!(!check("value.note IS MISSING", json));
    assert!(check("value.note IS NOT MISSING", json));
    assert!(check("key IS NOT NULL", json));
}

#[test]
fn in_lists_and_between_compare_with_each_value() {
    let json = r#"{"status": "paid", "total": 15, "items": [{"n": 0}, {"n": 10}]}"#;
    assert!(check("value.status IN ('new', 'paid')", json));
    assert!(!check("value.status IN ('new')", json));
    assert!(check("value.status NOT IN ('new', 'lost')", json));
    assert!(check("value.total IN (1, 15, 'x')", json));
    assert!(check("value.total BETWEEN 10 AND 20", json));
    assert!(check("value.total BETWEEN 15 AND 15", json));
    assert!(!check("value.total BETWEEN 16 AND 20", json));
    assert!(check("value.total NOT BETWEEN 16 AND 20", json));
    assert!(
        !check("value.items[*].n BETWEEN 1 AND 5", json),
        "one item must be in the range"
    );
    assert!(check(
        "value.total BETWEEN 10 AND 20 AND value.status = 'paid'",
        json
    ));
}

#[test]
fn in_lists_convert_timestamp_text_on_either_side_of_each_comparison() {
    for (condition, expected) in [
        ("'2026-01-02' IN (timestamp)", true),
        ("'2026-01-02' NOT IN (timestamp)", false),
        ("'2026-01-03' IN (timestamp)", false),
        ("'2026-01-02' IN ('other', timestamp)", true),
        ("timestamp IN ('2026-01-01', '2026-01-02')", true),
    ] {
        assert_eq!(check(condition, "{}"), expected, "{condition}");
    }
    let message = Message::default();
    assert!(
        filter("'2026-01-02' IN (timestamp, '2026-01-02')")
            .unwrap()
            .matches(&message, &Evaluation::default())
            .unwrap()
    );
}

#[test]
fn in_lists_refuse_invalid_left_operands_before_evaluation() {
    for (condition, message) in [
        ("'never' IN (timestamp)", text::KAFKA_BAD_TIME),
        ("'text' IN (offset)", text::KAFKA_NEEDS_NUMBER),
        ("true IN (partition)", text::KAFKA_NEEDS_NUMBER),
    ] {
        let error = filter(condition).unwrap_err();
        assert_eq!(error.offset, Some(0), "{condition}");
        assert_eq!(error.message, message, "{condition}");
    }
}

#[test]
fn a_field_compares_with_another_field_on_either_side() {
    let json = r#"{"paid": 15, "total": 20, "a": {"x": [1]}, "b": {"x": [1]}, "c": [2]}"#;
    assert!(check("value.paid < value.total", json));
    assert!(check("20 = value.total", json));
    assert!(check("value.a = value.b", json), "objects compare whole");
    assert!(check("value.a.x != value.c", json));
    assert!(!check("value.a < value.b", json), "objects have no order");
}

#[test]
fn arithmetic_and_functions_give_values() {
    let json = r#"{"price": 2.5, "qty": 4, "zero": 0, "id": "17", "big": 9007199254740993,
        "name": "Ana", "nick": null, "ok": "TRUE", "list": [1, 2]}"#;
    assert!(check("value.price * value.qty = 10", json));
    assert!(
        check("value.qty + value.qty * 2 = 12", json),
        "* comes first"
    );
    assert!(check("(value.qty + value.qty) * 2 = 16", json));
    assert!(check("(value.qty + 1) > 4", json));
    assert!(check("value.qty / 8 = 0.5", json));
    assert!(check("value.qty % 3 = 1", json));
    assert!(check("value.qty - 5 = -1", json));
    assert!(!check("value.qty / value.zero = 0", json), "no value");
    assert!(check("value.qty / value.zero IS NULL", json));
    assert!(check("value.big + 0 = 9007199254740993", json));
    assert!(!check("value.big = 9007199254740992", json));
    assert!(check("CAST(value.id AS NUMBER) = 17", json));
    assert!(check("CAST(value.qty AS TEXT) = '4'", json));
    assert!(check("CAST(value.ok AS BOOLEAN) = true", json));
    assert!(check("CAST(value.name AS NUMBER) IS MISSING", json));
    assert!(check("CAST(value.nick AS NUMBER) IS NOT MISSING", json));
    assert!(check(
        "COALESCE(value.nick, value.missing, value.name) = 'Ana'",
        json
    ));
    assert!(check("UPPER(value.name) = 'ANA'", json));
    assert!(check("LENGTH(value.name) = 3", json));
    assert!(check("TYPEOF(value.list) = 'array'", json));
    assert!(check("TYPEOF(value.missing) IS NULL", json));
    assert!(check("value.name || '-' || value.qty = 'Ana-4'", json));
    assert!(check("value.list[*] * 10 = 20", json));
}

#[test]
fn any_and_every_check_one_item_with_all_its_conditions() {
    let json = r#"{"items": [{"sku": "a", "qty": 1}, {"sku": "b", "qty": 5}], "empty": [],
        "orders": [{"tags": ["x"]}, {"tags": ["vip"]}], "name": "Ana"}"#;
    assert!(check(
        "value.items[*].sku = 'a' AND value.items[*].qty > 2",
        json
    ));
    assert!(!check(
        "ANY i IN value.items SATISFIES i.sku = 'a' AND i.qty > 2 END",
        json
    ));
    assert!(check(
        "ANY i IN value.items SATISFIES i.sku = 'b' AND i.qty > 2 END",
        json
    ));
    assert!(check(
        "EVERY i IN value.items SATISFIES i.qty >= 1 END",
        json
    ));
    assert!(!check(
        "EVERY i IN value.items SATISFIES i.qty > 1 END",
        json
    ));
    assert!(check("EVERY i IN value.empty SATISFIES i = 1 END", json));
    assert!(!check("ANY i IN value.empty SATISFIES i = 1 END", json));
    assert!(!check("EVERY i IN value.name SATISFIES i = 1 END", json));
    assert!(!check("EVERY i IN value.missing SATISFIES i = 1 END", json));
    assert!(check(
        "ANY o IN value.orders SATISFIES ANY t IN o.tags SATISFIES t = 'vip' END END",
        json
    ));
    assert!(check(
        "ANY i IN value.items SATISFIES i.sku = 'b' END AND value.name = 'Ana'",
        json
    ));
}

#[test]
fn message_columns_and_fields_of_the_key_and_headers_filter() {
    let json = "{}";
    assert!(check("partition = 3 AND offset >= 42", json));
    assert!(check(
        "timestamp >= '2026-01-02' AND timestamp < '2026-01-02T00:00:01Z'",
        json
    ));
    assert!(check(
        "timestamp BETWEEN '2026-01-01' AND '2026-01-03'",
        json
    ));
    assert!(check("headers.source = 'web'", json));
    assert!(check("headers.tag[1] = 'b'", json));
    assert!(check("headers.missing IS MISSING", json));
    assert!(check("key > 'A' AND key != 'x'", json));
    let key: Json = serde_json::from_str(r#"{"id": 9}"#).unwrap();
    let message = Message {
        key: Some(r#"{"id": 9}"#),
        key_json: Some(&key),
        ..Message::default()
    };
    assert!(
        filter("key.id = 9")
            .unwrap()
            .matches(&message, &Evaluation::default())
            .unwrap()
    );
    assert!(filter("key.id = 9").unwrap().needs().key);
    let needs = filter("key = 'a'").unwrap().needs();
    assert!(!needs.key && needs.key_text);
    assert!(!filter("value CONTAINS 'a'").unwrap().needs().value);
}

#[test]
fn a_text_condition_on_the_headers_needs_their_json() {
    // The text of the headers comes from their JSON, so the read builds it.
    assert!(filter("headers CONTAINS 'web'").unwrap().needs().headers);
    assert!(filter("headers MATCHES 'web'").unwrap().needs().headers);
    let needs = filter("headers CONTAINS 'web'").unwrap().needs();
    assert!(!needs.key && !needs.value);
    assert!(!filter("key CONTAINS 'Order'").unwrap().needs().headers);
    assert!(!filter("value CONTAINS 'Ana'").unwrap().needs().headers);
    // The text of the key and of the value is read by a text condition only.
    let needs = filter("key CONTAINS 'Order'").unwrap().needs();
    assert!(needs.key_text && !needs.key && !needs.value_text);
    let needs = filter("value MATCHES 'Ana'").unwrap().needs();
    assert!(needs.value_text && !needs.value && !needs.key_text);
    let needs = filter("value.total > 1 AND key.id = 2").unwrap().needs();
    assert!(needs.key && needs.value);
    assert!(!needs.key_text && !needs.value_text);
}

#[test]
fn a_quoted_name_holds_spaces_dots_and_brackets() {
    let json = r#"{"order id": {"a.b": 1, "x[0]": 2, "say \"hi\"": 3}}"#;
    assert!(check(r#"value."order id"."a.b" = 1"#, json));
    assert!(check(r#"value."order id"."x[0]" = 2"#, json));
    assert!(check(r#"value."order id"."say ""hi""" = 3"#, json));
    assert!(filter(r#"value."order id" = "order id""#).is_ok());
}

#[test]
fn new_errors_give_the_position() {
    assert_eq!(filter("timestamp > 'never'").unwrap_err().offset, Some(12));
    assert_eq!(filter("value.a IS EMPTY").unwrap_err().offset, Some(11));
    assert_eq!(
        filter("value.a BETWEEN 1 OR 2").unwrap_err().offset,
        Some(18)
    );
    assert_eq!(filter(r"value.a LIKE 'a\\'").unwrap_err().offset, Some(13));
    assert_eq!(filter("value.a IN (1, 2").unwrap_err().offset, Some(16));
    assert_eq!(
        filter("CAST(value.a AS DATE) = 1").unwrap_err().offset,
        Some(16)
    );
    assert_eq!(
        filter("LOWER(value.a, 'b') = 1").unwrap_err().offset,
        Some(0)
    );
    assert_eq!(filter("COALESCE() = 1").unwrap_err().offset, Some(0));
    assert_eq!(filter("count(value.a) = 1").unwrap_err().offset, Some(0));
    assert_eq!(
        filter("LENGTH(value.a) LIKE 'x'").unwrap_err().offset,
        Some(16)
    );
    assert_eq!(
        filter("ANY value IN value.a SATISFIES 1 = 1 END")
            .unwrap_err()
            .offset,
        Some(4)
    );
    assert_eq!(
        filter("ANY i IN value.a SATISFIES ANY i IN i.b SATISFIES 1 = 1 END END")
            .unwrap_err()
            .offset,
        Some(31)
    );
    assert_eq!(filter("ANY i value.a").unwrap_err().offset, Some(6));
    assert_eq!(
        filter("ANY i IN value.a SATISFIES i = 1")
            .unwrap_err()
            .offset,
        Some(32)
    );
    assert_eq!(
        filter("ANY i IN offset SATISFIES i = 1 END")
            .unwrap_err()
            .offset,
        Some(9)
    );
    assert_eq!(filter("i.a = 1").unwrap_err().offset, Some(0));
    assert!(tokenize(r#"value."a = 1"#).is_err());
}

#[test]
fn cartesian_filters_stop_at_the_first_matching_pair_without_collecting_values() {
    let json = serde_json::json!({"items": vec![1; 10_000]});
    let message = Message {
        json: Some(&json),
        ..Message::default()
    };
    let evaluation = Evaluation::new(tokio_util::sync::CancellationToken::new(), 64);
    for condition in [
        "value.items[*] + value.items[*] = 2",
        "value.items[*] + value.items[*] BETWEEN 2 AND 3",
        "value.items[*] + value.items[*] IS NOT MISSING",
        "ANY i IN value.items SATISFIES i + value.items[*] = 2 END",
    ] {
        assert!(
            filter(condition)
                .unwrap()
                .matches(&message, &evaluation)
                .unwrap(),
            "{condition}"
        );
        assert_eq!(evaluation.used(), 0);
    }
}

#[test]
fn lazy_coalesce_keeps_all_non_null_values_of_the_first_present_argument() {
    let json = r#"{"a":[null,1,2],"b":[3],"lists":[[1],42]}"#;
    assert!(check("COALESCE(value.a[*], value.b[*]) = 2", json));
    assert!(!check("COALESCE(value.a[*], value.b[*]) = 3", json));
    assert!(!check("ANY i IN value.lists[*] SATISFIES i = 1 END", json));
    assert!(!check(
        "EVERY i IN value.lists[*] SATISFIES i = 1 END",
        json
    ));
    assert!(check("LOWER('ΟΣ') = 'ος'", json));
    assert!(check("'ΟΣ' CONTAINS 'ος'", json));
}

#[test]
fn intermediate_text_buffers_refuse_the_limit_and_release_their_reservations() {
    let json = serde_json::json!({
        "s": "a".repeat(64),
        "obj": {"s": "b".repeat(64)},
        "list": ["a".repeat(32), "b".repeat(32)],
    });
    let message = Message {
        json: Some(&json),
        ..Message::default()
    };
    let evaluation = Evaluation::new(tokio_util::sync::CancellationToken::new(), 16);
    for condition in [
        "value.s || value.s = 'a'",
        "LOWER(value.s) = 'a'",
        "value.s CONTAINS 'a'",
        "CAST(value.obj AS TEXT) = 'a'",
        "LOWER(value.s || 'x') = 'a'",
        "REPLACE(value.s, 'a', 'bb') = 'a'",
        "REGEXP_REPLACE(value.s, 'a', 'bb', 'g') = 'a'",
        "CONCAT(value.s, 'x') = 'a'",
        "LEFT(value.s, 40) = 'a'",
        "ARRAY_TO_STRING(value.list, ',') = 'a'",
        "ARRAY_TO_STRING(value.list[*], ',') = 'a'",
        "KEYS(value.obj) = 'a'",
    ] {
        let error = filter(condition)
            .unwrap()
            .matches(&message, &evaluation)
            .unwrap_err();
        assert!(
            error.message.contains("temporary memory limit"),
            "{condition}: {error:?}"
        );
        assert_eq!(evaluation.used(), 0, "{condition}");
    }
    assert!(
        filter("value.s = value.s")
            .unwrap()
            .matches(&message, &evaluation)
            .unwrap()
    );
}

#[tokio::test(flavor = "current_thread")]
async fn cancellation_stops_a_cartesian_expression_that_produces_no_values() {
    use std::time::Duration;
    let stop = tokio_util::sync::CancellationToken::new();
    let evaluation = Evaluation::new(stop.clone(), 64);
    let (started, ready) = tokio::sync::oneshot::channel();
    let worker = tokio::task::spawn_blocking(move || {
        let json = serde_json::json!({"items": vec![0; 10_000]});
        let message = Message {
            json: Some(&json),
            ..Message::default()
        };
        let condition = filter("value.items[*] / value.items[*] = 1").unwrap();
        started.send(()).unwrap();
        let result = condition.matches(&message, &evaluation);
        assert_eq!(evaluation.used(), 0);
        result
    });
    ready.await.unwrap();
    tokio::time::sleep(Duration::from_millis(10)).await;
    stop.cancel();
    let error = tokio::time::timeout(Duration::from_secs(2), worker)
        .await
        .unwrap()
        .unwrap()
        .unwrap_err();
    assert!(error.message.contains("canceled"));
}

#[test]
fn words_with_signs_and_texts_in_double_quotes_keep_their_meaning() {
    let json = r#"{"order-id": 5, "n": -5}"#;
    assert!(check("value.order-id = 5", json));
    assert!(check("value.n = -5", json));
    assert!(check(r#"key = "Order-17""#, json));
}
