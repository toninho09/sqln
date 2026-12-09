//! The live commands of Redis: pub/sub, MONITOR, blocking reads, and SYNC.

use super::*;

#[test]
fn pub_sub_shows_each_message_until_stop() {
    for uri in uris() {
        for (subscribe, publish, kind, pattern) in [
            (
                "SUBSCRIBE live:a",
                "PUBLISH live:a hello",
                "message",
                "NULL",
            ),
            (
                "PSUBSCRIBE live:p*",
                "PUBLISH live:pq hello",
                "pmessage",
                "live:p*",
            ),
            (
                "SSUBSCRIBE live:s",
                "SPUBLISH live:s hello",
                "smessage",
                "NULL",
            ),
        ] {
            let mut h = open(&uri);
            let execution = h.start_live(&[subscribe]);
            let (columns, live) = h.wait_columns();
            assert_eq!(
                columns,
                ["received_at", "kind", "pattern", "channel", "message"]
            );
            assert_eq!(live, Some(Settings::default().row_cap));
            open(&uri).run_ok(&[publish]);
            let row = h.wait_row(|row| row[4] == "hello");
            assert_eq!(row[1], kind, "{subscribe}");
            assert_eq!(row[2], pattern, "{subscribe}");
            let run = h.stop_live(execution);
            assert_eq!(run.end, Some(ExecutionEnd::Stopped), "{subscribe}: {run:?}");
            assert_eq!(run.statuses, [StatementStatus::Success], "{subscribe}");
            assert_eq!(h.run_ok(&["PING"]).grid(), [["PONG"]], "the session stays");
        }
    }
}

#[test]
fn a_live_command_has_no_time_limit() {
    for uri in uris() {
        let settings = Settings {
            sql_timeout: Some(Duration::from_millis(200)),
            ..Settings::default()
        };
        let mut h = Harness::open(&uri, settings);
        let execution = h.start_live(&["SUBSCRIBE live:time"]);
        h.wait_columns();
        std::thread::sleep(Duration::from_millis(600));
        open(&uri).run_ok(&["PUBLISH live:time late"]);
        h.wait_row(|row| row[4] == "late");
        let run = h.stop_live(execution);
        assert_eq!(run.end, Some(ExecutionEnd::Stopped), "{run:?}");
    }
}

