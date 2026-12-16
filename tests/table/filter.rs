//! The filter and order bar.

use super::*;

#[test]
fn typing_in_the_bar_sends_no_query_and_enter_applies_both_fields() {
    let (mut f, recorder) = Fixture::recorded(Recorder {
        rows: 5,
        ..Recorder::default()
    });
    f.open_table("users");
    f.type_filter("active = true");
    f.code(KeyCode::Tab);
    f.type_text("created_at DESC, id ASC");
    assert_eq!(recorder.count(), 1, "typing asks nothing");
    f.apply();
    let statements = recorder.statements();
    assert_eq!(
        statements[1],
        "SELECT * FROM \"public\".\"users\"\nWHERE active = true\nORDER BY created_at DESC, id ASC\nLIMIT 101 OFFSET 0"
    );
    f.assert_sees("WHERE    [active = true");
    f.assert_sees("ORDER BY [created_at DESC, id ASC");
}

#[test]
fn applying_starts_again_from_the_first_page() {
    let (mut f, recorder) = Fixture::recorded(Recorder {
        rows: 250,
        ..Recorder::default()
    });
    f.open_table("users");
    f.load_more();
    assert_eq!(f.rows_loaded(), 200);
    f.type_filter("x = 1");
    f.apply();
    assert_eq!(f.rows_loaded(), 100, "the old rows are gone");
    assert!(
        recorder
            .statements()
            .last()
            .unwrap()
            .ends_with("LIMIT 101 OFFSET 0")
    );
}

#[test]
fn a_button_that_has_no_effect_looks_disabled() {
    use ratatui::style::Modifier;
    let (mut f, recorder) = Fixture::recorded(Recorder {
        rows: 150,
        ..Recorder::default()
    });
    f.open_table("users");
    assert!(
        !f.modifier_of("[Load more]").contains(Modifier::DIM),
        "a next page exists"
    );
    assert!(!f.modifier_of("[Apply filters]").contains(Modifier::DIM));
    assert!(
        f.modifier_of("[Stop]").contains(Modifier::DIM),
        "nothing runs"
    );
    f.load_more();
    assert!(
        f.modifier_of("[Load more]").contains(Modifier::DIM),
        "no more rows"
    );
    // While a load runs, only Stop works.
    recorder.hold.store(true, Ordering::SeqCst);
    f.focus_filter();
    f.code(KeyCode::Enter);
    f.pump_until(|_| recorder.count() == 3);
    assert!(f.modifier_of("[Apply filters]").contains(Modifier::DIM));
    assert!(!f.modifier_of("[Stop]").contains(Modifier::DIM));
    recorder.release.notify_one();
    f.loaded();
}

#[test]
fn two_clicks_far_apart_in_time_do_not_open_a_table() {
    let mut f = Fixture::sqlite("slow-click", &numbered(3), Settings::default());
    f.prefix('h');
    f.code(KeyCode::Right);
    f.pump_until(|f| f.app.connections()[0].catalog().is_some());
    f.code(KeyCode::Down);
    f.code(KeyCode::Down);
    f.code(KeyCode::Right);
    let screen = f.screen();
    let (row, line) = screen
        .lines()
        .enumerate()
        .find(|(_, line)| line.contains("▸ t"))
        .unwrap();
    let column = line.chars().position(|c| c == '▸').unwrap() as u16 + 3;
    f.click(column, row as u16);
    std::thread::sleep(Duration::from_millis(500));
    f.click(column, row as u16);
    assert!(f.app.tables().is_empty());
}

#[test]
fn the_apply_and_clear_buttons_work_with_the_mouse() {
    let (mut f, recorder) = Fixture::recorded(Recorder {
        rows: 5,
        ..Recorder::default()
    });
    f.open_table("users");
    f.type_filter("a = 1");
    f.click_text("[Apply filters]");
    f.loaded();
    assert!(recorder.statements()[1].contains("WHERE a = 1"));
    f.click_text("[Clear filters]");
    f.loaded();
    assert_eq!(
        recorder.statements()[2],
        "SELECT * FROM \"public\".\"users\"\nLIMIT 101 OFFSET 0"
    );
    let tab = f.app.table().unwrap();
    assert_eq!(tab.filter.text(), "");
    assert_eq!(tab.order.text(), "");
}

