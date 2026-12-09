//! The text, replies, form, and saved settings of Redis, without a server.

use super::*;

fn words(line: &str) -> Vec<String> {
    let found = split_words(line).unwrap();
    let text = |word: Vec<u8>| String::from_utf8(word).unwrap();
    found.into_iter().map(text).collect()
}

#[test]
fn continuous_commands_are_known_by_their_words() {
    use sqln::sql::is_continuous;
    for command in [
        "SUBSCRIBE a",
        "psubscribe a*",
        "SSUBSCRIBE a",
        "MONITOR",
        "SYNC",
        "PSYNC ? -1",
        "XREAD BLOCK 0 STREAMS k $",
        "xread count 5 block 100 streams k 0",
        "XREADGROUP GROUP g c BLOCK 0 STREAMS k >",
        "XREADGROUP GROUP g c BLOCK 0 STREAMS a b > >",
        "# comment\nMONITOR",
    ] {
        assert!(is_continuous(command, Dialect::Redis), "{command}");
    }
    for command in [
        "XREAD STREAMS BLOCK 0",
        "XREAD COUNT 1 STREAMS k 0",
        "XREADGROUP GROUP BLOCK BLOCK STREAMS k >",
        "XREADGROUP GROUP g c BLOCK 0 STREAMS k 0",
        "XREADGROUP GROUP g c BLOCK 0 STREAMS k 1526985054069-0",
        "XREADGROUP GROUP g c BLOCK 0 STREAMS a b > 0",
        "XREADGROUP GROUP g c BLOCK 0 STREAMS k $",
        "PUBLISH c m",
        "GET SUBSCRIBE",
        "\"MONITOR\"",
    ] {
        assert!(!is_continuous(command, Dialect::Redis), "{command}");
    }
    assert!(!is_continuous("SUBSCRIBE", Dialect::Postgres));
}

#[test]
fn the_live_reader_reads_resp2_replies() {
    use sqln::connector::redis::live::{Frame, parse};
    let bulk = |text: &str| Frame::Bulk(Some(text.as_bytes().to_vec()));
    let message = b"*3\r\n$7\r\nmessage\r\n$1\r\nc\r\n$2\r\nhi\r\n+OK\r\n";
    let (frame, size) = parse(message).unwrap().unwrap();
    assert_eq!(
        frame,
        Frame::Array(Some(vec![bulk("message"), bulk("c"), bulk("hi")]))
    );
    assert_eq!(&message[size..], b"+OK\r\n");
    for end in 0..size {
        assert_eq!(
            parse(&message[..end]).unwrap(),
            None,
            "a part waits for more"
        );
    }
    assert_eq!(parse(b":-3\r\n").unwrap().unwrap().0, Frame::Int(-3));
    assert_eq!(parse(b"$-1\r\n").unwrap().unwrap().0, Frame::Bulk(None));
    assert_eq!(
        parse(b"-ERR no\r\n").unwrap().unwrap().0,
        Frame::Error("ERR no".to_owned())
    );
    assert!(parse(b"?bad\r\n").is_err());
    assert!(parse(b"$2\r\nabc\r\n").is_err());
}

#[test]
fn the_live_reader_drops_the_rdb_file_in_small_parts() {
    use sqln::connector::redis::live::{Frame, Reader};
    use tokio::io::AsyncWriteExt;
    runtime().block_on(async {
        let (mut write, read) = tokio::io::duplex(3);
        tokio::spawn(async move {
            let data = b"\n\n$10\r\n0123456789*1\r\n$4\r\nPING\r\n";
            write.write_all(data).await.unwrap();
        });
        let mut reader = Reader::new(read);
        assert_eq!(reader.skip_rdb().await.unwrap(), 10);
        let (frame, size) = reader.frame().await.unwrap();
        assert_eq!(
            frame,
            Frame::Array(Some(vec![Frame::Bulk(Some(b"PING".to_vec()))]))
        );
        assert_eq!(size, 14);
        let error = reader.frame().await.unwrap_err();
        assert!(error.message.contains("closed"), "{error:?}");
    });
}