#[test]
fn monitor_shows_the_commands_of_other_clients() {
    for uri in uris() {
        let mut h = open(&uri);
        let execution = h.start_live(&["MONITOR"]);
        let (columns, _) = h.wait_columns();
        assert_eq!(columns, ["time", "database", "client", "command"]);
        open(&uri).run_ok(&["SET live:monitor v"]);
        let row = h.wait_row(|row| row[3].contains("live:monitor"));
        assert_eq!(row[3], r#""SET" "live:monitor" "v""#);
        assert_eq!(row[1], "0");
        let run = h.stop_live(execution);
        assert_eq!(run.end, Some(ExecutionEnd::Stopped), "{run:?}");
    }
}

#[test]
fn xread_block_reads_each_new_entry_until_stop() {
    for uri in uris() {
        let mut h = open(&uri);
        h.run_ok(&["DEL live:x", "XADD live:x * old 1"]);
        let execution = h.start_live(&["XREAD BLOCK 200 STREAMS live:x $"]);
        let (columns, _) = h.wait_columns();
        assert_eq!(columns, ["stream", "id", "fields"]);
        // A wait longer than BLOCK makes the read start again.
        std::thread::sleep(Duration::from_millis(500));
        open(&uri).run_ok(&["XADD live:x * f 1"]);
        let first = h.wait_row(|_| true);
        open(&uri).run_ok(&["XADD live:x * f 2"]);
        let second = h.wait_row(|_| true);
        assert_eq!(first[0], "live:x");
        assert!(
            first[2].contains('1') && second[2].contains('2'),
            "{first:?} {second:?}"
        );
        assert_ne!(first[1], second[1]);
        let run = h.stop_live(execution);
        assert_eq!(run.end, Some(ExecutionEnd::Stopped), "{run:?}");
        assert_eq!(h.run_ok(&["PING"]).grid(), [["PONG"]], "the session stays");
    }
}

#[test]
fn xreadgroup_block_keeps_reading_new_entries() {
    for uri in uris() {
        let mut h = open(&uri);
        h.run_ok(&["DEL live:g", "XGROUP CREATE live:g g $ MKSTREAM"]);
        let execution = h.start_live(&["XREADGROUP GROUP g c BLOCK 0 STREAMS live:g >"]);
        h.wait_columns();
        open(&uri).run_ok(&["XADD live:g * f 1"]);
        h.wait_row(|row| row[2].contains('1'));
        open(&uri).run_ok(&["XADD live:g * f 2"]);
        h.wait_row(|row| row[2].contains('2'));
        let run = h.stop_live(execution);
        assert_eq!(run.end, Some(ExecutionEnd::Stopped), "{run:?}");
    }
}

#[test]
fn xreadgroup_with_an_id_runs_once_and_shows_the_pending_entries() {
    for uri in uris() {
        let mut h = open(&uri);
        h.run_ok(&[
            "DEL live:gp",
            "XGROUP CREATE live:gp g $ MKSTREAM",
            "XADD live:gp * f pending",
            "XREADGROUP GROUP g c STREAMS live:gp >",
        ]);
        // The server answers an id at once, so a loop would ask it without a wait.
        let execution = h.start_live(&["XREADGROUP GROUP g c BLOCK 0 STREAMS live:gp 0"]);
        let run = h.collect(execution);
        assert_eq!(run.end, Some(ExecutionEnd::Completed), "{run:?}");
        assert!(format!("{run:?}").contains("pending"), "{run:?}");
    }
}

#[test]
fn xreadgroup_keeps_the_dollar_id_for_the_server_to_refuse() {
    for uri in uris() {
        let mut h = open(&uri);
        h.run_ok(&["DEL live:gd", "XGROUP CREATE live:gd g $ MKSTREAM"]);
        let execution = h.start_live(&["XREADGROUP GROUP g c BLOCK 0 STREAMS live:gd $"]);
        // A rewritten ID makes the loop poll the server. The run would never end.
        let run = h.collect(execution);
        assert_eq!(run.end, Some(ExecutionEnd::Failed), "{run:?}");
        assert!(run.error().contains("$ ID"), "{run:?}");
    }
}

#[test]
fn sync_shows_the_rdb_size_and_then_each_command() {
    for uri in uris() {
        for command in ["SYNC", "PSYNC ? -1"] {
            let mut h = open(&uri);
            let execution = h.start_live(&[command]);
            let (columns, _) = h.wait_columns();
            assert_eq!(columns, ["received_at", "kind", "value"]);
            let rdb = h.wait_row(|row| row[1] == "rdb");
            assert!(rdb[2].parse::<usize>().unwrap() > 0, "{rdb:?}");
            open(&uri).run_ok(&["SET live:sync v"]);
            let row = h.wait_row(|row| row[2].contains("live:sync"));
            assert_eq!(row[1], "command");
            let run = h.stop_live(execution);
            assert_eq!(run.end, Some(ExecutionEnd::Stopped), "{command}: {run:?}");
        }
    }
}

#[test]
fn read_only_accepts_pub_sub_and_refuses_other_live_commands() {
    for uri in uris() {
        let settings = Settings {
            read_only: true,
            ..Settings::default()
        };
        let mut h = Harness::open(&uri, settings);
        let execution = h.start_live(&["SUBSCRIBE live:ro"]);
        h.wait_columns();
        assert_eq!(h.stop_live(execution).end, Some(ExecutionEnd::Stopped));
        for command in [
            "MONITOR",
            "SYNC",
            "XREADGROUP GROUP g c BLOCK 0 STREAMS live:ro >",
        ] {
            let execution = h.start_live(&[command]);
            let run = h.collect(execution);
            assert!(run.error().contains("read only"), "{command}: {run:?}");
        }
    }
}

#[test]
fn a_live_command_must_be_the_last_command_of_a_console_run() {
    // The runner refuses before it asks for a session, so no server is needed.
    let mut h = open("redis://127.0.0.1:1/0");
    let execution = h.start_live(&["SUBSCRIBE c", "PING"]);
    let run = h.collect(execution);
    assert_eq!(run.end, Some(ExecutionEnd::Refused), "{run:?}");
    assert!(run.message.as_deref().unwrap().contains("last"), "{run:?}");

    for command in ["SUBSCRIBE c", "MONITOR", "XREAD BLOCK 0 STREAMS k $"] {
        let run = h.run(&[command]);
        assert_eq!(run.end, Some(ExecutionEnd::Refused), "{command}: {run:?}");
        assert!(
            run.message.as_deref().unwrap().contains("console"),
            "{run:?}"
        );
    }
}