#[test]
fn a_click_on_a_field_gives_it_the_focus() {
    let (mut f, _) = Fixture::recorded(Recorder {
        rows: 5,
        ..Recorder::default()
    });
    f.open_table("users");
    f.click_text("WHERE");
    assert_eq!(f.app.table().unwrap().focus, TableFocus::Filter);
    f.click_text("ORDER BY");
    assert_eq!(f.app.table().unwrap().focus, TableFocus::Order);
    let (column, row) = f.locate_below("[Apply filters]", "id");
    f.click(column, row);
    assert_eq!(f.app.table().unwrap().focus, TableFocus::Grid);
}

#[test]
fn f_and_o_in_the_grid_focus_the_fields() {
    let (mut f, _) = Fixture::recorded(Recorder {
        rows: 5,
        ..Recorder::default()
    });
    f.open_table("users");
    f.grid();
    f.code(KeyCode::Char('f'));
    assert_eq!(f.app.table().unwrap().focus, TableFocus::Filter);
    f.code(KeyCode::Esc);
    assert_eq!(f.app.table().unwrap().focus, TableFocus::Grid);
    f.code(KeyCode::Char('o'));
    assert_eq!(f.app.table().unwrap().focus, TableFocus::Order);
    // The keys are text in a field.
    f.type_text("fosm");
    assert_eq!(f.app.table().unwrap().order.text(), "fosm");
}

#[test]
fn tab_moves_between_the_fields_when_the_list_is_closed() {
    let (mut f, _) = Fixture::recorded(Recorder {
        rows: 5,
        ..Recorder::default()
    });
    f.open_table("users");
    f.focus_filter();
    f.code(KeyCode::Tab);
    assert_eq!(f.app.table().unwrap().focus, TableFocus::Order);
    f.press(KeyEvent::new(KeyCode::BackTab, KeyModifiers::SHIFT));
    assert_eq!(f.app.table().unwrap().focus, TableFocus::Filter);
}

#[test]
fn a_paste_writes_one_line_in_the_focused_field() {
    let (mut f, recorder) = Fixture::recorded(Recorder {
        rows: 5,
        ..Recorder::default()
    });
    f.open_table("users");
    f.focus_filter();
    f.app.on_event(Event::Paste("a = 1\nAND b = 2".to_owned()));
    assert_eq!(f.app.table().unwrap().filter.text(), "a = 1 AND b = 2");
    assert_eq!(recorder.count(), 1);
}

#[test]
fn a_text_with_two_statements_leaves_an_empty_grid_and_the_reason() {
    let (mut f, recorder) = Fixture::recorded(Recorder {
        rows: 5,
        ..Recorder::default()
    });
    f.open_table("users");
    f.type_filter("1 = 1; DROP TABLE users");
    f.code(KeyCode::Enter);
    assert_eq!(recorder.count(), 1, "nothing reaches the database");
    assert_eq!(f.rows_loaded(), 0);
    f.assert_sees("must stay in one statement");
    f.assert_not_sees("name0");
    // The fields stay open for a correction.
    assert_eq!(f.app.table().unwrap().focus, TableFocus::Filter);
    for _ in 0.."; DROP TABLE users".len() {
        f.code(KeyCode::Backspace);
    }
    f.apply();
    assert_eq!(f.rows_loaded(), 5);
    f.assert_not_sees("must stay in one statement");
}

#[test]
fn a_failed_filter_clears_the_grid_and_shows_the_error() {
    let (mut f, recorder) = Fixture::recorded(Recorder {
        rows: 5,
        ..Recorder::default()
    });
    f.open_table("users");
    assert_eq!(f.rows_loaded(), 5);
    *recorder.fail_when.lock().unwrap() = Some("bad".to_owned());
    f.type_filter("bad");
    f.apply();
    assert_eq!(f.rows_loaded(), 0, "no data from the old query");
    f.assert_sees("syntax error near the filter");
    f.assert_not_sees("name0");
    assert_eq!(f.app.table().unwrap().focus, TableFocus::Filter);
    // A correction loads the table again.
    *recorder.fail_when.lock().unwrap() = None;
    f.apply();
    assert_eq!(f.rows_loaded(), 5);
    f.assert_not_sees("syntax error");
}

