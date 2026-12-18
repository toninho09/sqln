// The question before a run: a write without WHERE, and a change on production.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use crate::common::Drive as _;
use crate::common::{key, shift, temp_db};
use crossterm::event::{Event, KeyCode};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use sqln::app::{App, Options};
use sqln::clipboard::MemoryClipboard;
use sqln::connection::{Definition, Source};
use sqln::connector::sqlite::SqliteTarget;
use sqln::connector::target::parse_uri;
use sqln::form::{ConnectionForm, Field};
use sqln::sql::{Dialect, changes_state, lacks_where};
use sqln::store::config::{self, ConnectionEntry};
use sqln::ui::text;
use sqln::ui::theme::Theme;

const TITLE: &str = "Confirm the run";

struct Run {
    app: App,
    path: PathBuf,
}

impl Run {
    fn press(&mut self, code: KeyCode) {
        self.app.on_event(Event::Key(key(code)));
    }

    /// Opens a file with three rows, through a definition that `change` can edit.
    fn new(name: &str, change: impl FnOnce(&mut Definition)) -> Self {
        let path = temp_db!(name);
        rusqlite::Connection::open(&path)
            .unwrap()
            .execute_batch("CREATE TABLE t (a INT); INSERT INTO t VALUES (1), (2), (3);")
            .unwrap();
        let mut definition = Definition::sqlite(SqliteTarget::new(&path));
        change(&mut definition);
        let options = Options {
            connections: vec![definition],
            ..Options::default()
        };
        let clipboard = Rc::new(RefCell::new(MemoryClipboard::default()));
        let app = App::new(options, clipboard, Theme::plain());
        Self { app, path }
    }

    /// Opens a Redis connection to a port without a server. The question comes before
    /// the first use of the connection.
    fn redis(production: bool) -> Self {
        let target = parse_uri("redis://127.0.0.1:1").unwrap();
        let mut definition = Definition::new("cache".to_owned(), Source::Network(target));
        definition.production = production;
        let options = Options {
            connections: vec![definition],
            ..Options::default()
        };
        let clipboard = Rc::new(RefCell::new(MemoryClipboard::default()));
        let app = App::new(options, clipboard, Theme::plain());
        Self {
            app,
            path: PathBuf::new(),
        }
    }

    fn write(&mut self, sql: &str) {
        self.app.on_event(Event::Paste(sql.to_owned()));
    }

    fn idle(&mut self) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while self.app.console().is_busy() {
            self.app.drain_events();
            assert!(Instant::now() < deadline, "the run did not end");
            std::thread::sleep(Duration::from_millis(1));
        }
        self.app.drain_events();
    }

    fn run(&mut self, sql: &str) {
        self.write(sql);
        self.press(KeyCode::F(5));
        self.idle();
    }

    fn run_script(&mut self, sql: &str) {
        self.write(sql);
        self.app.on_event(Event::Key(shift(KeyCode::F(5))));
        self.idle();
    }

    fn subquery(&mut self) {
        self.app.on_event(Event::Key(crate::common::ctrl('p')));
        self.write("Run subquery");
        self.press(KeyCode::Enter);
    }

    fn rows(&self) -> i64 {
        rusqlite::Connection::open(&self.path)
            .unwrap()
            .query_row("SELECT count(*) FROM t", [], |row| row.get(0))
            .unwrap()
    }
}

#[test]
fn a_subquery_run_does_not_execute_its_outer_delete() {
    let mut run = Run::new("guard-subquery.db", |_| {});
    run.write("DELETE FROM t WHERE a IN (SELECT 1 AS picked);");
    run.app
        .console_mut()
        .editor
        .set_cursor(edtui::Index2::new(0, 32));
    run.subquery();
    assert_eq!(run.rows(), 3);
    assert!(run.screen().contains("SELECT 1 AS picked"));
    run.press(KeyCode::Right);
    run.press(KeyCode::Enter);
    run.idle();
    assert_eq!(run.rows(), 3);
    assert_eq!(run.app.console().results[0].table.columns[0], "picked");
}

