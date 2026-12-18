//! Structure tabs.

use super::*;

#[test]
fn i_on_a_table_shows_its_columns_in_a_new_tab() {
    let mut f = structure_files("structure-table");
    f.structure_of_table("items");
    assert!(!f.app.navigator_focused());
    f.assert_sees("items (structure)");
    f.assert_sees("nullable");
    f.assert_sees("INTEGER");
    f.assert_sees("none");
    assert_eq!(f.first_column(), ["id", "owner", "label"]);
}

#[test]
fn a_structure_tab_has_no_filter_fields_and_a_reload_button() {
    let (mut f, _) = Fixture::recorded(Recorder::default());
    f.structure_of_table("users");
    f.assert_not_sees("WHERE");
    f.assert_not_sees("ORDER BY");
    f.assert_sees("Reload");
}

#[test]
fn a_second_i_selects_the_open_structure_tab() {
    let (mut f, recorder) = Fixture::recorded(Recorder::default());
    f.structure_of_table("users");
    let reads = recorder.count();
    f.structure_of_table("users");
    assert_eq!(f.app.tables().len(), 1);
    assert_eq!(recorder.count(), reads);
}

#[test]
fn the_rows_and_the_structure_of_a_table_are_two_tabs() {
    let (mut f, _) = Fixture::recorded(Recorder {
        rows: 3,
        ..Recorder::default()
    });
    f.open_table("users");
    f.structure_of_table("users");
    assert_eq!(f.app.tables().len(), 2);
    f.assert_sees("users (table)");
    f.assert_sees("users (structure)");
    f.open_table("users");
    assert_eq!(f.app.tables().len(), 2);
    assert!(f.app.table().unwrap().structure.is_none());
}

#[test]
fn i_on_the_grid_of_a_table_shows_its_structure() {
    let mut f = structure_files("structure-grid");
    f.open_table("items");
    f.code(KeyCode::Char('i'));
    f.loaded();
    assert_eq!(f.app.tables().len(), 2);
    assert_eq!(f.first_column(), ["id", "owner", "label"]);
}

#[test]
fn i_in_a_structure_tab_opens_no_other_tab() {
    let (mut f, _) = Fixture::recorded(Recorder::default());
    f.structure_of_table("users");
    f.code(KeyCode::Char('i'));
    assert_eq!(f.app.tables().len(), 1);
}

#[test]
fn the_keys_of_the_results_change_the_section_and_read_it() {
    let mut f = structure_files("structure-sections");
    f.structure_of_table("items");
    assert_eq!(f.section(), Some(Section::Columns));
    f.assert_sees("Foreign keys");

    f.code(KeyCode::Char(']'));
    f.loaded();
    assert_eq!(f.section(), Some(Section::Indexes));
    assert_eq!(f.first_column(), ["items_label"]);

    f.code(KeyCode::Char(']'));
    f.loaded();
    assert_eq!(f.section(), Some(Section::ForeignKeys));
    f.assert_sees("owners (id)");

    f.code(KeyCode::Char('['));
    f.loaded();
    assert_eq!(f.section(), Some(Section::Indexes));
}

#[test]
fn a_click_on_a_section_reads_it() {
    let mut f = structure_files("structure-click");
    f.structure_of_table("items");
    f.click_text("Foreign keys");
    f.loaded();
    assert_eq!(f.section(), Some(Section::ForeignKeys));
    f.assert_sees("owners (id)");
}

#[test]
fn a_source_without_statistics_keeps_the_old_sections() {
    let mut f = structure_files("structure-no-statistics");
    f.structure_of_table("items");
    f.assert_not_sees("Statistics");
    for expected in [Section::Indexes, Section::ForeignKeys, Section::Columns] {
        f.code(KeyCode::Char(']'));
        f.loaded();
        assert_eq!(f.section(), Some(expected));
    }
    f.assert_not_sees("Statistics");
}

#[test]
fn a_source_with_statistics_turns_through_four_sections() {
    let (mut f, recorder) = Fixture::recorded(Recorder::default());
    f.structure_of_table("users");
    f.assert_sees("Statistics");
    assert_eq!(f.section(), Some(Section::Columns));
    for expected in [Section::Indexes, Section::ForeignKeys, Section::Statistics] {
        f.code(KeyCode::Char(']'));
        f.loaded();
        assert_eq!(f.section(), Some(expected));
    }
    let statistics = recorder.statements();
    let statistics = statistics
        .iter()
        .rev()
        .find(|sql| sql.contains("LIMIT"))
        .unwrap();
    assert!(statistics.contains("pg_stat_user_tables"), "{statistics}");
    f.code(KeyCode::Char(']'));
    f.loaded();
    assert_eq!(f.section(), Some(Section::Columns));
}

