// The profile file: the last run and the last plan of each statement, the lines that do
// not read, and the trim of a large file.

use std::fs;

use sqln_store::store::Root;
use sqln_store::store::profile::{self, Entry, Step};
use sqln_testkit::temp_dir;

fn root(name: &str) -> Root {
    Root::global(temp_dir!(name))
}

fn entry(connection: &str, fingerprint: &str, ms: u64, plan: Option<Vec<Step>>) -> Entry {
    Entry {
        at: 1,
        connection: connection.to_owned(),
        fingerprint: fingerprint.to_owned(),
        text: "select ?".to_owned(),
        ms,
        plan,
    }
}

fn step(name: &str) -> Step {
    Step {
        depth: 0,
        name: name.to_owned(),
        object: Some("fruits".to_owned()),
    }
}

#[test]
fn the_last_run_and_the_last_plan_of_each_statement_are_kept_apart() {
    let root = root("profile-last");
    let mut lines = Vec::new();
    for item in [
        entry("a", "f1", 10, None),
        entry("a", "f1", 20, None),
        entry("a", "f1", 5, Some(vec![step("Seq Scan")])),
        entry("b", "f1", 99, None),
    ] {
        profile::push_line(&mut lines, &item);
    }
    profile::append(&root, &lines).unwrap();
    let last = profile::load_last(&root);
    let one = &last[&("a".to_owned(), "f1".to_owned())];
    assert_eq!(one.run.as_ref().map(|run| run.ms), Some(20));
    assert_eq!(
        one.plan.as_ref().and_then(|run| run.plan.clone()),
        Some(vec![step("Seq Scan")])
    );
    assert_eq!(
        last[&("b".to_owned(), "f1".to_owned())]
            .run
            .as_ref()
            .map(|run| run.ms),
        Some(99)
    );
}

#[test]
fn a_line_that_does_not_read_and_a_missing_file_leave_no_error() {
    let root = root("profile-broken");
    assert!(profile::load_last(&root).is_empty());
    let mut lines = b"not json\n{\"at\":1}\n".to_vec();
    profile::push_line(&mut lines, &entry("a", "f2", 7, None));
    profile::append(&root, &lines).unwrap();
    let last = profile::load_last(&root);
    assert_eq!(last.len(), 1);
    assert_eq!(
        last[&("a".to_owned(), "f2".to_owned())]
            .run
            .as_ref()
            .map(|run| run.ms),
        Some(7)
    );
}

#[test]
fn load_runs_filters_the_connection_and_keeps_the_newest_limit() {
    let root = root("profile-runs");
    let mut lines = Vec::new();
    for (connection, ms) in [("a", 1), ("b", 2), ("a", 3), ("a", 4)] {
        profile::push_line(&mut lines, &entry(connection, "f1", ms, None));
    }
    profile::append(&root, &lines).unwrap();
    let runs = profile::load_runs(&root, "a", 2);
    assert_eq!(runs.iter().map(|run| run.ms).collect::<Vec<_>>(), [3, 4]);
    assert!(profile::load_runs(&root, "missing", 10).is_empty());
}

#[test]
fn a_large_file_goes_down_to_whole_newest_lines() {
    let root = root("profile-trim");
    let mut lines = Vec::new();
    for index in 0..40_000u64 {
        profile::push_line(&mut lines, &entry("a", &format!("f{index}"), index, None));
    }
    profile::append(&root, &lines).unwrap();
    let before = fs::metadata(root.profile_file()).unwrap().len();
    assert!(before > 2 * 1024 * 1024, "{before}");
    profile::trim(&root).unwrap();
    let after = fs::read_to_string(root.profile_file()).unwrap();
    assert!(after.len() <= 1024 * 1024);
    assert!(
        after
            .lines()
            .all(|line| serde_json::from_str::<Entry>(line).is_ok())
    );
    assert!(after.contains("\"f39999\""));
}