#[test]
fn a_monitor_line_fills_its_columns() {
    use sqln::connector::redis::live::monitor_row;
    let row = texts(&monitor_row(
        r#"1700000000.123456 [0 127.0.0.1:5000] "SET" "k" "v""#,
    ));
    assert_eq!(
        row,
        [
            "1700000000.123456",
            "0",
            "127.0.0.1:5000",
            r#""SET" "k" "v""#
        ]
    );
    let row = texts(&monitor_row(r#"1700000000.1 [3 lua] "GET" "k""#));
    assert_eq!(row, ["1700000000.1", "3", "lua", r#""GET" "k""#]);
    let row = texts(&monitor_row("unknown text"));
    assert_eq!(row, ["NULL", "NULL", "NULL", "unknown text"]);
}

#[test]
fn a_line_splits_as_in_redis_cli() {
    assert_eq!(words("  GET   a "), ["GET", "a"]);
    assert_eq!(words(r#"SET a "b c""#), ["SET", "a", "b c"]);
    assert_eq!(words("SET a 'b c'"), ["SET", "a", "b c"]);
    assert_eq!(words(r#"SET a "x\ny\t\"z\"""#), ["SET", "a", "x\ny\t\"z\""]);
    assert_eq!(words(r"SET a 'it\'s'"), ["SET", "a", "it's"]);
    assert_eq!(words(r"SET a 'x\ny'"), ["SET", "a", r"x\ny"]);
    assert_eq!(words(r#"SET user#1 pre"b c""#), ["SET", "user#1", "preb c"]);
    assert_eq!(words(r#"SET a """#), ["SET", "a", ""]);
    assert_eq!(words("SET a é"), ["SET", "a", "é"]);
}

#[test]
fn a_hex_escape_gives_raw_bytes() {
    let found = split_words(r#"SET a "\xff\x00z""#).unwrap();
    assert_eq!(found[2], [0xff, 0, b'z']);
}

#[test]
fn a_quote_that_does_not_close_has_a_position() {
    let error = split_words(r#"SET a "b"#).unwrap_err();
    assert_eq!(error.offset, Some(6));
    let error = split_words(r#"SET a "b"c"#).unwrap_err();
    assert_eq!(error.offset, Some(6));
}

#[test]
fn a_key_page_keeps_any_name() {
    for name in [
        "plain",
        "with space",
        r#"quo"te"#,
        r"back\slash",
        "line\nbreak",
        "é",
    ] {
        let relation = RelationRef {
            schema: "3".to_owned(),
            relation: name.to_owned(),
        };
        let line = value_page(&relation, 20, 11);
        assert_eq!(
            words(&line),
            ["SQLN.VALUE", "3", name, "20", "11"],
            "{line}"
        );
    }
}

fn bulk(text: &str) -> Reply {
    Reply::BulkString(text.as_bytes().to_vec())
}

#[test]
fn each_reply_shape_has_its_grid() {
    assert!(reply_grid(&Reply::Okay).is_none());

    let (columns, rows) = reply_grid(&bulk("v")).unwrap();
    assert_eq!(columns, ["value"]);
    assert_eq!(texts(&rows[0]), ["v"]);

    let (_, rows) = reply_grid(&Reply::Nil).unwrap();
    assert_eq!(rows[0].get(0).unwrap(), Value::Null);

    let (_, rows) = reply_grid(&Reply::Int(7)).unwrap();
    assert_eq!(rows[0].get(0).unwrap(), Value::Number("7"));

    let (_, rows) = reply_grid(&Reply::BulkString(vec![0xff])).unwrap();
    assert_eq!(rows[0].get(0).unwrap(), Value::binary(&[0xff]));

    let (columns, rows) = reply_grid(&Reply::Array(vec![bulk("a"), bulk("b")])).unwrap();
    assert_eq!(columns, ["value"]);
    assert_eq!(rows.len(), 2);

    let (columns, rows) = reply_grid(&Reply::Map(vec![(bulk("f"), bulk("v"))])).unwrap();
    assert_eq!(columns, ["field", "value"]);
    assert_eq!(texts(&rows[0]), ["f", "v"]);
}

#[test]
fn a_nested_value_is_text() {
    let nested = Reply::Array(vec![Reply::Array(vec![bulk("a"), Reply::Int(1)])]);
    let (_, rows) = reply_grid(&nested).unwrap();
    assert_eq!(texts(&rows[0]), ["[a, 1]"]);

    let nested = Reply::Array(vec![Reply::Map(vec![(bulk("k"), Reply::Nil)])]);
    let (_, rows) = reply_grid(&nested).unwrap();
    assert_eq!(texts(&rows[0]), ["{k: nil}"]);
}

#[test]
fn the_keyspace_text_gives_the_databases() {
    let info =
        "# Keyspace\r\ndb0:keys=3,expires=0,avg_ttl=0\r\ndb12:keys=1,expires=0,avg_ttl=0\r\n";
    assert_eq!(keyspace_databases(info), [0, 12]);
    assert!(keyspace_databases("# Keyspace\r\n").is_empty());
}

#[test]
fn each_line_is_one_command() {
    let text = "GET a\n\n# a note\n  SET b \"c d\"\nDEL x;y\nSET a --b\n";
    let found: Vec<&str> = split(text, Dialect::Redis)
        .iter()
        .map(|statement| &text[statement.start..statement.end])
        .collect();
    assert_eq!(found, ["GET a", "SET b \"c d\"", "DEL x;y", "SET a --b"]);
}

#[test]
fn an_open_quote_ends_with_its_line() {
    let text = "SET a \"b\nGET c\n";
    assert_eq!(split(text, Dialect::Redis).len(), 2);
}

#[test]
fn a_hash_starts_a_comment_only_at_the_start_of_a_line() {
    let text = "SET user#1 #2\n";
    let found = split(text, Dialect::Redis);
    assert_eq!(found[0].text(text), "SET user#1 #2");
}

fn labels(text: &str) -> Vec<String> {
    suggest(text, text.len(), Dialect::Redis, None)
        .items
        .into_iter()
        .map(|item| item.label)
        .collect()
}

#[test]
fn the_list_holds_commands_at_the_start_of_a_line() {
    assert!(labels("GE").contains(&"GET".to_owned()));
    assert!(labels("ge").contains(&"get".to_owned()));
    assert!(labels("GET a\nHGETA").contains(&"HGETALL".to_owned()));
    assert!(labels("WHE").is_empty(), "SQL words stay out");
}

#[test]
fn the_arguments_have_no_list() {
    assert!(labels("GET ").is_empty());
    assert!(labels("GET ke").is_empty());
    assert!(labels("# GE").is_empty());
}

fn form() -> ConnectionForm {
    let mut form = ConnectionForm::new();
    form.kind = SourceKind::Redis;
    form.focus_on(Field::Name);
    form.on_paste("cache");
    form.focus_on(Field::Host);
    form.on_paste("127.0.0.1");
    form
}

#[test]
fn the_form_needs_no_user() {
    let definition = form().definition().unwrap();
    let Source::Network(target) = &definition.source else {
        panic!("not a network source");
    };
    assert_eq!(target.engine, Engine::Redis);
    assert_eq!(target.user, "");
    assert_eq!(
        definition.summary(),
        "Redis/Valkey 127.0.0.1:6379 · auto TLS"
    );
}

#[test]
fn the_form_refuses_a_database_name() {
    let mut form = form();
    form.focus_on(Field::Database);
    form.on_paste("sales");
    let error = form.definition().unwrap_err();
    assert!(error.message.contains("must be a number"), "{error:?}");
    assert_eq!(error.field, Field::Database);
}

#[test]
fn the_form_reads_a_saved_definition() {
    let definition = form().definition().unwrap();
    let form = ConnectionForm::editing(1, &definition, false);
    assert_eq!(form.kind, SourceKind::Redis);
    assert_eq!(form.definition().unwrap(), definition);
}

#[test]
fn a_saved_connection_keeps_its_kind_without_a_user() {
    let definition = form().definition().unwrap();
    let entry = to_entry("one", &definition);
    assert_eq!(entry.kind, SourceKind::Redis);
    assert_eq!(entry.username, None);
    let json = serde_json::to_string(&entry).unwrap();
    assert!(json.contains(r#""kind":"redis""#), "{json}");

    let mut read = to_definition(&entry, "/base".into());
    read.base = None;
    assert_eq!(read, definition);
}

#[cfg(unix)]
#[tokio::test]
async fn a_socket_refuses_tls() {
    let target = parse_uri("rediss:///0?socket=/tmp/sqln-none.sock").unwrap();
    let error = network_connector(target).connect().await.err().unwrap();
    assert_eq!(error.message, sqln::ui::text::REDIS_SOCKET_TLS);
}

#[cfg(unix)]
#[tokio::test]
async fn a_missing_socket_reports_an_error() {
    let path = crate::common::temp_dir!("redis-no-socket").join("none.sock");
    let target = parse_uri(&format!("redis:///0?socket={}", path.display())).unwrap();
    let error = network_connector(target).connect().await.err().unwrap();
    assert!(!error.message.is_empty());
    assert!(!error.password_refused);
}