#[test]
fn a_subquery_confirmation_keeps_the_production_warning() {
    let mut run = Run::new("guard-subquery-production.db", |definition| {
        definition.production = true;
    });
    run.write("SELECT (SELECT untrusted_function());");
    run.app
        .console_mut()
        .editor
        .set_cursor(edtui::Index2::new(0, 18));
    run.subquery();
    let screen = run.screen();
    assert!(screen.contains(TITLE), "{screen}");
    assert!(screen.contains("production connection"), "{screen}");
    assert!(screen.contains("SELECT untrusted_function()"), "{screen}");
    run.press(KeyCode::Enter);
    assert!(!run.app.console().is_busy());
    assert!(run.app.console().results.is_empty());
}

#[test]
fn a_statement_without_where_in_the_main_level_is_found() {
    for sql in [
        "UPDATE t SET a = 1",
        "delete from t",
        "DELETE FROM t -- WHERE a = 1",
        "DELETE FROM t /* WHERE a = 1 */",
        "UPDATE t SET a = 'WHERE'",
        "UPDATE t SET a = (SELECT max(b) FROM u WHERE c = 1)",
        "WITH x AS (SELECT 1 WHERE true) DELETE FROM t",
        // Regression: `EXPLAIN ANALYZE` runs the statement, but it had no question.
        "EXPLAIN ANALYZE DELETE FROM t",
        "EXPLAIN (ANALYZE, BUFFERS) UPDATE t SET a = 1",
        "EXPLAIN ANALYSE DELETE FROM t",
        "ANALYZE DELETE FROM t",
        // Regression: a write in a `WITH` part, in a `DO` block, or behind `PREPARE`.
        "WITH d AS (DELETE FROM t RETURNING *) SELECT * FROM d",
        "WITH d AS (UPDATE t SET a = 1 RETURNING *) INSERT INTO u SELECT * FROM d",
        "DO $$ BEGIN DELETE FROM t; END $$",
        "DO $body$ BEGIN IF true THEN UPDATE t SET a = 1; END IF; END $body$",
        "DO 'BEGIN DELETE FROM t; END'",
        "PREPARE d AS DELETE FROM t",
        "DO LANGUAGE 'plpgsql' $$ BEGIN DELETE FROM t; END $$",
        "WITH d AS (WITH y AS (SELECT 1) DELETE FROM t RETURNING *) SELECT * FROM d",
    ] {
        assert!(lacks_where(sql, Dialect::Postgres), "{sql}");
    }
}

#[test]
fn a_statement_with_where_or_another_verb_is_not_found() {
    for sql in [
        "UPDATE t SET a = 1 WHERE b = 2",
        "delete from t where a in (select b from u)",
        "UPDATE t SET a = 1 FROM u WHERE t.b = u.b",
        "SELECT * FROM t FOR UPDATE",
        "WITH x AS (SELECT 1) SELECT * FROM x FOR UPDATE",
        "INSERT INTO t VALUES (1) ON CONFLICT (a) DO UPDATE SET a = 2",
        "TRUNCATE t",
        "DROP TABLE t",
        "EXPLAIN DELETE FROM t",
        "EXPLAIN ANALYZE DELETE FROM t WHERE a = 1",
        "ANALYZE t",
        "ANALYZE TABLE t",
        "WITH d AS (DELETE FROM t WHERE a = 1 RETURNING *) SELECT * FROM d",
        "DO $$ BEGIN DELETE FROM t WHERE a = 1; END $$",
        "DO $$ BEGIN PERFORM 1; END $$",
        "PREPARE d AS DELETE FROM t WHERE a = $1",
        "PREPARE d AS SELECT * FROM t",
        "SELECT * FROM (SELECT * FROM t FOR UPDATE) x",
        "SELECT * FROM (WITH y AS (SELECT 1) SELECT * FROM y) x",
        "DO",
        "DO $",
        "DO '",
        "(",
        "",
    ] {
        assert!(!lacks_where(sql, Dialect::Postgres), "{sql}");
    }
}

