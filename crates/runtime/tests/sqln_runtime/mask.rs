// The hidden columns of a connection: the sink of each statement replaces their values with
// `********` before the grid, a copy, or an export can read them.

use std::sync::Arc;
use std::time::{Duration, Instant};

use sqln_connector::connector::sqlite::SqliteConnector;
use sqln_core::grid::Budget;
use sqln_core::mask::{ColumnMask, MASKED};
use sqln_runtime::exec::{ExecEvent, Manager, RunOptions, Settings};
use sqln_session::connector::sqlite::SqliteTarget;
use sqln_testkit::{Run, temp_db, wait_event};

fn run(name: &str, hidden: &[&str], statements: &[&str]) -> Run {
    let mut target = SqliteTarget::new(temp_db!(name));
    target.allow_create = true;
    let budget = Arc::new(Budget::new(Settings::default().budget_bytes));
    let (mut manager, mut events) = Manager::new(budget).unwrap();
    let patterns: Vec<String> = hidden.iter().map(|name| (*name).to_owned()).collect();
    let settings = Settings {
        mask: ColumnMask::new(&patterns).map(Arc::new),
        ..Settings::default()
    };
    let connection = manager.add_connection(Arc::new(SqliteConnector::new(target)), settings);
    let console = manager.open_console(connection).unwrap();
    let statements = statements.iter().map(|sql| (*sql).to_owned()).collect();
    let execution = manager.run(console, statements, RunOptions::default());
    let deadline = Instant::now() + Duration::from_secs(30);
    Run::collect(execution, || {
        wait_event(&mut events, deadline, |event: ExecEvent| Some(event))
    })
}

const SETUP: &str = "CREATE TABLE users (id INTEGER, email TEXT, card_number TEXT)";
const FILL: &str = "INSERT INTO users VALUES (1, 'a@x.io', '4111'), (2, NULL, '4222')";

#[test]
fn a_hidden_column_shows_the_mask_and_keeps_null() {
    let run = run(
        "mask-columns",
        &["email"],
        &[
            SETUP,
            FILL,
            "SELECT id, email, card_number FROM users ORDER BY id",
        ],
    );
    assert_eq!(run.column("id"), ["1", "2"]);
    assert_eq!(run.column("email"), [MASKED, "NULL"]);
    assert_eq!(run.column("card_number"), ["4111", "4222"]);
}

#[test]
fn a_pattern_hides_every_column_that_it_matches_whatever_the_case() {
    let run = run(
        "mask-pattern",
        &["CARD_*", "e*l"],
        &[
            SETUP,
            FILL,
            "SELECT id, email, card_number FROM users ORDER BY id",
        ],
    );
    assert_eq!(run.column("id"), ["1", "2"]);
    assert_eq!(run.column("email"), [MASKED, "NULL"]);
    assert_eq!(run.column("card_number"), [MASKED, MASKED]);
}

#[test]
fn an_alias_or_an_expression_of_a_hidden_column_stays_hidden() {
    let run = run(
        "mask-alias",
        &["email"],
        &[
            SETUP,
            FILL,
            "SELECT email AS contact, upper(email) AS shout, id FROM users ORDER BY id",
        ],
    );
    assert_eq!(run.column("contact"), [MASKED, "NULL"]);
    assert_eq!(run.column("shout"), [MASKED, "NULL"]);
    assert_eq!(run.column("id"), ["1", "2"]);
}

#[test]
fn an_alias_through_a_subquery_with_a_wildcard_stays_hidden() {
    let run = run(
        "mask-subquery",
        &["email"],
        &[
            SETUP,
            FILL,
            "SELECT * FROM (SELECT email AS contact, id FROM users) ORDER BY id",
        ],
    );
    assert_eq!(run.column("contact"), [MASKED, "NULL"]);
    assert_eq!(run.column("id"), ["1", "2"]);
}

#[test]
fn a_hidden_column_in_a_filter_does_not_hide_the_result() {
    let run = run(
        "mask-filter",
        &["email"],
        &[SETUP, FILL, "SELECT id FROM users WHERE email = 'a@x.io'"],
    );
    assert_eq!(run.column("id"), ["1"]);
}

#[test]
fn a_connection_without_a_mask_shows_every_value() {
    let run = run(
        "mask-none",
        &[],
        &[SETUP, FILL, "SELECT email FROM users WHERE id = 1"],
    );
    assert_eq!(run.column("email"), ["a@x.io"]);
}

#[test]
fn a_masked_connection_refuses_copy_to_stdout() {
    let run = run("mask-copy", &["email"], &["COPY users TO STDOUT"]);
    assert_eq!(run.error(), sqln_core::text::COPY_MASKED);
}

#[test]
fn the_columns_event_counts_the_hidden_columns() {
    let (mut sink, mut inbox) = sqln_testkit::sink::new_sink(10);
    sink.mask(ColumnMask::new(["email", "card_*"]).map(Arc::new));
    tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap()
        .block_on(sink.set_columns(vec![
            "id".to_owned(),
            "EMAIL".to_owned(),
            "card_number".to_owned(),
        ]));
    match inbox.try_recv() {
        Ok(sqln_core::sink::SinkEvent::Columns { masked, .. }) => assert_eq!(masked, 2),
        other => panic!("{other:?}"),
    }
}