#[test]
fn an_apply_waits_for_the_load_in_progress() {
    let (mut f, recorder) = Fixture::recorded(Recorder {
        rows: 5,
        ..Recorder::default()
    });
    recorder.hold.store(true, Ordering::SeqCst);
    f.open_table_of(0, "users");
    f.pump_until(|_| recorder.count() == 1);
    assert!(f.app.table().unwrap().is_busy());
    f.type_filter("a = 1");
    f.code(KeyCode::Enter);
    f.assert_sees("load in progress");
    assert_eq!(recorder.count(), 1);
    recorder.release.notify_one();
    f.loaded();
    assert_eq!(f.rows_loaded(), 5);
}

#[test]
fn the_list_offers_the_columns_of_the_table_and_tab_accepts_without_a_query() {
    let (mut f, recorder) = Fixture::recorded(Recorder {
        rows: 5,
        ..Recorder::default()
    });
    f.open_table("users");
    f.type_filter("cre");
    f.assert_sees("created_at");
    f.code(KeyCode::Tab);
    assert_eq!(f.app.table().unwrap().filter.text(), "created_at");
    assert_eq!(
        f.app.table().unwrap().focus,
        TableFocus::Filter,
        "Tab accepted the suggestion"
    );
    assert_eq!(recorder.count(), 1, "accepting asks nothing");
}

#[test]
fn a_function_in_a_filter_keeps_the_cursor_inside_without_a_query() {
    let (mut f, recorder) = Fixture::recorded(Recorder {
        rows: 5,
        ..Recorder::default()
    });
    f.open_table("users");
    f.type_filter("LOW");
    f.code(KeyCode::Tab);
    assert_eq!(f.app.table().unwrap().filter.text(), "LOWER()");
    assert_eq!(f.app.table().unwrap().filter.byte_cursor(), 6);
    f.code(KeyCode::Char('n'));
    assert_eq!(f.app.table().unwrap().filter.text(), "LOWER(n)");
    assert_eq!(recorder.count(), 1);
}

#[test]
fn a_function_in_an_order_field_reuses_its_parentheses() {
    let (mut f, recorder) = Fixture::recorded(Recorder {
        rows: 5,
        ..Recorder::default()
    });
    f.open_table("users");
    f.type_order("(name)");
    f.code(KeyCode::Home);
    for c in "LOW".chars() {
        f.code(KeyCode::Char(c));
    }
    f.code(KeyCode::Tab);
    assert_eq!(f.app.table().unwrap().order.text(), "LOWER(name)");
    assert_eq!(f.app.table().unwrap().order.byte_cursor(), 6);
    assert_eq!(recorder.count(), 1);
}

#[test]
fn enter_applies_the_typed_text_and_does_not_accept_the_highlighted_suggestion() {
    let (mut f, recorder) = Fixture::recorded(Recorder {
        rows: 5,
        ..Recorder::default()
    });
    f.open_table("users");
    f.type_filter("cre");
    assert!(f.app.table().unwrap().list.is_some());
    f.apply();
    assert!(
        recorder.statements()[1].contains("\nWHERE cre\n"),
        "{:?}",
        recorder.statements()
    );
    assert_eq!(f.app.table().unwrap().filter.text(), "cre");
}

#[test]
fn the_order_field_has_its_own_list_and_escape_closes_the_list_first() {
    let (mut f, _) = Fixture::recorded(Recorder {
        rows: 5,
        ..Recorder::default()
    });
    f.open_table("users");
    f.type_order("em");
    assert!(f.app.table().unwrap().list.is_some());
    f.assert_sees("email");
    f.code(KeyCode::Esc);
    assert!(f.app.table().unwrap().list.is_none());
    assert_eq!(
        f.app.table().unwrap().focus,
        TableFocus::Order,
        "the first Esc closed the list"
    );
    f.code(KeyCode::Esc);
    assert_eq!(f.app.table().unwrap().focus, TableFocus::Grid);
}

#[test]
fn control_space_opens_the_list_without_a_prefix() {
    let (mut f, _) = Fixture::recorded(Recorder {
        rows: 5,
        ..Recorder::default()
    });
    f.open_table("users");
    f.focus_filter();
    f.press(KeyEvent::new(KeyCode::Char(' '), KeyModifiers::CONTROL));
    f.assert_sees("name");
    assert!(f.app.table().unwrap().list.is_some());
}

// ---------------------------------------------------------------------------
// Sorting.