#[test]
fn a_mysql_prepared_text_asks_at_the_prepare() {
    // Regression: the text of `PREPARE … FROM` is a string, so the check did not see it.
    assert!(lacks_where(
        "PREPARE d FROM 'DELETE FROM orders'",
        Dialect::MySql
    ));
    assert!(lacks_where(
        "PREPARE d FROM \"UPDATE t SET a = 1\"",
        Dialect::MySql
    ));
    assert!(!lacks_where(
        "PREPARE d FROM 'DELETE FROM t WHERE a = ?'",
        Dialect::MySql
    ));
    assert!(!lacks_where("PREPARE d FROM 'SELECT 1'", Dialect::MySql));
    assert!(!lacks_where("PREPARE d FROM @text", Dialect::MySql));
    assert!(!lacks_where("PREPARE d FROM '", Dialect::MySql));
}

#[test]
fn a_mysql_executable_comment_is_checked_as_the_server_runs_it() {
    // Regression: the comment hid the DELETE from the check.
    assert!(lacks_where("/*!DELETE FROM users*/", Dialect::MySql));
    assert!(lacks_where("/*!50000 DELETE FROM users */", Dialect::MySql));
    assert!(lacks_where(
        "/*M!100000 UPDATE t SET a = 1*/",
        Dialect::MySql
    ));
    assert!(!lacks_where(
        "DELETE FROM t /*!WHERE a = 1*/",
        Dialect::MySql
    ));
    assert!(!lacks_where("SELECT 1 /*!, 2*/", Dialect::MySql));
    // PostgreSQL has no executable comment.
    assert!(!lacks_where("/*!DELETE FROM users*/", Dialect::Postgres));
}

#[test]
fn a_mongodb_write_of_each_document_needs_the_question() {
    sqln_testkit::install_languages();
    for text in [
        "db.a.deleteMany({})",
        "db.a.updateMany({}, {$set: {b: 1}})",
        "db.runCommand({delete: \"a\", deletes: [{q: {}, limit: 0}]})",
    ] {
        assert!(lacks_where(text, Dialect::Mongodb), "{text}");
    }
    for text in [
        "db.a.deleteMany({b: 1})",
        "db.a.deleteOne({})",
        "db.a.updateOne({}, {$set: {b: 1}})",
        "db.a.find({})",
        "db.a.insertOne({})",
    ] {
        assert!(!lacks_where(text, Dialect::Mongodb), "{text}");
    }
}

#[test]
fn redis_has_no_rule_for_a_statement_without_where() {
    assert!(!lacks_where("DEL key", Dialect::Redis));
}

#[test]
fn a_redis_read_and_a_session_command_change_no_state() {
    for command in [
        "GET key",
        "get key",
        "HGETALL key",
        "SCAN 0 MATCH a*",
        "ZRANGE key 0 -1",
        "PING",
        "SELECT 1",
        "MULTI",
        "EXEC",
        "DISCARD",
        "WATCH key",
        "UNWATCH",
    ] {
        assert!(!changes_state(command, Dialect::Redis), "{command}");
    }
}

#[test]
fn a_redis_write_and_an_unknown_name_change_state() {
    for command in [
        "FLUSHALL",
        "flushdb",
        "SET key value",
        "DEL key",
        "EXPIRE key 10",
        "GETDEL key",
        "GETEX key",
        "SORT key STORE other",
        "GEORADIUS key 0 0 1 km STORE other",
        "XREADGROUP GROUP g c STREAMS key >",
        "EVAL \"return 1\" 0",
        "FCALL f 0",
        "CONFIG SET a b",
        "CLIENT KILL ID 1",
        "MY.MODULE.COMMAND key",
        "\"FLUSHALL\"",
        "'GET' key",
    ] {
        assert!(changes_state(command, Dialect::Redis), "{command}");
    }
}

