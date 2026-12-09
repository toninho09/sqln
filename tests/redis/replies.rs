//! The replies, errors, passwords, and read-only rule of a Redis server.

use super::*;

#[test]
fn redis_command_history_keeps_actual_arguments_and_internal_cleanup() {
    for uri in uris() {
        let mut h = Harness::open(&uri, Settings::default());
        h.manager
            .set_console_history(h.console, 1, "cache".to_owned());
        let run = h.run_ok(&[r#"ECHO "\xff\x00quoted\"value""#]);
        let commands = run.commands.join("\n");
        assert!(commands.contains("CLIENT ID"), "{commands}");
        assert!(
            commands.contains(r#""ECHO" "\xff\x00quoted\"value""#),
            "{commands}"
        );
        assert!(commands.contains("UNWATCH"));
        let commands = h.run_ok(&["PING"]).commands.join("\n");
        assert!(commands.matches("\"PING\"").count() >= 2, "{commands}");
    }
}

#[test]
fn each_type_reaches_the_grid_by_its_shape() {
    for uri in uris() {
        let mut h = open(&uri);
        h.run_ok(&[
            "DEL shape:s shape:l shape:h shape:z",
            r#"SET shape:s "a b""#,
            "RPUSH shape:l x y",
            "HSET shape:h f1 v1",
            "ZADD shape:z 1.5 m",
        ]);

        let run = h.run_ok(&["SET shape:s2 v"]);
        assert!(run.columns.is_empty(), "OK has no grid: {run:?}");

        let run = h.run_ok(&["GET shape:s"]);
        assert_eq!(run.columns, [["value"]]);
        assert_eq!(run.grid(), [["a b"]]);

        let run = h.run_ok(&["GET shape:none"]);
        assert_eq!(run.rows[0].get(0).unwrap(), Value::Null);

        let run = h.run_ok(&["LRANGE shape:l 0 -1"]);
        assert_eq!(run.grid(), [["x"], ["y"]]);

        let run = h.run_ok(&["HGETALL shape:h"]);
        assert_eq!(run.columns, [["field", "value"]]);
        assert_eq!(run.grid(), [["f1", "v1"]]);

        let run = h.run_ok(&["ZSCORE shape:z m"]);
        assert_eq!(run.rows[0].get(0).unwrap(), Value::Number("1.5"));

        let run = h.run_ok(&["LLEN shape:l"]);
        assert_eq!(run.rows[0].get(0).unwrap(), Value::Number("2"));
    }
}

#[test]
fn a_large_collection_reads_in_parts_until_the_grid_limit() {
    for uri in uris() {
        let settings = Settings {
            row_cap: 1_500,
            ..Settings::default()
        };
        let mut h = Harness::open(&uri, settings);
        h.manager
            .set_console_history(h.console, 1, "cache".to_owned());
        h.run_ok(&["DEL part:h part:s part:l part:z"]);
        let fields: Vec<String> = (0..2_500).map(|n| format!("f{n} v{n}")).collect();
        let members: Vec<String> = (0..2_500).map(|n| format!("m{n}")).collect();
        let scored: Vec<String> = (0..2_500).map(|n| format!("{n} m{n}")).collect();
        h.run_ok(&[
            &format!("HSET part:h {}", fields.join(" ")),
            &format!("SADD part:s {}", members.join(" ")),
            &format!("RPUSH part:l {}", members.join(" ")),
            &format!("ZADD part:z {}", scored.join(" ")),
        ]);

        let run = h.run_ok(&["HGETALL part:h"]);
        assert_eq!(run.columns, [["field", "value"]]);
        assert_eq!(run.rows.len(), 1_500);
        assert!(
            run.commands.join("\n").contains("\"HSCAN\""),
            "{:?}",
            run.commands
        );

        let run = h.run_ok(&["SMEMBERS part:s"]);
        assert_eq!(run.rows.len(), 1_500);
        assert!(run.commands.join("\n").contains("\"SSCAN\""));

        // A negative index counts from the end, and each part has its place.
        let run = h.run_ok(&["LRANGE part:l -1200 -1"]);
        assert_eq!(run.rows.len(), 1_200);
        assert_eq!(run.grid()[0], ["m1300"]);
        assert_eq!(run.grid()[1_199], ["m2499"]);

        let run = h.run_ok(&["LRANGE part:l 0 -1"]);
        assert_eq!(run.rows.len(), 1_500);
        assert_eq!(run.grid()[1_000], ["m1000"]);

        let run = h.run_ok(&["ZRANGE part:z 998 1001"]);
        assert_eq!(run.grid(), [["m998"], ["m999"], ["m1000"], ["m1001"]]);

        // A stop before the first item gives an empty range, as in Redis. A start at
        // the limit of the type counts from the first item.
        let run = h.run_ok(&["LRANGE part:l 0 -3000"]);
        assert_eq!(run.columns, [["value"]]);
        assert!(run.rows.is_empty());
        let run = h.run_ok(&["ZRANGE part:z -5000 -3000"]);
        assert!(run.rows.is_empty());
        let run = h.run_ok(&["LRANGE part:l -9223372036854775808 1"]);
        assert_eq!(run.grid(), [["m0"], ["m1"]]);

        let run = h.run_ok(&["LRANGE part:l 5 2"]);
        assert_eq!(run.columns, [["value"]]);
        assert!(run.rows.is_empty());
        h.run_ok(&["DEL part:h part:s part:l part:z"]);
    }
}

#[test]
fn a_server_error_has_its_code() {
    for uri in uris() {
        let run = open(&uri).run(&["NOSUCHCOMMAND a"]);
        assert_eq!(run.end, Some(ExecutionEnd::Failed));
        assert!(run.error().starts_with("ERR unknown command"), "{run:?}");
    }
}

#[test]
fn a_wrong_or_missing_password_asks_for_a_password() {
    for uri in uris() {
        let wrong = uri.replace(":spike@", ":wrong@");
        let error = try_connect(&wrong).err().unwrap();
        assert!(error.password_refused, "{error:?}");
        assert!(!error.message.contains("wrong"), "{error:?}");

        let missing = uri.replace(":spike@", "");
        let error = try_connect(&missing).err().unwrap();
        assert!(error.password_refused, "{error:?}");
    }
}

#[test]
fn a_server_without_a_password_connects() {
    let Ok(uri) = std::env::var("SQLN_TEST_REDIS_OPEN") else {
        println!("skipped: SQLN_TEST_REDIS_OPEN is not set");
        return;
    };
    let run = open(&uri).run_ok(&["PING"]);
    assert_eq!(run.grid(), [["PONG"]]);
}

#[test]
fn a_network_failure_is_not_a_password_refusal() {
    let error = try_connect("redis://127.0.0.1:1/0").err().unwrap();
    assert!(!error.password_refused, "{error:?}");
}

#[test]
fn read_only_runs_only_what_the_server_marks_as_a_read() {
    for uri in uris() {
        open(&uri).run_ok(&["SET ro:k v"]);
        let settings = Settings {
            read_only: true,
            ..Settings::default()
        };
        let mut h = Harness::open(&uri, settings);
        assert_eq!(h.run_ok(&["GET ro:k"]).grid(), [["v"]]);
        for command in [
            "SET ro:k w",
            "DEL ro:k",
            "FLUSHDB",
            "MULTI",
            "EVAL \"return 1\" 0",
            "NOSUCHCOMMAND",
        ] {
            let run = h.run(&[command]);
            assert_eq!(run.end, Some(ExecutionEnd::Failed), "{command}");
            assert!(run.error().contains("read only"), "{command}: {run:?}");
        }
        assert_eq!(page(&mut h, "ro:k", 0, 2).grid(), [["v"]]);
    }
}
