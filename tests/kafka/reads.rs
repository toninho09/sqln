//! The reads of a Kafka server: topics, consume, filters, times, tail, and groups.

use super::*;

#[test]
fn topics_and_partitions_show_the_cluster() {
    let Some(uri) = kafka_uri() else { return };
    let topic = unique("cluster");
    create_topic(&uri, &topic, 2);
    produce(
        &uri,
        &topic,
        &[
            Out::new(0, "a", b"1"),
            Out::new(1, "b", b"2"),
            Out::new(1, "c", b"3"),
        ],
    );
    let mut h = Harness::open(&uri);
    let run = h.run_ok("TOPICS");
    assert_eq!(
        run.columns[0],
        ["topic", "partitions", "replicas", "internal"]
    );
    let row = run.grid().into_iter().find(|row| row[0] == topic).unwrap();
    assert_eq!(row, [topic.clone(), "2".into(), "1".into(), "false".into()]);
    let run = h.run_ok(&format!("PARTITIONS {topic}"));
    let rows: Vec<Vec<String>> = run
        .grid()
        .into_iter()
        .map(|row| {
            vec![
                row[0].clone(),
                row[4].clone(),
                row[5].clone(),
                row[6].clone(),
            ]
        })
        .collect();
    assert_eq!(rows, [["0", "0", "1", "1"], ["1", "0", "2", "2"]]);
    let run = h.run("PARTITIONS sqln-no-such-topic");
    assert_eq!(run.end, Some(ExecutionEnd::Failed));
    assert!(!run.error().is_empty());
}