#[test]
fn production_asks_before_a_redis_write_and_names_the_command() {
    let mut run = Run::redis(true);
    run.write("GET a\nFLUSHALL");
    run.app.on_event(Event::Key(shift(KeyCode::F(5))));
    let screen = run.screen();
    assert!(screen.contains(TITLE), "{screen}");
    assert!(screen.contains("is a production connection."), "{screen}");
    assert!(
        screen.contains("Statements that can change data: 1 of 2."),
        "{screen}"
    );
    assert!(screen.contains("FLUSHALL"), "{screen}");
}

#[test]
fn production_lets_a_redis_read_run_without_a_question() {
    let mut run = Run::redis(true);
    run.write("GET a");
    run.press(KeyCode::F(5));
    assert!(!run.screen().contains(TITLE));
}

#[test]
fn a_redis_write_out_of_production_has_no_question() {
    let mut run = Run::redis(false);
    run.write("FLUSHALL");
    run.press(KeyCode::F(5));
    assert!(!run.screen().contains(TITLE));
}

#[test]
fn a_read_and_a_session_statement_change_no_state() {
    for sql in [
        "SELECT 1",
        "SHOW TABLES",
        "EXPLAIN SELECT 1",
        "BEGIN",
        "START TRANSACTION",
        "COMMIT",
        "END",
        "ROLLBACK",
        "SAVEPOINT a",
        "RELEASE SAVEPOINT a",
        "USE app",
    ] {
        assert!(!changes_state(sql, Dialect::MySql), "{sql}");
    }
}

#[test]
fn a_write_a_setting_and_an_unknown_function_can_change_state() {
    for sql in [
        "INSERT INTO t VALUES (1)",
        "DROP TABLE t",
        "TRUNCATE t",
        "SET GLOBAL a = 1",
        "SELECT my_function()",
        "EXPLAIN ANALYZE DELETE FROM t",
    ] {
        assert!(changes_state(sql, Dialect::Postgres), "{sql}");
    }
}

#[test]
fn cancel_has_the_focus_and_the_rows_stay() {
    let mut run = Run::new("guard-cancel.db", |_| {});
    run.run("DELETE FROM t");
    assert!(run.screen().contains(TITLE));
    run.press(KeyCode::Enter);
    run.idle();
    assert!(!run.screen().contains(TITLE));
    assert_eq!(run.rows(), 3);
}

#[test]
fn the_second_option_runs_the_statement_with_no_new_question() {
    let mut run = Run::new("guard-run.db", |_| {});
    run.run("DELETE FROM t");
    run.press(KeyCode::Right);
    run.press(KeyCode::Enter);
    run.idle();
    assert!(!run.screen().contains(TITLE));
    assert_eq!(run.rows(), 0);
}

#[test]
fn a_statement_with_where_asks_nothing() {
    let mut run = Run::new("guard-where.db", |_| {});
    run.run("DELETE FROM t WHERE a = 1");
    assert!(!run.screen().contains(TITLE));
    assert_eq!(run.rows(), 2);
}

#[test]
fn a_script_asks_once_with_the_count_and_the_first_statement() {
    let mut run = Run::new("guard-script.db", |_| {});
    run.run_script("SELECT 1; UPDATE t SET a = 9; DELETE FROM t; SELECT 2;");
    let screen = run.screen();
    assert!(
        screen.contains("Statements without WHERE: 2 of 4."),
        "{screen}"
    );
    assert!(screen.contains("UPDATE t SET a = 9"), "{screen}");
    run.press(KeyCode::Right);
    run.press(KeyCode::Enter);
    run.idle();
    assert!(!run.screen().contains(TITLE));
    assert_eq!(run.rows(), 0);
}

#[test]
fn a_read_only_connection_asks_nothing() {
    let mut run = Run::new("guard-read-only.db", |definition| {
        definition.read_only = true;
        definition.production = true;
    });
    run.run("DELETE FROM t");
    assert!(!run.screen().contains(TITLE));
    assert_eq!(run.rows(), 3);
}

