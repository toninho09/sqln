// The audit log of the production connections: the line of a record, the writer thread,
// the rotation, and the permissions of the file.

use std::fs;
use std::time::Duration;

use sqln_store::store::Root;
use sqln_store::store::audit::{
    self, AuditWriter, FILE_LIMIT, FILES_KEPT, STATEMENT_LIMIT, Source, Status,
};
use sqln_testkit::temp_dir;

fn root(name: &str) -> Root {
    Root::global(temp_dir!(name))
}

#[test]
fn a_record_is_one_json_line_without_the_text_of_an_error() {
    let record = audit::Record::new(
        "prod",
        Source::Batch,
        "UPDATE t SET a = 1",
        Status::Error,
        None,
        Duration::from_millis(12),
    );
    let mut lines = Vec::new();
    audit::push_line(&mut lines, &record);
    let text = String::from_utf8(lines).unwrap();
    assert_eq!(text.matches('\n').count(), 1);
    let value: serde_json::Value = serde_json::from_str(text.trim_end()).unwrap();
    assert_eq!(value["connection"], "prod");
    assert_eq!(value["source"], "batch");
    assert_eq!(value["sql"], "UPDATE t SET a = 1");
    assert_eq!(value["status"], "error");
    assert_eq!(value["elapsedMs"], 12);
    assert!(value.get("rows").is_none());
    assert!(value.get("truncated").is_none());
    assert!(value["at"].as_u64().unwrap() > 0);
}

#[test]
fn control_characters_of_the_statement_never_reach_the_file_raw() {
    let record = audit::Record::new(
        "prod",
        Source::Interface,
        "SELECT '\u{1b}[31m\u{9b}31m\u{7f}'",
        Status::Ok,
        Some(1),
        Duration::ZERO,
    );
    let mut lines = Vec::new();
    audit::push_line(&mut lines, &record);
    let text = String::from_utf8(lines).unwrap();
    assert!(!text.contains('\u{1b}'), "{text:?}");
    assert!(!text.contains('\u{9b}'), "{text:?}");
    assert!(!text.contains('\u{7f}'), "{text:?}");
    let back: audit::Record = serde_json::from_str(text.trim_end()).unwrap();
    assert_eq!(back.sql, record.sql);
}

#[test]
fn a_long_statement_keeps_its_start_and_says_so() {
    let sql = format!("SELECT '{}'", "ç".repeat(STATEMENT_LIMIT));
    let record = audit::Record::new(
        "prod",
        Source::Agent,
        &sql,
        Status::Ok,
        None,
        Duration::ZERO,
    );
    assert!(record.truncated);
    assert!(record.sql.len() <= STATEMENT_LIMIT);
    assert!(sql.starts_with(&record.sql));
    let mut lines = Vec::new();
    audit::push_line(&mut lines, &record);
    assert!(
        String::from_utf8(lines)
            .unwrap()
            .contains("\"truncated\":true")
    );
}

#[test]
fn the_writer_appends_the_records_of_a_sink_in_order() {
    let root = root("audit-writer");
    let writer = AuditWriter::start(&root);
    let sink = writer.sink().for_connection("prod");
    for number in 0..5 {
        sink.record(
            Source::Interface,
            &format!("SELECT {number}"),
            Status::Ok,
            Some(1),
            Duration::ZERO,
        );
    }
    writer.flush();
    let records = audit::load(&root);
    let sql: Vec<_> = records.iter().map(|record| record.sql.as_str()).collect();
    assert_eq!(
        sql,
        ["SELECT 0", "SELECT 1", "SELECT 2", "SELECT 3", "SELECT 4"]
    );
    assert!(records.iter().all(|record| record.connection == "prod"));
    assert!(writer.take_error().is_none());
}

#[test]
fn dropping_the_writer_writes_what_is_queued() {
    let root = root("audit-drop");
    {
        let writer = AuditWriter::start(&root);
        writer.sink().for_connection("prod").record(
            Source::Watch,
            "SELECT 1",
            Status::Cancelled,
            None,
            Duration::ZERO,
        );
    }
    let records = audit::load(&root);
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].source, Source::Watch);
    assert_eq!(records[0].status, Status::Cancelled);
}

#[cfg(unix)]
#[test]
fn only_the_owner_reads_the_file() {
    use std::os::unix::fs::PermissionsExt;
    let root = root("audit-mode");
    let writer = AuditWriter::start(&root);
    writer
        .sink()
        .record(Source::Edit, "COMMIT", Status::Ok, None, Duration::ZERO);
    writer.flush();
    let mode = fs::metadata(root.audit_file())
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o077, 0, "{mode:o}");
}

#[test]
fn a_full_file_rotates_and_the_oldest_rotation_goes_away() {
    let root = root("audit-rotate");
    let path = root.audit_file();
    let locks = root.locks_dir();
    let big = vec![b'x'; usize::try_from(FILE_LIMIT).unwrap()];
    for round in 0..=FILES_KEPT + 2 {
        let mut lines = big.clone();
        lines.extend_from_slice(format!("\nround {round}\n").as_bytes());
        audit::append(&path, &locks, &lines).unwrap();
    }
    // Every append found the file at the limit, so each one moved the file first.
    let current = fs::read_to_string(&path).unwrap();
    assert!(current.ends_with(&format!("round {}\n", FILES_KEPT + 2)));
    let first = fs::read_to_string(format!("{}.1", path.display())).unwrap();
    assert!(first.ends_with(&format!("round {}\n", FILES_KEPT + 1)));
    assert!(fs::metadata(format!("{}.{FILES_KEPT}", path.display())).is_ok());
    assert!(fs::metadata(format!("{}.{}", path.display(), FILES_KEPT + 1)).is_err());
}

#[test]
fn a_file_below_the_limit_does_not_rotate() {
    let root = root("audit-small");
    let path = root.audit_file();
    audit::append(&path, &root.locks_dir(), b"one\n").unwrap();
    audit::append(&path, &root.locks_dir(), b"two\n").unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "one\ntwo\n");
    assert!(fs::metadata(format!("{}.1", path.display())).is_err());
}