#[test]
fn a_section_cannot_change_during_a_read() {
    let (mut f, recorder) = Fixture::recorded(Recorder::default());
    recorder.hold.store(true, Ordering::SeqCst);
    crate::common::select_row(&mut f.app, 0, &[RowKind::Table], "users");
    f.code(KeyCode::Char('i'));
    f.pump_until(|f| f.app.table().is_some_and(|tab| tab.is_busy()));
    f.code(KeyCode::Char(']'));
    assert_eq!(f.section(), Some(Section::Columns));
    recorder.hold.store(false, Ordering::SeqCst);
    recorder.release.notify_one();
    f.loaded();
}

#[test]
fn i_on_a_column_shows_the_structure_of_its_table() {
    let mut f = structure_files("structure-column");
    crate::common::select_row(&mut f.app, 0, &[RowKind::Table], "items");
    f.code(KeyCode::Right);
    f.pump_until(|f| {
        let connections = f.app.connections();
        let rows = f.app.navigator().rows(connections);
        rows.iter().any(|row| row.kind == RowKind::Column)
    });
    f.code(KeyCode::Down);
    f.code(KeyCode::Char('i'));
    f.loaded();
    f.assert_sees("items (structure)");
}

#[test]
fn i_on_a_schema_lists_the_columns_of_each_table_without_sections() {
    let mut f = structure_files("structure-schema");
    f.structure_of(&[RowKind::Schema], "main");
    f.assert_sees("main (structure)");
    f.assert_not_sees("Foreign keys");
    assert_eq!(f.section(), None);
    let tab = f.app.table().unwrap();
    assert_eq!(tab.structure.as_ref().unwrap().scope, Scope::Schema);
    assert_eq!(tab.loaded(), 4);
    f.assert_sees("owners");
    f.assert_sees("items");
}

#[test]
fn i_on_a_connection_lists_the_columns_of_each_schema() {
    let mut f = structure_files("structure-connection");
    let name = f.app.connections()[0].name.clone();
    f.structure_of(&[RowKind::Connection], &name);
    let tab = f.app.table().unwrap();
    assert_eq!(tab.structure.as_ref().unwrap().scope, Scope::Connection);
    assert_eq!(tab.loaded(), 4);
    assert_eq!(first_cell(&f), "main");
}

#[test]
fn the_keys_of_the_results_change_the_page_of_a_schema() {
    let (mut f, recorder) = Fixture::recorded(Recorder {
        rows: 250,
        ..Recorder::default()
    });
    f.structure_of(&[RowKind::Schema], "public");
    assert_eq!(f.rows_loaded(), 100);
    f.code(KeyCode::Char(']'));
    f.loaded();
    assert_eq!(f.rows_loaded(), 200);
    assert_eq!(page_of(&recorder.statements()[1]), (101, 100));
}

#[test]
fn a_structure_tab_reads_again_with_the_reload_button() {
    let (mut f, recorder) = Fixture::recorded(Recorder::default());
    f.structure_of_table("users");
    let reads = recorder.count();
    f.click_text("Reload");
    f.loaded();
    assert_eq!(recorder.count(), reads + 1);
}

#[test]
fn the_hints_of_a_structure_tab_name_the_section() {
    let (mut f, _) = Fixture::recorded(Recorder {
        rows: 3,
        ..Recorder::default()
    });
    f.structure_of_table("users");
    f.assert_sees("] section");
    f.assert_not_sees("i struct");
    f.assert_not_sees("where");
}

#[test]
fn the_hints_of_a_table_put_common_grid_actions_first() {
    let (mut f, _) = Fixture::recorded(Recorder {
        rows: 3,
        ..Recorder::default()
    });
    f.open_table("users");
    let hints = f.hints_at(80);
    assert!(
        hints.starts_with("Ctrl+C copy  Enter value  Ctrl+F find  f where  s sort"),
        "{hints}"
    );
    assert!(hints.ends_with("Ctrl+P commands"), "{hints}");
    let hints = f.hints_at(160);
    assert!(hints.contains("i struct"), "{hints}");
    assert!(hints.contains("I import"), "{hints}");
}

