use std::fs;
use std::sync::Arc;

use sqln_exec::import::feed::{Feed, LotEnd};
use sqln_exec::import::statement::{MAX_STATEMENT_BYTES, Target, TargetColumn};
use sqln_exec::import::{ImportJob, ImportMode, ImportProgress, ReadOptions};
use sqln_sql::sql::Dialect;
use sqln_testkit::temp_dir;

#[test]
fn an_import_batch_counts_source_text_kept_for_the_error_log() {
    let dir = temp_dir!("import-source-size");
    let path = dir.join("data.csv");
    let large = "x".repeat(MAX_STATEMENT_BYTES / 2 + 1);
    fs::write(
        &path,
        format!("id,extra\n1,{large}\n2,{large}\n3,{large}\n"),
    )
    .unwrap();
    let mut feed = Feed::open(ImportJob {
        path,
        read: ReadOptions::default(),
        columns: vec!["id".into(), "extra".into()],
        target: Target {
            table: "events".into(),
            columns: vec![TargetColumn {
                name: "id".into(),
                binary: false,
                source: 0,
            }],
            dialect: Dialect::Sqlite,
            base64: false,
        },
        mode: ImportMode::LogErrors,
        batch: 100,
        error_limit: 10,
        log: dir.join("errors.log"),
        progress: Arc::new(ImportProgress::default()),
    })
    .unwrap();

    for (index, end) in [LotEnd::More, LotEnd::More, LotEnd::Done]
        .into_iter()
        .enumerate()
    {
        let lot = feed.next_lot();
        assert_eq!(lot.end, end);
        assert_eq!(lot.rows.len(), 1);
        assert_eq!(lot.rows[0].line, index as u64 + 2);
        assert!(lot.rows[0].source.ends_with(&large));
        assert!(lot.rows[0].values.len() < 10);
    }
}
