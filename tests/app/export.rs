//! Export of results.

use super::*;

#[test]
fn the_file_browser_chooses_the_folder_of_an_export() {
    let dir = export_dir("export-browse");
    let folder = dir.join("reports");
    std::fs::create_dir(&folder).unwrap();
    let mut f = Fixture::new("export-browse");
    f.run_script("SELECT 1 AS a;");
    f.open_export();
    f.set_export_path(&dir.join("out.csv"));
    assert!(f.app.hint().contains("Ctrl+O browse"), "{}", f.app.hint());

    f.press(ctrl('o'));
    assert!(f.sees("Choose a file"));
    assert!(f.app.hint().contains("Write to filter"), "{}", f.app.hint());
    f.press(key(KeyCode::Down));
    f.press(key(KeyCode::Down));
    f.press(key(KeyCode::Enter));
    f.press(key(KeyCode::Enter));
    assert!(!f.sees("Choose a file"));

    f.press_export();
    f.pump_until(|f| f.sees("1 rows") || f.sees("1 row"));
    let path = folder.canonicalize().unwrap().join("out.csv");
    assert_eq!(read(&path), "a\n1\n");
}

#[test]
fn a_wide_screen_shows_more_of_the_path_of_an_export() {
    let dir = export_dir("export-wide");
    let path = dir.join("a-very-long-name-of-a-report-for-the-wide-dialog-of-an-export.csv");
    let mut f = Fixture::new("export-wide");
    f.run_script("SELECT 1 AS a;");
    f.open_export();
    f.set_export_path(&path);
    f.press(key(KeyCode::Tab));
    let name = path.file_name().unwrap().to_str().unwrap().to_owned();
    let mut draw = |width| {
        let mut terminal = Terminal::new(TestBackend::new(width, 40)).unwrap();
        terminal.draw(|frame| f.app.draw(frame)).unwrap();
        let buffer = terminal.backend().buffer().clone();
        let cells = buffer.content().chunks(usize::from(width));
        cells
            .map(|row| row.iter().map(|cell| cell.symbol()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n")
    };
    assert!(!draw(80).contains(&name));
    assert!(draw(160).contains(&name));
}

#[test]
fn escape_leaves_the_path_of_an_export() {
    let dir = export_dir("export-browse-escape");
    let path = dir.join("out.csv");
    let mut f = Fixture::new("export-browse-escape");
    f.run_script("SELECT 1 AS a;");
    f.open_export();
    f.set_export_path(&path);
    f.click_text("[...]");
    assert!(f.sees("Choose a file"));
    f.press(key(KeyCode::Esc));
    assert!(!f.sees("Choose a file"));
    assert!(f.sees("[Export]"));
    f.press_export();
    f.pump_until(|_| path.exists());
}

#[test]
fn a_double_click_opens_a_row_of_the_file_browser() {
    let dir = export_dir("export-browse-mouse");
    std::fs::create_dir(dir.join("inner")).unwrap();
    std::fs::write(dir.join("inner/old.csv"), "").unwrap();
    let mut f = Fixture::new("export-browse-mouse");
    f.run_script("SELECT 1 AS a;");
    f.open_export();
    f.set_export_path(&dir.join("out.csv"));
    f.click_text("[...]");

    f.click_text(" inner/");
    assert!(f.sees(" inner/"), "one click only moves the cursor");
    f.click_text(" inner/");
    assert!(f.sees(" old.csv"));
    f.click_text(" old.csv");
    assert!(f.sees("Choose a file"));
    f.click_text(" old.csv");
    assert!(!f.sees("Choose a file"));
    assert!(f.sees("old.csv"), "the field shows the chosen file");
}

#[test]
fn the_wheel_moves_the_cursor_of_the_file_browser() {
    let dir = export_dir("export-browse-wheel");
    for folder in ["a", "b", "c", "d", "e"] {
        std::fs::create_dir(dir.join(folder)).unwrap();
        std::fs::write(dir.join(folder).join(format!("in-{folder}.csv")), "").unwrap();
    }
    let mut f = Fixture::new("export-browse-wheel");
    f.run_script("SELECT 1 AS a;");
    f.open_export();
    f.set_export_path(&dir.join("out.csv"));
    f.press(ctrl('o'));

    // Each step moves three rows. The folder `a` follows `Use this folder` and `../`, so
    // two steps down and one step up stop on the folder `b`.
    f.app.on_event(mouse(MouseEventKind::ScrollDown, 0, 0));
    f.app.on_event(mouse(MouseEventKind::ScrollDown, 0, 0));
    f.app.on_event(mouse(MouseEventKind::ScrollUp, 0, 0));
    f.press(key(KeyCode::Enter));
    f.assert_sees("in-b.csv");
}

#[test]
fn an_export_writes_the_rows_of_the_grid() {
    let dir = export_dir("export-grid");
    let path = dir.join("out.csv");
    let mut f = Fixture::new("export-grid");
    f.run_script("SELECT 1 AS a, 'x' AS b UNION ALL SELECT 2, NULL;");
    f.open_export();
    f.assert_sees("Loaded rows (2)");
    assert!(!f.sees("All rows"), "the grid already holds each row");
    f.set_export_path(&path);
    f.press_export();
    f.idle();
    assert_eq!(read(&path), "a,b\n1,x\n2,\n");
    f.assert_sees("Exported 2 rows");
    assert_eq!(temporaries(&dir), 0);
}

#[test]
fn an_export_does_not_replace_a_file_created_after_confirmation() {
    let dir = export_dir("export-new-file");
    let path = dir.join("out.csv");
    let mut f = Fixture::new("export-new-file");
    f.run_script("SELECT 1 AS a;");
    f.export_to(&path);
    assert_eq!(temporaries(&dir), 1);

    std::fs::write(&path, "external data").unwrap();
    f.idle();

    assert_eq!(read(&path), "external data");
    assert_eq!(temporaries(&dir), 1);
    f.assert_sees(sqln::text::TITLE_EXPORT_NOT_SAVED);
}

#[test]
fn all_rows_reads_past_the_row_cap_and_the_grid_stays() {
    let dir = export_dir("export-all");
    let path = dir.join("out.csv");
    let mut f = Fixture::capped("export-all", 3);
    f.run_script("SELECT v FROM t;");
    f.open_export();
    f.assert_sees("All rows");
    f.set_export_path(&path);
    f.press_export();
    f.idle();
    assert_eq!(read(&path).lines().count(), 11);
    let console = f.app.console_mut();
    assert_eq!(console.results.len(), 1);
    assert_eq!(console.results[0].table.rows.len(), 3);
    f.assert_sees("Exported 10 rows");
}

#[test]
fn a_statement_that_writes_does_not_run_again() {
    let dir = export_dir("export-write");
    let path = dir.join("out.csv");
    let mut f = Fixture::capped("export-write", 2);
    f.run_script("INSERT INTO t VALUES (11), (12), (13) RETURNING v;");
    let before = f.file_query("SELECT count(*) FROM t");
    f.open_export();
    f.assert_sees("Loaded rows (2)");
    f.assert_sees("needs a plain read");
    f.set_export_path(&path);
    f.press_export();
    f.idle();
    assert_eq!(read(&path), "v\n11\n12\n");
    assert_eq!(f.file_query("SELECT count(*) FROM t"), before);
}

#[test]
fn a_statement_of_a_script_does_not_run_alone() {
    let mut f = Fixture::capped("export-script", 3);
    f.run_script("SELECT 1 AS a; SELECT v FROM t;");
    f.open_export();
    f.assert_sees("Loaded rows (3)");
    f.assert_sees("needs one statement");
}

#[test]
fn an_open_transaction_lets_a_script_read_again_on_its_session() {
    let dir = export_dir("export-transaction");
    let path = dir.join("out.csv");
    let mut f = Fixture::capped("export-transaction", 3);
    f.prefix('m');
    f.run_script("INSERT INTO t VALUES (11); SELECT v FROM t;");
    f.open_export();
    f.assert_sees("All rows");
    f.set_export_path(&path);
    f.press_export();
    f.idle();
    assert_eq!(
        read(&path).lines().count(),
        12,
        "the read sees the row of the transaction"
    );
    assert_eq!(f.file_query("SELECT count(*) FROM t"), 10);
}

#[test]
fn a_selection_writes_its_rows_and_its_columns() {
    let dir = export_dir("export-selection");
    let path = dir.join("out.csv");
    let mut f = Fixture::new("export-selection");
    f.run_script(
        "SELECT 1 AS a, 2 AS b, 3 AS c UNION ALL SELECT 4, 5, 6 UNION ALL SELECT 7, 8, 9;",
    );
    f.prefix('j');
    f.press(key(KeyCode::Down));
    f.press(key(KeyCode::Right));
    f.press(shift(KeyCode::Down));
    f.press(shift(KeyCode::Right));
    f.press(key(KeyCode::Char('e')));
    f.assert_sees("Selection (2 × 2)");
    f.set_export_path(&path);
    f.press_export();
    f.idle();
    assert_eq!(read(&path), "b,c\n5,6\n8,9\n");
}

#[test]
fn an_existing_file_asks_first_and_cancel_returns_to_the_dialog() {
    let dir = export_dir("export-exists");
    let path = dir.join("out.csv");
    std::fs::write(&path, "old").unwrap();
    let mut f = Fixture::new("export-exists");
    f.run_script("SELECT 1 AS a;");
    f.export_to(&path);
    f.assert_sees("File exists");
    f.press(key(KeyCode::Esc));
    f.idle();
    assert_eq!(read(&path), "old");
    f.assert_sees("Loaded rows (1)");
    f.press(key(KeyCode::Enter));
    f.assert_sees("File exists");
    f.press(key(KeyCode::Right));
    f.press(key(KeyCode::Enter));
    f.idle();
    assert_eq!(read(&path), "a\n1\n");
}

#[test]
fn stop_asks_and_delete_leaves_no_file() {
    let dir = export_dir("export-delete");
    let path = dir.join("out.csv");
    let mut f = Fixture::capped("export-delete", 2);
    f.run_script(ENDLESS_ROWS);
    f.export_to(&path);
    f.wait_for_rows();
    assert_eq!(temporaries(&dir), 1);
    f.assert_sees("Ctrl+W x stops.");
    f.prefix('x');
    f.idle();
    f.assert_sees("Incomplete export");
    // Delete is the second option.
    f.press(key(KeyCode::Right));
    f.press(key(KeyCode::Enter));
    assert!(!path.exists());
    assert_eq!(temporaries(&dir), 0);
    f.assert_sees("The incomplete file is deleted.");
}

#[test]
fn keep_closes_the_format_of_the_part() {
    let dir = export_dir("export-keep");
    let path = dir.join("out.json");
    let mut f = Fixture::capped("export-keep", 2);
    f.run_script(ENDLESS_ROWS);
    f.open_export();
    f.press(key(KeyCode::Down));
    f.press(key(KeyCode::Down));
    f.set_export_path(&path);
    f.press_export();
    f.wait_for_rows();
    f.prefix('x');
    f.idle();
    // Keep is the first option.
    f.press(key(KeyCode::Enter));
    let rows: serde_json::Value = serde_json::from_str(&read(&path)).unwrap();
    assert!(!rows.as_array().unwrap().is_empty());
    assert_eq!(temporaries(&dir), 0);
}

#[test]
fn escape_on_an_incomplete_export_keeps_the_file() {
    let dir = export_dir("export-part-escape");
    let path = dir.join("out.csv");
    let mut f = Fixture::capped("export-part-escape", 2);
    f.run_script(ENDLESS_ROWS);
    f.export_to(&path);
    f.wait_for_rows();
    f.prefix('x');
    f.pump_until(|f| f.sees(sqln::text::TITLE_EXPORT_PART));
    // The first option changes nothing on the disk.
    f.press(key(KeyCode::Esc));
    f.idle();
    assert!(!f.sees(sqln::text::TITLE_EXPORT_PART));
    assert!(read(&path).lines().count() > 1, "the rows stay");
    assert_eq!(temporaries(&dir), 0);
}

#[test]
fn keep_after_a_stop_does_not_replace_a_file_that_appeared_during_the_export() {
    // Regression: the question read the destination again, so Keep replaced a file that
    // another program wrote during the export.
    let dir = export_dir("export-part-appeared");
    let path = dir.join("out.csv");
    let mut f = Fixture::capped("export-part-appeared", 2);
    f.run_script(ENDLESS_ROWS);
    f.export_to(&path);
    f.wait_for_rows();
    std::fs::write(&path, "other").unwrap();
    f.prefix('x');
    f.pump_until(|f| f.sees(sqln::text::TITLE_EXPORT_PART));
    f.press(key(KeyCode::Esc));
    f.idle();
    assert_eq!(read(&path), "other");
    // Regression: the rows were deleted. Now a question keeps them, and `Esc` tries again.
    f.assert_sees(sqln::text::TITLE_EXPORT_NOT_SAVED);
    assert_eq!(temporaries(&dir), 1);
    f.press(key(KeyCode::Esc));
    f.idle();
    f.assert_sees(sqln::text::TITLE_EXPORT_NOT_SAVED);
    assert_eq!(read(&path), "other");
    // Replace is the second option.
    f.press(key(KeyCode::Right));
    f.press(key(KeyCode::Enter));
    f.idle();
    assert_ne!(read(&path), "other");
    assert_eq!(temporaries(&dir), 0);
}

#[test]
fn delete_after_a_failed_name_removes_the_rows() {
    let dir = export_dir("export-appeared-delete");
    let path = dir.join("out.csv");
    let mut f = Fixture::capped("export-appeared-delete", 2);
    f.run_script(ENDLESS_ROWS);
    f.export_to(&path);
    f.wait_for_rows();
    std::fs::write(&path, "other").unwrap();
    f.prefix('x');
    f.pump_until(|f| f.sees(sqln::text::TITLE_EXPORT_PART));
    f.press(key(KeyCode::Esc));
    f.pump_until(|f| f.sees(sqln::text::TITLE_EXPORT_NOT_SAVED));
    // Delete is the third option.
    f.press(key(KeyCode::Left));
    f.press(key(KeyCode::Enter));
    f.idle();
    assert_eq!(read(&path), "other");
    assert_eq!(temporaries(&dir), 0);
}

#[test]
fn stop_before_the_first_row_deletes_the_file_without_a_question() {
    let dir = export_dir("export-early-stop");
    let path = dir.join("out.csv");
    let mut f = Fixture::new("export-early-stop");
    f.run_script("SELECT 1 AS a;");
    f.export_to(&path);
    f.prefix('x');
    f.idle();
    f.assert_sees("The export stopped before the first row.");
    assert!(!f.sees("Incomplete export"));
    assert_eq!(temporaries(&dir), 0);
}

#[test]
fn a_result_without_rows_writes_a_file() {
    let dir = export_dir("export-empty");
    let path = dir.join("out.csv");
    let mut f = Fixture::new("export-empty");
    f.run_script("SELECT 1 AS a WHERE 0;");
    f.export_to(&path);
    f.idle();
    assert_eq!(read(&path), "a\n");
}

#[test]
fn a_path_that_cannot_exist_shows_the_failure() {
    let dir = export_dir("export-bad-path");
    let blocker = dir.join("file");
    std::fs::write(&blocker, "").unwrap();
    let mut f = Fixture::new("export-bad-path");
    f.run_script("SELECT 1 AS a;");
    f.export_to(&blocker.join("out.csv"));
    f.idle();
    f.assert_sees("The export failed");
}

#[test]
fn the_dialog_refuses_a_folder_and_an_empty_path() {
    let dir = export_dir("export-folder");
    let mut f = Fixture::new("export-folder");
    f.run_script("SELECT 1 AS a;");
    f.export_to(&dir);
    f.assert_sees("This path is a folder.");
    f.click_text("File");
    for _ in 0..100 {
        f.press(key(KeyCode::Backspace));
    }
    f.press_export();
    f.assert_sees("Write the path of the file.");
}

#[test]
fn a_console_insert_needs_a_table_name() {
    let dir = export_dir("export-table");
    let path = dir.join("out.sql");
    let mut f = Fixture::new("export-table");
    f.run_script("SELECT 1 AS a, 'x' AS b;");
    f.open_export();
    for _ in 0..7 {
        f.press(key(KeyCode::Down));
    }
    f.set_export_path(&path);
    f.press_export();
    f.assert_sees("Write the table");
    f.click_text("Table");
    f.write("target");
    f.press_export();
    f.idle();
    assert_eq!(
        read(&path),
        "INSERT INTO target (\"a\", \"b\") VALUES (1, 'x');\n"
    );
}

#[test]
fn a_table_writes_its_filter_and_its_name() {
    let dir = export_dir("export-tab");
    let path = dir.join("out.sql");
    let settings = Settings {
        page_size: 2,
        ..Settings::default()
    };
    let mut f = Fixture::with("export-tab", KeyboardMode::Conventional, settings, TEN_ROWS);
    crate::common::open_table(&mut f.app, 0, "t");
    f.wait_for_table();
    f.prefix('k');
    f.type_text("v > 7");
    f.press(key(KeyCode::Enter));
    f.wait_for_table();
    f.prefix('j');
    f.press(key(KeyCode::Char('e')));
    f.assert_sees("All rows");
    for _ in 0..7 {
        f.press(key(KeyCode::Down));
    }
    f.set_export_path(&path);
    f.press_export();
    f.wait_for_table();
    f.pump_until(|_| path.exists());
    assert_eq!(
        read(&path),
        "INSERT INTO \"main\".\"t\" (\"v\") VALUES (8);\n\
         INSERT INTO \"main\".\"t\" (\"v\") VALUES (9);\n\
         INSERT INTO \"main\".\"t\" (\"v\") VALUES (10);\n"
    );
    assert_eq!(f.app.table().unwrap().loaded(), 2, "the grid stays");
}

#[test]
fn two_tabs_can_export_and_one_destination_is_refused() {
    let dir = export_dir("export-tabs");
    let path = dir.join("out.csv");
    let mut f = Fixture::capped("export-tabs", 2);
    f.run_script(ENDLESS_ROWS);
    f.export_to(&path);
    f.wait_for_rows();

    crate::common::open_table(&mut f.app, 0, "t");
    f.wait_for_table();
    f.prefix('j');
    f.press(key(KeyCode::Char('e')));
    f.set_export_path(&path);
    f.press_export();
    f.assert_sees("Another export writes to this file.");

    let other = dir.join("other.csv");
    f.click_text("File");
    for _ in 0..100 {
        f.press(key(KeyCode::Backspace));
    }
    f.write(&other.display().to_string());
    f.press_export();
    f.pump_until(|_| other.exists());
    assert_eq!(read(&other).lines().count(), 11);

    f.prefix('c');
    f.prefix('x');
    f.idle();
    f.press(key(KeyCode::Esc));
    assert_eq!(temporaries(&dir), 0);
}

#[test]
fn closing_a_table_removes_the_file_of_its_export() {
    let dir = export_dir("export-close");
    let path = dir.join("out.csv");
    let settings = Settings {
        page_size: 2,
        ..Settings::default()
    };
    let setup = "CREATE TABLE t (x INTEGER); WITH RECURSIVE c AS (SELECT 1 AS x UNION ALL SELECT x + 1 FROM c WHERE x < 200000) INSERT INTO t SELECT x FROM c;";
    let mut f = Fixture::with("export-close", KeyboardMode::Conventional, settings, setup);
    crate::common::open_table(&mut f.app, 0, "t");
    f.wait_for_table();
    f.prefix('j');
    f.press(key(KeyCode::Char('e')));
    f.set_export_path(&path);
    f.press_export();
    // The close asks first, and the first option keeps the tab and the export.
    f.prefix('c');
    f.assert_sees(sqln::text::TITLE_RUNNING);
    f.press(key(KeyCode::Esc));
    assert!(f.app.table().is_some());
    f.prefix('c');
    f.click_text(sqln::text::OPTION_STOP_CLOSE);
    assert!(f.app.table().is_none());
    assert_eq!(temporaries(&dir), 0);
    assert!(!path.exists());
}

#[test]
fn a_close_after_the_end_of_an_export_keeps_the_rows_for_their_question() {
    // Regression: the close question was older than the end of the export, so its answer
    // deleted the rows that the next question offered to keep.
    let dir = export_dir("export-close-late");
    let path = dir.join("out.csv");
    let setup = "CREATE TABLE t (x INTEGER); WITH RECURSIVE c AS (SELECT 1 AS x UNION ALL SELECT x + 1 FROM c WHERE x < 200000) INSERT INTO t SELECT x FROM c;";
    let settings = Settings {
        page_size: 2,
        ..Settings::default()
    };
    let mut f = Fixture::with(
        "export-close-late",
        KeyboardMode::Conventional,
        settings,
        setup,
    );
    crate::common::open_table(&mut f.app, 0, "t");
    f.wait_for_table();
    f.prefix('j');
    f.press(key(KeyCode::Char('e')));
    f.set_export_path(&path);
    f.press_export();
    f.prefix('c');
    f.assert_sees(sqln::text::TITLE_RUNNING);
    std::fs::write(&path, "other").unwrap();
    f.pump_until(|f| f.app.table().is_some_and(|tab| !tab.is_busy()));
    f.click_text(sqln::text::OPTION_STOP_CLOSE);
    assert!(f.app.table().is_none());
    f.assert_sees(sqln::text::TITLE_EXPORT_NOT_SAVED);
    assert_eq!(temporaries(&dir), 1);
    f.press(key(KeyCode::Right));
    f.press(key(KeyCode::Enter));
    f.idle();
    assert!(read(&path).starts_with("x\n1\n"));
    assert_eq!(temporaries(&dir), 0);
}

#[test]
fn quit_asks_before_it_stops_the_export_of_a_table() {
    // Regression: quit deleted the file of a running table export without the question.
    let dir = export_dir("export-quit");
    let path = dir.join("out.csv");
    let setup = "CREATE TABLE t (x INTEGER); WITH RECURSIVE c AS (SELECT 1 AS x UNION ALL SELECT x + 1 FROM c WHERE x < 200000) INSERT INTO t SELECT x FROM c;";
    let settings = Settings {
        page_size: 2,
        ..Settings::default()
    };
    let mut f = Fixture::with("export-quit", KeyboardMode::Conventional, settings, setup);
    crate::common::open_table(&mut f.app, 0, "t");
    f.wait_for_table();
    f.prefix('j');
    f.press(key(KeyCode::Char('e')));
    f.set_export_path(&path);
    f.press_export();
    let column = quit_column(&mut f);
    click(&mut f, column + 1, 0);
    f.assert_sees(sqln::text::TITLE_RUNNING);
    // The first option stays, and the export goes on.
    f.press(key(KeyCode::Esc));
    assert!(!f.app.should_quit());
    assert!(f.app.table().is_some());
    click(&mut f, column + 1, 0);
    f.click_text(sqln::text::OPTION_STOP_CLOSE);
    assert!(f.app.should_quit());
    assert_eq!(temporaries(&dir), 0);
}

#[test]
fn a_quit_waits_for_the_question_of_an_export_and_a_signal_keeps_its_rows() {
    // Regression: the exit deleted the rows that a question offered to keep.
    let dir = export_dir("export-quit-asking");
    let path = dir.join("out.csv");
    let setup = "CREATE TABLE t (x INTEGER); WITH RECURSIVE c AS (SELECT 1 AS x UNION ALL SELECT x + 1 FROM c WHERE x < 200000) INSERT INTO t SELECT x FROM c;";
    let settings = Settings {
        page_size: 2,
        ..Settings::default()
    };
    let mut f = Fixture::with(
        "export-quit-asking",
        KeyboardMode::Conventional,
        settings,
        setup,
    );
    crate::common::open_table(&mut f.app, 0, "t");
    f.wait_for_table();
    f.prefix('j');
    f.press(key(KeyCode::Char('e')));
    f.set_export_path(&path);
    f.press_export();
    let column = quit_column(&mut f);
    click(&mut f, column + 1, 0);
    f.assert_sees(sqln::text::TITLE_RUNNING);
    std::fs::write(&path, "other").unwrap();
    f.pump_until(|f| f.app.table().is_some_and(|tab| !tab.is_busy()));
    f.click_text(sqln::text::OPTION_STOP_CLOSE);
    // The quit waits for the answer.
    assert!(!f.app.should_quit());
    f.assert_sees(sqln::text::TITLE_EXPORT_NOT_SAVED);
    // A signal ends the application without an answer: the rows get a free name.
    std::fs::write(dir.join("out.csv.partial"), "older").unwrap();
    f.app.shutdown();
    assert_eq!(read(&path), "other");
    assert_eq!(read(&dir.join("out.csv.partial")), "older");
    assert!(read(&dir.join("out.csv.partial-2")).starts_with("x\n1\n"));
    assert_eq!(temporaries(&dir), 0);
}

#[test]
fn a_quit_goes_on_after_the_answer_of_an_export_question() {
    let dir = export_dir("export-quit-answer");
    let path = dir.join("out.csv");
    let setup = "CREATE TABLE t (x INTEGER); WITH RECURSIVE c AS (SELECT 1 AS x UNION ALL SELECT x + 1 FROM c WHERE x < 200000) INSERT INTO t SELECT x FROM c;";
    let settings = Settings {
        page_size: 2,
        ..Settings::default()
    };
    let mut f = Fixture::with(
        "export-quit-answer",
        KeyboardMode::Conventional,
        settings,
        setup,
    );
    crate::common::open_table(&mut f.app, 0, "t");
    f.wait_for_table();
    f.prefix('j');
    f.press(key(KeyCode::Char('e')));
    f.set_export_path(&path);
    f.press_export();
    let column = quit_column(&mut f);
    click(&mut f, column + 1, 0);
    std::fs::write(&path, "other").unwrap();
    f.pump_until(|f| f.app.table().is_some_and(|tab| !tab.is_busy()));
    f.click_text(sqln::text::OPTION_STOP_CLOSE);
    f.assert_sees(sqln::text::TITLE_EXPORT_NOT_SAVED);
    // Esc tries again, the question stays, and the quit still waits.
    f.press(key(KeyCode::Esc));
    assert!(!f.app.should_quit());
    f.assert_sees(sqln::text::TITLE_EXPORT_NOT_SAVED);
    // Delete is the last option.
    f.press(key(KeyCode::Left));
    f.press(key(KeyCode::Enter));
    assert!(f.app.should_quit());
    assert_eq!(read(&path), "other");
    assert_eq!(temporaries(&dir), 0);
}

#[test]
fn the_results_stay_while_an_export_uses_them() {
    let dir = export_dir("export-held");
    let path = dir.join("out.csv");
    let mut f = Fixture::capped("export-held", 2);
    f.run_script(ENDLESS_ROWS);
    f.export_to(&path);
    f.wait_for_rows();
    f.press(key(KeyCode::Char('x')));
    assert_eq!(f.app.console_mut().results.len(), 1);
    f.prefix('x');
    f.idle();
    f.press(key(KeyCode::Esc));
}

#[test]
fn the_key_does_nothing_without_a_result() {
    let mut f = Fixture::new("export-messages");
    f.run_script("CREATE TABLE a (v INTEGER);");
    f.open_export();
    assert!(!f.sees("SQL INSERT"));

    f.run_script("SELECT 1 AS a;");
    f.prefix('j');
    f.press(key(KeyCode::Char(']')));
    assert!(f.app.console_mut().showing_messages());
    f.press(key(KeyCode::Char('e')));
    assert!(!f.sees("SQL INSERT"));
}

#[test]
fn the_palette_opens_the_export_only_with_a_result() {
    let mut f = Fixture::new("export-palette");
    f.press(ctrl('p'));
    f.write("export");
    assert!(!f.sees("Export the result"));
    f.press(key(KeyCode::Esc));

    f.run_script("SELECT 1 AS a;");
    f.press(ctrl('p'));
    f.write("export");
    f.assert_sees("Export the result");
    f.press(key(KeyCode::Enter));
    f.assert_sees("SQL INSERT");
}

#[test]
fn the_mouse_changes_the_format_and_presses_the_buttons() {
    let mut f = Fixture::new("export-mouse");
    f.run_script("SELECT 1 AS a;");
    f.open_export();
    f.click_text("JSON Lines");
    f.assert_sees(".jsonl");
    f.click_text("Cancel");
    assert!(!f.sees("SQL INSERT"));
}

#[test]
fn a_click_on_the_text_of_a_field_puts_the_cursor_under_the_pointer() {
    let mut f = Fixture::new("export-text-click");
    f.run_script("SELECT 1 AS a;");
    f.open_export();
    // The path without the focus can show its end only, so the first click gives the
    // focus and the second one puts the cursor.
    f.click_text("console-1-");
    f.click_text("console-1-");
    f.app
        .on_event(crossterm::event::Event::Paste("X".to_owned()));
    f.assert_sees("./Xconsole-1-");
}

#[test]
fn a_stopped_read_offers_all_rows() {
    let mut f = Fixture::with(
        "export-stopped-read",
        KeyboardMode::Conventional,
        capped(1_000_000),
        "",
    );
    f.select_all_and_write(ENDLESS_ROWS);
    f.press(KeyEvent::new(KeyCode::F(5), KeyModifiers::SHIFT));
    f.pump_until(|f| {
        f.app
            .console_mut()
            .results
            .first()
            .is_some_and(|result| !result.table.rows.is_empty())
    });
    f.prefix('x');
    f.idle();
    f.prefix('j');
    f.press(key(KeyCode::Char('[')));
    assert!(!f.app.console_mut().showing_messages());
    f.press(key(KeyCode::Char('e')));
    f.assert_sees("All rows");
}

#[test]
fn enter_exports_only_from_the_button() {
    let dir = export_dir("export-enter");
    let path = dir.join("out.csv");
    let mut f = Fixture::new("export-enter");
    f.run_script("SELECT 1 AS a;");
    f.open_export();
    f.set_export_path(&path);
    // The fields after File: Header, Delimiter, NULL text, and UTF-8 BOM.
    for _ in 0..5 {
        f.press(key(KeyCode::Enter));
        f.idle();
        assert!(f.sees("[Export]"), "the dialog stays open");
        assert!(!path.exists());
    }
    f.press(key(KeyCode::Enter));
    f.idle();
    assert_eq!(read(&path), "a\n1\n");
    assert!(!f.sees("[Export]"));
}