#[test]
fn a_header_click_sorts_at_once_and_keeps_the_applied_filter_not_the_draft() {
    let (mut f, recorder) = Fixture::recorded_database_sort(Recorder {
        rows: 5,
        ..Recorder::default()
    });
    f.open_table("users");
    f.type_filter("a = 1");
    f.apply();
    // A draft that nobody applied.
    f.focus_filter();
    f.type_text(" AND draft = 2");
    let (column, row) = f.locate_below("[Apply filters]", "name");
    f.click(column, row);
    f.loaded();
    let statements = recorder.statements();
    assert_eq!(
        statements.last().unwrap(),
        "SELECT * FROM \"public\".\"users\"\nWHERE a = 1\nORDER BY name ASC\nLIMIT 101 OFFSET 0",
        "{statements:?}"
    );
    let tab = f.app.table().unwrap();
    assert_eq!(tab.order.text(), "name ASC", "the field shows the order");
    assert_eq!(
        tab.filter.text(),
        "a = 1 AND draft = 2",
        "the draft stays a draft"
    );
    assert_eq!(tab.applied_filter(), "a = 1");
}

#[test]
fn clicking_the_same_header_again_reverses_and_then_removes_the_order() {
    let (mut f, recorder) = Fixture::recorded_database_sort(Recorder {
        rows: 5,
        ..Recorder::default()
    });
    f.open_table("users");
    let (column, row) = f.locate_below("[Apply filters]", "name");
    f.click(column, row);
    f.loaded();
    assert!(
        recorder
            .statements()
            .last()
            .unwrap()
            .contains("ORDER BY name ASC"),
        "{:?}",
        recorder.statements()
    );

    // The next press goes to another cell of the header: two presses on one cell are
    // a double click, which counts as one press.
    f.click_header_again(column, row);
    f.loaded();
    assert!(
        recorder
            .statements()
            .last()
            .unwrap()
            .contains("ORDER BY name DESC"),
        "{:?}",
        recorder.statements()
    );

    let (column, row) = f.locate_below("[Apply filters]", "name");
    f.click(column, row);
    f.loaded();
    assert!(!recorder.statements().last().unwrap().contains("ORDER BY"));
    assert_eq!(f.app.table().unwrap().order.text(), "");
}

#[test]
fn a_memory_order_with_more_pages_tells_that_it_orders_the_loaded_rows() {
    let (mut f, recorder) = Fixture::recorded(Recorder {
        rows: 250,
        ..Recorder::default()
    });
    f.open_table("users");
    f.grid();
    let reads = recorder.statements().len();
    f.code(KeyCode::Char('s'));
    let tab = f.app.table().unwrap();
    assert_eq!(recorder.statements().len(), reads, "no new read");
    assert_eq!(
        tab.message.as_ref().map(|message| message.text.as_str()),
        Some(sqln::ui::text::SORT_LOADED_ROWS)
    );
}

#[test]
fn the_s_key_sorts_by_the_current_column() {
    let (mut f, recorder) = Fixture::recorded_database_sort(Recorder {
        rows: 5,
        ..Recorder::default()
    });
    f.open_table("users");
    f.grid();
    f.code(KeyCode::Right);
    f.code(KeyCode::Char('s'));
    f.loaded();
    assert!(
        recorder
            .statements()
            .last()
            .unwrap()
            .contains("ORDER BY name ASC")
    );
}

#[test]
fn the_warning_about_the_order_shows_until_an_order_is_applied() {
    let (mut f, _) = Fixture::recorded(Recorder {
        rows: 5,
        ..Recorder::default()
    });
    f.open_table("users");
    f.assert_sees("No ORDER BY: pages can repeat or skip rows.");
    f.type_order("id");
    f.apply();
    f.assert_not_sees("No ORDER BY");
    f.type_order("");
    f.focus_filter();
    f.code(KeyCode::Tab);
    f.code(KeyCode::Backspace);
    f.code(KeyCode::Backspace);
    f.apply();
    f.assert_sees("No ORDER BY");
}

fn filter_with_list(keys: SuggestionKeys) -> (Fixture, Arc<Recorder>) {
    let recorder = Arc::new(Recorder {
        rows: 5,
        ..Recorder::default()
    });
    let options = Options {
        connector: Some(Arc::new(RecordingConnector(recorder.clone()))),
        label: Some("server".to_owned()),
        suggestion_keys: keys,
        ..Options::default()
    };
    let mut f = Fixture::start(options);
    f.open_table("users");
    f.type_filter("na");
    f.pump_until(|f| f.app.table().unwrap().list.is_some());
    (f, recorder)
}