#[test]
fn production_asks_before_a_write_with_where() {
    let mut run = Run::new("guard-production.db", |definition| {
        definition.production = true;
    });
    run.run("DELETE FROM t WHERE a = 1");
    let screen = run.screen();
    assert!(screen.contains("is a production connection."), "{screen}");
    assert!(
        screen.contains("Statements that can change data: 1 of 1."),
        "{screen}"
    );
    assert!(!screen.contains("without WHERE"), "{screen}");
    assert_eq!(run.rows(), 3);
}

#[test]
fn production_shows_one_question_with_the_two_risks() {
    let mut run = Run::new("guard-both.db", |definition| {
        definition.production = true;
    });
    run.run("DELETE FROM t");
    let screen = run.screen();
    assert!(
        screen.contains("Statements that can change data: 1 of 1."),
        "{screen}"
    );
    assert!(
        screen.contains("Statements without WHERE: 1 of 1."),
        "{screen}"
    );
    run.press(KeyCode::Right);
    run.press(KeyCode::Enter);
    run.idle();
    assert!(!run.screen().contains(TITLE));
    assert_eq!(run.rows(), 0);
}

#[test]
fn production_lets_a_read_and_a_session_statement_run() {
    let mut run = Run::new("guard-read.db", |definition| {
        definition.production = true;
    });
    run.run("SELECT * FROM t;");
    assert!(!run.screen().contains(TITLE));
    run.run("\nROLLBACK;");
    assert!(!run.screen().contains(TITLE));
}

#[test]
fn the_mark_of_production_has_text_for_a_screen_without_color() {
    let mut marked = Run::new("guard-mark.db", |definition| {
        definition.production = true;
    });
    assert!(marked.screen().contains("PROD"));
    let mut other = Run::new("guard-no-mark.db", |_| {});
    assert!(!other.screen().contains("PROD"));
}

#[test]
fn each_flag_of_the_form_keeps_its_own_value() {
    let mut definition = Definition::sqlite(SqliteTarget::new("a.db"));
    definition.production = true;
    let form = ConnectionForm::editing(1, &definition, false);
    assert!(form.flag(Field::Production));
    assert!(!form.flag(Field::ReadOnly));
}

#[test]
fn the_mark_of_production_can_change_on_a_connected_form() {
    let definition = Definition::sqlite(SqliteTarget::new("a.db"));
    let form = ConnectionForm::editing(1, &definition, true);
    assert!(form.fields().contains(&Field::Production));
}

#[test]
fn the_file_holds_the_mark_of_production_only_when_it_is_on() {
    let mut definition = Definition::sqlite(SqliteTarget::new("a.db"));
    let off = serde_json::to_string(&config::to_entry("a", &definition)).unwrap();
    assert!(!off.contains("production"), "{off}");

    definition.production = true;
    let on = serde_json::to_string(&config::to_entry("a", &definition)).unwrap();
    let entry: ConnectionEntry = serde_json::from_str(&on).unwrap();
    assert!(config::to_definition(&entry, PathBuf::new()).production);
}

/// Opens a MySQL connection whose server mode is `NO_BACKSLASH_ESCAPES`. The connector
/// knows the mode only after its first session.
fn no_backslash_server() -> (App, sqln_testkit::mock::MockConnector) {
    use sqln::connector::StatementEnd;
    use std::sync::Arc;
    let connector = sqln_testkit::mock::MockConnector::new(
        Dialect::MySql,
        Arc::new(|_, _| Box::pin(async { Ok(StatementEnd::default()) })),
    );
    connector.read_dialect_on_connect(Dialect::MySqlNoBackslash);
    let options = Options {
        connector: Some(Arc::new(connector.clone())),
        ..Options::default()
    };
    let clipboard = Rc::new(RefCell::new(MemoryClipboard::default()));
    (App::new(options, clipboard, Theme::plain()), connector)
}

