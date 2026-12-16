// The run of the statement of a result on another connection, and the comparison of the
// two grids: the choice of the connection, the new tab, and the diff.

use std::fs;

use crate::common::{Drive, TestApp, select_row, shift, temp_dir};
use crossterm::event::KeyCode;
use sqln::app::Options;
use sqln::navigator::RowKind;
use sqln::store::{Root, Store};
use sqln::ui::text;

const LEFT: &str = "CREATE TABLE t(id INTEGER PRIMARY KEY, v TEXT);\
    INSERT INTO t VALUES (1, 'a'), (2, 'b');";
const RIGHT: &str = "CREATE TABLE t(id INTEGER PRIMARY KEY, v TEXT);\
    INSERT INTO t VALUES (1, 'a'), (2, 'x'), (3, 'c');";

/// Opens saved SQLite connections `left` and `right`, or only `left`.
fn session(name: &str, both: bool) -> TestApp {
    masked_session(name, both, "")
}

/// Like `session`, with `mask` as the `maskColumns` of `left`.
fn masked_session(name: &str, both: bool, mask: &str) -> TestApp {
    let base = temp_dir!(name);
    let global = Root::global(base.join("global"));
    fs::create_dir_all(&global.dir).unwrap();
    let entries: Vec<String> = [("left", LEFT), ("right", RIGHT)]
        .into_iter()
        .take(if both { 2 } else { 1 })
        .map(|(id, sql)| {
            let path = base.join(format!("{id}.db"));
            rusqlite::Connection::open(&path)
                .unwrap()
                .execute_batch(sql)
                .unwrap();
            let mask = if id == "left" { mask } else { "" };
            format!(
                r#"{{"id":"{id}","name":"{id}","kind":"sqlite","file":"{}"{mask}}}"#,
                path.display()
            )
        })
        .collect();
    let config = format!(
        r#"{{"version":1,"preferences":{{}},"connections":[{}]}}"#,
        entries.join(",")
    );
    fs::write(global.config_file(), config).unwrap();
    TestApp::new(Options {
        store: Some(Store {
            global,
            project: None,
        }),
        ..Options::default()
    })
}

/// Opens a console of `left`, runs `sql`, and focuses the grid.
fn run(s: &mut TestApp, sql: &str) {
    select_row(&mut s.app, 0, &[RowKind::Connection], "left");
    s.code(KeyCode::Char('n'));
    s.code(KeyCode::Enter);
    s.prefix('k');
    s.paste(sql);
    s.press(shift(KeyCode::F(5)));
    s.pump_until(|s| !s.app.console().is_busy() && !s.app.console().results.is_empty());
    s.prefix('j');
}

#[test]
fn x_runs_the_statement_on_another_connection_and_compares_the_two_grids() {
    let mut s = session("remote-run", true);
    run(&mut s, "SELECT id, v FROM t ORDER BY id");
    s.code(KeyCode::Char('X'));
    let screen = s.screen();
    assert!(screen.contains(text::REMOTE_TITLE), "{screen}");
    assert!(screen.contains("right"), "{screen}");
    s.code(KeyCode::Enter);
    s.pump_until(|s| s.screen().contains("Key columns"));
    let console = s.app.console();
    assert!(console.results[1].remote.as_deref() == Some("right"));
    assert_eq!(console.results[1].table.rows.len(), 3);
    assert_eq!(console.active, 0, "the selected tab stays");
    s.code(KeyCode::Down);
    s.code(KeyCode::Enter);
    s.code(KeyCode::Up);
    s.code(KeyCode::Enter);
    s.pump_until(|s| s.app.console().results.iter().any(|result| result.diff));
    let diff = s.app.console().results.iter().find(|r| r.diff).unwrap();
    assert!(diff.summary.contains("1 removed"), "{}", diff.summary);
    assert!(diff.summary.contains("1 changed"), "{}", diff.summary);
    assert!(
        s.app
            .console()
            .results
            .iter()
            .any(|result| result.remote.is_some()),
        "the rows of the other connection stay"
    );
}

#[test]
fn x_explains_when_there_is_no_other_connection_or_no_single_read() {
    let mut s = session("remote-run-refusal", false);
    run(&mut s, "SELECT id, v FROM t ORDER BY id");
    s.code(KeyCode::Char('X'));
    let screen = s.screen();
    assert!(screen.contains(text::REMOTE_NO_OTHER), "{screen}");

    let mut s = session("remote-run-refusal-two", true);
    run(&mut s, "SELECT 1 AS a; SELECT 2 AS a");
    s.code(KeyCode::Char('X'));
    let screen = s.screen_at(160, 30);
    assert!(screen.contains(text::REMOTE_NEEDS_STATEMENT), "{screen}");
}

#[test]
fn x_does_not_compare_a_result_with_hidden_columns() {
    let mut s = masked_session("remote-run-masked", true, r#","maskColumns":["v"]"#);
    run(&mut s, "SELECT id, v FROM t ORDER BY id");
    s.code(KeyCode::Char('X'));
    s.code(KeyCode::Enter);
    s.pump_until(|s| s.app.console().results.len() > 1);
    let screen = s.screen_at(200, 30);
    assert!(
        screen.contains(text::REMOTE_MASKED),
        "the diff would call every hidden value equal: {screen}"
    );
    assert!(!s.app.console().results.iter().any(|result| result.diff));
}