#[test]
fn by_default_enter_applies_the_filter_without_the_suggestion() {
    let (mut f, recorder) = filter_with_list(SuggestionKeys::Tab);
    f.assert_sees("Enter apply");
    assert!(!f.screen().contains("Enter new line"), "{}", f.screen());
    let before = recorder.count();
    f.code(KeyCode::Enter);
    f.pump_until(|_| recorder.count() > before);
    assert!(recorder.statements().last().unwrap().contains("WHERE na"));
}

#[test]
fn the_enter_choice_accepts_in_the_filter_and_the_next_enter_applies_it() {
    let (mut f, recorder) = filter_with_list(SuggestionKeys::Enter);
    f.assert_sees("Enter accept");
    let before = recorder.count();
    f.code(KeyCode::Enter);
    assert_eq!(f.app.table().unwrap().filter.text(), "name");
    assert_eq!(recorder.count(), before, "the acceptance runs no query");
    f.code(KeyCode::Enter);
    f.pump_until(|_| recorder.count() > before);
    assert!(recorder.statements().last().unwrap().contains("WHERE name"));
}

#[test]
fn the_enter_choice_keeps_tab_for_the_next_field_of_the_filter() {
    let (mut f, _) = filter_with_list(SuggestionKeys::Enter);
    f.assert_sees("Tab next field");
    f.code(KeyCode::Tab);
    let tab = f.app.table().unwrap();
    assert_eq!(tab.focus, TableFocus::Order);
    assert_eq!(tab.filter.text(), "na");
}

fn lazy_filter(fail_columns: bool) -> (Fixture, Arc<Recorder>) {
    let recorder = Arc::new(Recorder {
        rows: 5,
        lazy_columns: true,
        fail_columns,
        ..Recorder::default()
    });
    let options = Options {
        connector: Some(Arc::new(RecordingConnector(recorder.clone()))),
        label: Some("server".to_owned()),
        ..Options::default()
    };
    let mut f = Fixture::start(options);
    f.open_table("users");
    f.type_filter("users.");
    f.pump_until(|f| {
        f.screen_at(80, 24)
            .contains("Reading the columns of users.")
    });
    (f, recorder)
}

#[test]
fn the_filter_shows_a_note_until_the_columns_arrive() {
    let (mut f, recorder) = lazy_filter(false);
    assert!(f.app.table().unwrap().list.is_none());
    recorder.columns_release.notify_one();
    f.pump_until(|f| f.app.table().unwrap().list.is_some());
    let screen = f.screen_at(80, 24);
    assert!(!screen.contains("Reading the columns"), "{screen}");
    assert!(screen.contains("name"), "{screen}");
}

#[test]
fn a_failed_column_read_ends_the_note_and_gives_the_reason() {
    let (mut f, recorder) = lazy_filter(true);
    recorder.columns_release.notify_one();
    f.pump_until(|f| !f.screen_at(80, 24).contains("Reading the columns"));
    f.assert_sees("The columns are not available.");
    assert!(f.app.table().unwrap().list.is_none());
}

#[test]
fn escape_closes_the_note_of_the_filter() {
    let (mut f, recorder) = lazy_filter(false);
    f.code(KeyCode::Esc);
    assert!(!f.screen_at(80, 24).contains("Reading the columns"));
    recorder.columns_release.notify_one();
    f.pump_until(|f| {
        let catalog = f.app.connections()[0].catalog().unwrap();
        let (_, users) = catalog.relation(Some("public"), "users").unwrap();
        users.columns != Columns::NotLoaded
    });
    assert!(
        f.app.table().unwrap().list.is_none(),
        "Esc ended the request"
    );
}

#[test]
fn a_refused_filter_gives_no_query_for_the_export_of_all_rows() {
    let (mut f, recorder) = Fixture::recorded(Recorder {
        rows: 5,
        ..Recorder::default()
    });
    f.open_table("users");
    f.type_filter("1=1; DELETE FROM users");
    f.apply();
    assert_eq!(recorder.count(), 1, "the refused text sends nothing");
    f.assert_sees("must stay in one statement");
    // The export of all rows reads with the same text, so it is refused too.
    let tab = f.app.table().unwrap();
    assert_eq!(tab.read_sql(Dialect::Postgres), None);
}