#[test]
fn statistics_supports_mouse_and_minimum_size_in_both_modes() {
    for mode in [KeyboardMode::Conventional, KeyboardMode::Vim] {
        let (mut f, _) = Fixture::recorded_in(Recorder::default(), Settings::default(), mode);
        f.structure_of_table("users");
        let screen = f.screen_at(80, 24);
        assert!(screen.contains("Statistics"), "{screen}");
        f.click_text("Statistics");
        f.loaded();
        assert_eq!(f.section(), Some(Section::Statistics));
        let screen = f.screen_at(80, 24);
        assert!(screen.contains("Statistics"), "{screen}");
        f.code(KeyCode::Char(']'));
        f.loaded();
        assert_eq!(f.section(), Some(Section::Columns));
    }
}

#[test]
fn the_row_of_sections_fits_the_smallest_screen() {
    let mut f = structure_files("structure-small");
    f.structure_of_table("items");
    let screen = f.screen_at(80, 24);
    assert!(screen.contains("Foreign keys"), "{screen}");
    assert!(screen.contains("nullable"), "{screen}");
}

#[test]
fn the_title_of_a_connection_does_not_repeat_its_name() {
    let (mut f, _) = Fixture::recorded(Recorder::default());
    f.structure_of(&[RowKind::Connection], "server");
    f.assert_sees("server · all schemas · structure");
}

#[test]
fn the_help_of_a_structure_tab_lists_only_the_keys_that_act() {
    let (mut f, _) = Fixture::recorded(Recorder::default());
    f.structure_of_table("users");
    f.code(KeyCode::F(1));
    for _ in sqln::ui::text::GUIDE {
        f.code(KeyCode::Tab);
    }
    let screen = f.screen_at(100, 70);
    assert!(screen.contains("Next section"), "{screen}");
    assert!(!screen.contains("Next page of rows"), "{screen}");
    assert!(!screen.contains("Edit the WHERE filter"), "{screen}");
    assert!(!screen.contains("Show the structure"), "{screen}");
}

#[test]
fn the_help_of_a_table_tab_lists_the_structure_key() {
    let (mut f, _) = Fixture::recorded(Recorder::default());
    f.open_table("users");
    f.code(KeyCode::F(1));
    for _ in sqln::ui::text::GUIDE {
        f.code(KeyCode::Tab);
    }
    let screen = f.screen_at(100, 70);
    assert!(screen.contains("Next page of rows"), "{screen}");
    assert!(
        screen.contains("Show the structure of the table"),
        "{screen}"
    );
}

#[test]
fn the_palette_opens_the_structure_of_the_table_on_screen() {
    let (mut f, _) = Fixture::recorded(Recorder::default());
    f.open_table("users");
    f.press(ctrl('p'));
    f.type_text("structure of the table");
    f.code(KeyCode::Enter);
    f.loaded();
    f.assert_sees("users (structure)");

    f.press(ctrl('p'));
    f.assert_not_sees("Show the structure of the table");
}

#[test]
fn a_redis_source_refuses_the_structure_with_a_reason() {
    let (mut f, recorder) = Fixture::recorded(Recorder {
        redis: true,
        ..Recorder::default()
    });
    crate::common::select_row(&mut f.app, 0, &[RowKind::Schema], "public");
    f.code(KeyCode::Char('i'));
    assert!(f.app.tables().is_empty());
    assert_eq!(recorder.count(), 0);
    f.assert_sees(sqln::ui::text::STRUCTURE_REFUSED);
}

#[test]
fn a_key_of_redis_refuses_the_structure_in_its_grid() {
    let (mut f, _) = Fixture::recorded(Recorder {
        redis: true,
        ..Recorder::default()
    });
    f.open_table("users");
    f.assert_not_sees("i struct");
    f.code(KeyCode::Char('i'));
    assert_eq!(f.app.tables().len(), 1);
    f.assert_sees(sqln::ui::text::STRUCTURE_REFUSED);
}

#[test]
fn a_structure_grid_orders_its_loaded_rows_in_each_mode() {
    for mode in [HeaderSort::Memory, HeaderSort::Database] {
        let mut f =
            Fixture::sqlite_sorted("structure-sort", STRUCTURE_SETUP, Settings::default(), mode);
        f.structure_of_table("items");
        f.code(KeyCode::Char('s'));
        assert_eq!(f.first_column(), ["id", "label", "owner"], "{mode:?}");
        assert!(!f.app.table().unwrap().is_busy(), "no new read");
    }
}