fn screen_of(app: &mut App) -> String {
    let mut terminal = Terminal::new(TestBackend::new(100, 30)).unwrap();
    terminal.draw(|frame| app.draw(frame)).unwrap();
    let rows = terminal.backend().buffer().content().chunks(100);
    rows.map(|row| row.iter().map(|cell| cell.symbol()).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}

fn pump_until(app: &mut App, done: impl Fn(&mut App) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !done(app) {
        app.drain_events();
        assert!(Instant::now() < deadline, "{}", screen_of(app));
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn the_first_run_reads_the_server_mode_before_its_question() {
    // Regression: the first check read the text with backslash escapes, so the DELETE
    // hid inside one string and ran without a question.
    let (mut app, connector) = no_backslash_server();
    app.on_event(Event::Paste("SELECT 'a\\'; DELETE FROM t; -- '".to_owned()));
    app.on_event(Event::Key(shift(KeyCode::F(5))));
    pump_until(&mut app, |app| screen_of(app).contains(TITLE));
    let screen = screen_of(&mut app);
    assert!(screen.contains("DELETE FROM t"), "{screen}");
    assert_eq!(connector.opened(), 1);
    assert!(connector.statements().is_empty());
    assert_eq!(app.console().editor.dialect(), Dialect::MySqlNoBackslash);
}

#[test]
fn a_failed_read_of_the_server_mode_runs_nothing_and_says_why() {
    let (mut app, connector) = no_backslash_server();
    connector.when_connecting(sqln_testkit::mock::Connect::Refuses(
        "server down".to_owned(),
    ));
    app.on_event(Event::Paste("SELECT 1;".to_owned()));
    app.on_event(Event::Key(shift(KeyCode::F(5))));
    pump_until(&mut app, |app| screen_of(app).contains("did not open"));
    assert!(screen_of(&mut app).contains("server down"));
    assert!(!app.console().is_busy());
    assert!(connector.statements().is_empty());
    // The next run reads the mode again.
    connector.when_connecting(sqln_testkit::mock::Connect::Works);
    app.on_event(Event::Key(shift(KeyCode::F(5))));
    pump_until(&mut app, |_| connector.statements().len() == 1);
    assert!(connector.statements()[0].starts_with("SELECT 1"));
}

#[test]
fn a_stop_ends_the_wait_for_the_server_mode() {
    let (mut app, connector) = no_backslash_server();
    connector.when_connecting(sqln_testkit::mock::Connect::Hangs);
    app.on_event(Event::Paste("SELECT 1;".to_owned()));
    app.on_event(Event::Key(shift(KeyCode::F(5))));
    pump_until(&mut app, |app| app.console().is_busy());
    assert!(screen_of(&mut app).contains("server mode"));
    app.on_event(Event::Key(crate::common::ctrl('w')));
    app.on_event(Event::Key(key(KeyCode::Char('x'))));
    assert!(!app.console().is_busy());
    assert!(connector.statements().is_empty());
}

#[test]
fn a_change_during_the_wait_for_the_server_mode_runs_nothing() {
    // Regression: the run planned the text at the cursor after the wait, so it could run
    // another statement than the one that the user chose.
    let (mut app, connector) = no_backslash_server();
    app.on_event(Event::Paste("SELECT 1;".to_owned()));
    app.on_event(Event::Key(shift(KeyCode::F(5))));
    // The answer of the read waits in the queue until the next drain.
    app.on_event(Event::Paste("\nSELECT 2;".to_owned()));
    pump_until(&mut app, |app| screen_of(app).contains("changed while"));
    assert!(connector.statements().is_empty());
    assert!(!app.console().is_busy());
}

#[test]
fn a_read_that_leaves_the_server_mode_unknown_stops_with_its_reason() {
    // Regression: an idle session answered the read without a new connection, so the
    // mode stayed unknown and the run read it again without end.
    let (mut app, connector) = no_backslash_server();
    app.on_event(Event::Paste("SELECT 1;".to_owned()));
    app.on_event(Event::Key(shift(KeyCode::F(5))));
    pump_until(&mut app, |app| {
        connector.statements().len() == 1 && !app.console().is_busy()
    });
    // The mode is unknown again, and the pool keeps its idle session.
    connector.read_dialect_on_connect(Dialect::MySqlNoBackslash);
    app.on_event(Event::Key(shift(KeyCode::F(5))));
    pump_until(&mut app, |app| {
        screen_of(app).contains("did not read the server mode")
    });
    assert_eq!(connector.statements().len(), 1);
    assert!(!app.console().is_busy());
}

impl crate::common::Drive for Run {
    fn app_mut(&mut self) -> &mut App {
        &mut self.app
    }
}

impl Run {
    /// Waits until the transaction of the console ends.
    fn transaction_ends(&mut self) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while self.app.console().transaction != sqln::connector::TransactionState::None {
            self.app.drain_events();
            assert!(Instant::now() < deadline, "the transaction did not end");
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}

/// Adds the default row limit plus one row.
const ADD_1001_ROWS: &str = "INSERT INTO t WITH RECURSIVE n(x) AS \
    (SELECT 1 UNION ALL SELECT x + 1 FROM n WHERE x < 1001) SELECT x FROM n";

#[test]
fn a_production_write_above_the_row_limit_asks_commit_or_rollback() {
    let mut run = Run::new("guard-row-limit.db", |definition| {
        definition.production = true;
    });
    run.run(ADD_1001_ROWS);
    // The question of production comes first.
    run.press(KeyCode::Right);
    run.press(KeyCode::Enter);
    run.idle();
    let screen = run.screen();
    assert!(screen.contains(text::TITLE_ROW_LIMIT), "{screen}");
    assert!(screen.contains("The run changed 1001 rows"), "{screen}");
    assert!(screen.contains("The limit is 1000 rows."), "{screen}");
    assert_eq!(
        run.app.console().transaction,
        sqln::connector::TransactionState::Open
    );

    // Esc chooses Rollback.
    run.press(KeyCode::Esc);
    run.transaction_ends();
    assert_eq!(run.rows(), 3);

    run.press(KeyCode::F(5));
    run.press(KeyCode::Right);
    run.press(KeyCode::Enter);
    run.idle();
    run.press(KeyCode::Right);
    run.press(KeyCode::Enter);
    run.transaction_ends();
    assert_eq!(run.rows(), 1004);
}

#[test]
fn a_production_script_with_its_own_transaction_gets_no_wrap_or_limit() {
    let mut run = Run::new("guard-row-limit-transaction.db", |definition| {
        definition.production = true;
    });
    let sql = format!("BEGIN; {ADD_1001_ROWS}; COMMIT;");
    run.write(&sql);
    run.app.on_event(Event::Key(shift(KeyCode::F(5))));
    run.idle();
    // The production question comes before the run.
    let screen = run.screen();
    assert!(screen.contains(TITLE), "{screen}");
    run.press(KeyCode::Right);
    run.press(KeyCode::Enter);
    run.idle();
    let screen = run.screen();
    assert!(!screen.contains(text::TITLE_ROW_LIMIT), "{screen}");
    assert_eq!(run.rows(), 1004);
    assert_eq!(
        run.app.console().transaction,
        sqln::connector::TransactionState::None
    );
}

#[test]
fn a_production_write_at_the_row_limit_commits_without_a_question() {
    let mut run = Run::new("guard-row-limit-under.db", |definition| {
        definition.production = true;
    });
    run.run("UPDATE t SET a = a + 1 WHERE a > 0");
    run.press(KeyCode::Right);
    run.press(KeyCode::Enter);
    run.idle();
    let screen = run.screen();
    assert!(!screen.contains(text::TITLE_ROW_LIMIT), "{screen}");
    assert_eq!(
        run.app.console().transaction,
        sqln::connector::TransactionState::None
    );
}