#[test]
fn consume_reads_to_the_end_of_each_partition_and_creates_no_group() {
    let Some(uri) = kafka_uri() else { return };
    let _groups = GROUP_LIST.lock().unwrap_or_else(|e| e.into_inner());
    let topic = unique("consume");
    create_topic(&uri, &topic, 2);
    let mut with_header = Out::new(0, "k1", b"first");
    with_header.header = Some(("source", "web"));
    let tombstone = Out {
        partition: 1,
        key: Some(b"k3"),
        value: None,
        time: None,
        header: None,
    };
    produce(
        &uri,
        &topic,
        &[with_header, Out::new(0, "k2", &[0xff, 0x00]), tombstone],
    );
    let before = group_names(&uri);
    let mut h = Harness::open(&uri);
    let run = h.run_ok(&format!("CONSUME {topic}"));
    assert_eq!(run.columns[0], MESSAGE_COLUMNS);
    let mut grid = run.grid();
    grid.sort();
    assert_eq!(grid.len(), 3);
    assert_eq!(grid[0][..2], ["0", "0"]);
    assert_eq!(grid[0][3..], ["k1", "first", r#"{"source":"web"}"#, "NULL"]);
    assert_eq!(grid[1][4], "BINARY", "bytes that are not UTF-8 stay bytes");
    assert_eq!(grid[2][3..5], ["k3", "NULL"], "a tombstone has no value");
    assert!(grid[0][2].ends_with('Z'), "the time is UTC: {}", grid[0][2]);

    assert_eq!(h.run_ok(&format!("CONSUME {topic} LIMIT 1")).rows.len(), 1);
    assert!(
        h.run_ok(&format!("CONSUME {topic} FROM latest"))
            .rows
            .is_empty()
    );
    assert_eq!(
        h.run_ok(&format!("CONSUME {topic} PARTITION 0 FROM 1"))
            .column("key"),
        ["k2"]
    );
    let run = h.run(&format!("CONSUME {topic} PARTITION 7"));
    assert_eq!(run.end, Some(ExecutionEnd::Failed));
    assert!(run.error().contains("no partition"), "{run:?}");
    let run = h.run(&format!("CONSUME {topic} FROM yesterday"));
    assert_eq!(run.end, Some(ExecutionEnd::Failed));

    let after = group_names(&uri);
    assert_eq!(after, before, "a read creates no consumer group");
    assert!(!after.iter().any(|name| name == "sqln-read"));

    let group = unique("custom-group");
    let mut h = Harness::open(&format!("{uri}?group={group}"));
    assert_eq!(h.run_ok(&format!("CONSUME {topic}")).rows.len(), 3);
    assert!(
        !group_names(&uri).contains(&group),
        "a read with its own group creates no group"
    );
}

#[test]
fn a_filter_keeps_the_matching_messages_and_reports_the_scan() {
    let Some(uri) = kafka_uri() else { return };
    let topic = unique("filter");
    create_topic(&uri, &topic, 1);
    produce(
        &uri,
        &topic,
        &[
            Out::new(
                0,
                "order-1",
                br#"{"total": 5, "customer": {"name": "Ana"}}"#,
            ),
            Out::new(
                0,
                "order-2",
                br#"{"total": 50, "customer": {"name": "Bia"}}"#,
            ),
            Out::new(
                0,
                "refund-3",
                br#"{"total": 70, "customer": {"name": "Caio"}}"#,
            ),
            Out::new(0, "order-4", b"plain text"),
        ],
    );
    let mut h = Harness::open(&uri);
    let run = h.run_ok(&format!(
        "CONSUME {topic} WHERE value.total > 10 AND key MATCHES '^order-'"
    ));
    assert_eq!(run.column("key"), ["order-2"]);
    assert!(
        run.notices
            .iter()
            .any(|notice| notice == "Scanned 4 messages; 1 matched."),
        "{:?}",
        run.notices
    );
    let run = h.run_ok(&format!(
        "CONSUME {topic} WHERE value.customer.name = 'Caio' OR value CONTAINS 'PLAIN'"
    ));
    assert_eq!(run.column("key"), ["refund-3", "order-4"]);
    let run = h.run_ok(&format!("CONSUME {topic} WHERE key = 'order-1' SCAN 2"));
    assert_eq!(run.column("key"), ["order-1"]);
    assert!(
        run.notices
            .iter()
            .any(|notice| notice.starts_with("Scanned 2 messages"))
    );
    let run = h.run(&format!("CONSUME {topic} WHERE key MATCHES '('"));
    assert_eq!(run.end, Some(ExecutionEnd::Failed));
    assert!(run.error().contains("regular expression"), "{run:?}");
}

#[test]
fn sql_conditions_read_the_key_headers_time_and_one_item_of_a_list() {
    let Some(uri) = kafka_uri() else { return };
    let topic = unique("expr");
    create_topic(&uri, &topic, 1);
    let base = 1_700_000_000_000_i64;
    let sources: [(&str, &[u8], &str); 3] = [
        (
            "{\"id\": 1}",
            br#"{"items": [{"sku": "a", "qty": 1}, {"sku": "b", "qty": 5}]}"#,
            "web",
        ),
        (
            "{\"id\": 2}",
            br#"{"items": [{"sku": "a", "qty": 3}]}"#,
            "app",
        ),
        ("{\"id\": 3}", br#"{"items": []}"#, "web"),
    ];
    let mut messages = Vec::new();
    for (index, (key, value, source)) in sources.iter().enumerate() {
        let mut message = Out::new(0, key, value);
        message.time = Some(base + 60_000 * index as i64);
        message.header = Some(("source", source));
        messages.push(message);
    }
    produce(&uri, &topic, &messages);
    let mut h = Harness::open(&uri);
    // 1700000060000 ms is 2023-11-14T22:14:20Z.
    for (filter, ids) in [
        (
            "ANY i IN value.items SATISFIES i.sku = 'a' AND i.qty > 2 END",
            &["2"][..],
        ),
        ("headers.source = 'web' AND key.id > 1", &["3"]),
        ("timestamp >= '2023-11-14T22:14:20Z'", &["2", "3"]),
        ("'2023-11-14T22:14:20Z' IN (timestamp)", &["2"]),
        ("SIZE(value.items) = 0 OR key.id IN (1)", &["1", "3"]),
    ] {
        let select = h.run_ok(&format!("SELECT key.id AS id FROM {topic} WHERE {filter}"));
        assert_eq!(select.column("id"), ids, "{filter}");
        let consume = h.run_ok(&format!("CONSUME {topic} WHERE {filter}"));
        assert_eq!(consume.grid().len(), ids.len(), "{filter}");
    }
    let run = h.run_ok(&format!(
        "SELECT key.id AS id, SIZE(value.items) * 10 AS n FROM {topic} WHERE headers.source IN ('web')"
    ));
    assert_eq!(run.column("id"), ["1", "3"]);
    assert_eq!(run.column("n"), ["20", "0"]);
}

#[test]
fn from_a_time_starts_at_the_first_message_at_that_time() {
    let Some(uri) = kafka_uri() else { return };
    let topic = unique("time");
    create_topic(&uri, &topic, 1);
    let base = 1_700_000_000_000_i64;
    let mut messages = Vec::new();
    for (index, key) in ["a", "b", "c"].iter().enumerate() {
        let mut message = Out::new(0, key, b"v");
        message.time = Some(base + 60_000 * index as i64);
        messages.push(message);
    }
    produce(&uri, &topic, &messages);
    let mut h = Harness::open(&uri);
    // 1700000060000 ms is 2023-11-14T22:14:20Z.
    let run = h.run_ok(&format!("CONSUME {topic} FROM @2023-11-14T22:14:20Z"));
    assert_eq!(run.column("key"), ["b", "c"]);
    assert_eq!(run.column("timestamp")[0], "2023-11-14T22:14:20.000Z");
    let selected = h.run_ok(&format!(
        "SELECT key FROM {topic} START AT TIMESTAMP '2023-11-14T22:14:20Z';"
    ));
    assert_eq!(selected.column("key"), run.column("key"));
    assert!(
        h.run_ok(&format!("CONSUME {topic} FROM @2030-01-01"))
            .rows
            .is_empty()
    );
}

#[test]
fn tail_shows_new_messages_until_stop_and_creates_no_group() {
    let Some(uri) = kafka_uri() else { return };
    let _groups = GROUP_LIST.lock().unwrap_or_else(|e| e.into_inner());
    let topic = unique("tail");
    create_topic(&uri, &topic, 1);
    produce(&uri, &topic, &[Out::new(0, "old", b"before")]);
    let before = group_names(&uri);
    let mut h = Harness::open(&uri);
    let execution = h.start_live(&format!("TAIL {topic} WHERE value CONTAINS 'new'"));
    assert_eq!(h.wait_columns(), MESSAGE_COLUMNS);
    std::thread::sleep(Duration::from_millis(500));
    produce(
        &uri,
        &topic,
        &[
            Out::new(0, "skip", b"other"),
            Out::new(0, "fresh", b"new one"),
        ],
    );
    let row = h.wait_row(|row| row[3] == "fresh");
    assert_eq!(row[4], "new one");
    h.manager.stop(h.console);
    let run = h.collect(execution);
    assert_eq!(run.end, Some(ExecutionEnd::Stopped), "{run:?}");
    assert_eq!(run.statuses, [StatementStatus::Success]);
    assert!(
        run.rows.iter().all(|row| texts(row)[3] != "old"),
        "TAIL starts at the end"
    );
    assert_eq!(group_names(&uri), before);
    assert_eq!(h.run_ok("TOPICS").columns.len(), 1, "the session stays");
}

#[test]
fn a_tail_outside_a_console_is_refused() {
    let Some(uri) = kafka_uri() else { return };
    let mut h = Harness::open(&uri);
    let run = h.run("TAIL anything");
    assert_eq!(run.end, Some(ExecutionEnd::Refused), "{run:?}");
}

#[test]
fn group_shows_committed_offsets_and_lag_without_joining() {
    let Some(uri) = kafka_uri() else { return };
    let _groups = GROUP_LIST.lock().unwrap_or_else(|e| e.into_inner());
    let topic = unique("lag");
    let group = unique("group");
    create_topic(&uri, &topic, 2);
    produce(
        &uri,
        &topic,
        &[
            Out::new(0, "a", b"1"),
            Out::new(0, "b", b"2"),
            Out::new(0, "c", b"3"),
            Out::new(1, "d", b"4"),
        ],
    );
    let committer: BaseConsumer = ClientConfig::new()
        .set("bootstrap.servers", bootstrap(&uri))
        .set("group.id", &group)
        .create()
        .unwrap();
    let mut offsets = TopicPartitionList::new();
    offsets
        .add_partition_offset(&topic, 0, Offset::Offset(1))
        .unwrap();
    committer.commit(&offsets, CommitMode::Sync).unwrap();
    drop(committer);
    let mut h = Harness::open(&uri);
    let run = h.run_ok(&format!("GROUP {group}"));
    assert_eq!(
        run.columns[0],
        ["topic", "partition", "committed", "end", "lag", "member"]
    );
    assert_eq!(
        run.grid(),
        [[
            topic.clone(),
            "0".into(),
            "1".into(),
            "3".into(),
            "2".into(),
            "NULL".into()
        ]]
    );
    let groups = h.run_ok("GROUPS");
    assert!(groups.column("group").contains(&group));

    let missing = unique("missing");
    let run = h.run_ok(&format!("GROUP {missing}"));
    assert!(run.rows.is_empty());
    assert!(!run.notices.is_empty());
    assert!(
        !group_names(&uri).contains(&missing),
        "a lag read creates no group"
    );
}
