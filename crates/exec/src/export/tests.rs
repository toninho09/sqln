//! The end of an export file after a failed write: the file keeps its rows and its
//! lock until the user chooses.

use std::fs;
use std::path::Path;
use std::time::Duration;

use sqln_testkit::TempDir;

use super::{ExportFormat, ExportOptions, ExportWriter};
use crate::grid::Value;
use crate::store::file;

/// Creates a writer whose file takes `room` bytes, then fails as a full disk does.
fn writer_with_room(destination: &Path, room: usize) -> ExportWriter {
    let options = ExportOptions {
        format: ExportFormat::Csv,
        ..ExportOptions::default()
    };
    let writer = ExportWriter::create(destination, options).unwrap();
    if let Some(encoder) = writer.state().encoder.as_mut() {
        encoder.out.get_mut().room = Some(room);
    }
    writer
}

fn temporaries(folder: &Path) -> usize {
    fs::read_dir(folder)
        .unwrap()
        .filter(|entry| {
            let name = entry.as_ref().unwrap().file_name();
            name.to_string_lossy().ends_with(".tmp")
        })
        .count()
}

/// Returns true when the cleanup of another export keeps the file.
fn kept_by_the_cleanup(folder: &Path) -> bool {
    file::remove_orphan_temporaries(folder, Duration::ZERO);
    temporaries(folder) == 1
}

#[test]
fn a_failed_write_stops_the_rows_and_keeps_the_file_locked() {
    let base = TempDir::new("export-write");
    let destination = base.join("out.csv");
    let writer = writer_with_room(&destination, 1000);
    writer.start(&["a".to_owned()]);
    let long = "x".repeat(1024);
    let written = (0..10_000)
        .take_while(|_| writer.write_row([Value::Text(&long)].into_iter()))
        .count();
    assert!(written < 10_000, "the full disk stops the rows");
    assert!(
        writer
            .error()
            .is_some_and(|error| error.contains("no space"))
    );
    writer.seal();
    assert!(kept_by_the_cleanup(&base));
    writer.promote_new(&destination).unwrap();
    assert!(destination.exists());
    assert_eq!(temporaries(&base), 0);
}

#[test]
fn a_failed_flush_at_the_seal_keeps_the_file_locked() {
    // Regression: the seal closed the file after a failed flush, so the cleanup of
    // another export removed the part while its question waited.
    let base = TempDir::new("export-flush");
    let destination = base.join("out.csv");
    let writer = writer_with_room(&destination, 0);
    writer.start(&["a".to_owned()]);
    assert!(writer.write_row([Value::Text("1")].into_iter()));
    writer.seal();
    assert!(
        writer
            .error()
            .is_some_and(|error| error.contains("no space"))
    );
    assert!(kept_by_the_cleanup(&base));
    writer.discard();
    assert_eq!(temporaries(&base), 0);
}

#[test]
fn a_failed_name_keeps_the_file_locked() {
    let base = TempDir::new("export-name");
    let destination = base.join("out.csv");
    fs::write(&destination, "other").unwrap();
    let writer = writer_with_room(&destination, usize::MAX);
    writer.start(&["a".to_owned()]);
    assert!(writer.write_row([Value::Text("1")].into_iter()));
    assert!(writer.promote_new(&destination).is_err());
    assert_eq!(fs::read_to_string(&destination).unwrap(), "other");
    assert!(kept_by_the_cleanup(&base));
    writer.promote(&destination).unwrap();
    assert_eq!(fs::read_to_string(&destination).unwrap(), "a\n1\n");
}
