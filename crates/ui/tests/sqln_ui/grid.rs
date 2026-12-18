// Tests of the grid data without a screen: row search, column widths, and large values.

use std::time::{Duration, Instant};

use sqln_core::grid::json::{FORMAT_LIMIT, pretty};
use sqln_core::grid::{
    Budget, GridView, Reservation, ResultTable, Row, RowSearch, RowWriter, Value,
};
use sqln_exec::exec::{ExecEvent, Flow, ResultSink, SinkEvent, StatementKey};
use sqln_ui::result::ResultTab;
use sqln_ui::ui::wrap::{Content, WrappedText};

fn text(value: &str) -> Value<'_> {
    Value::Text(value)
}

fn row(values: &[&str]) -> Row {
    values.iter().map(|value| text(value)).collect()
}

fn table(rows: &[&[&str]]) -> ResultTable {
    let columns = rows[0]
        .iter()
        .enumerate()
        .map(|(index, _)| format!("c{index}"))
        .collect();
    let mut table = ResultTable::new(columns);
    table.append(rows.iter().map(|values| row(values)).collect(), 0);
    table
}

fn later() -> Instant {
    Instant::now() + Duration::from_secs(60)
}

fn search(
    table: &ResultTable,
    query: &str,
    origin: (usize, usize),
) -> (RowSearch, Option<(usize, usize)>) {
    let mut search = RowSearch::new(origin);
    search.push_str(query);
    let first = search.scan(table, later());
    (search, first)
}

#[test]
fn row_selection_replaces_the_previous_range_and_includes_every_column() {
    let table = table(&[&["a", "b", "c"], &["d", "e", "f"]]);
    let mut view = GridView::default();
    view.select_all(&table);
    view.select_row(1, &table);
    let range = view.selection(&table).unwrap();
    assert_eq!(
        (range.top, range.bottom, range.left, range.right),
        (1, 1, 0, 2)
    );
    assert_eq!(view.copy(&table).as_deref(), Some("d\te\tf\n"));
    let before = view;
    view.select_row(2, &table);
    assert_eq!(view, before);
    view.select_row(0, &ResultTable::new(vec!["a".into()]));
    assert_eq!(view, before);
    view.select_row(0, &ResultTable::new(Vec::new()));
    assert_eq!(view, before);

    let table = self::table(&[&["only"]]);
    view.select_row(0, &table);
    assert!(view.selection(&table).is_some());
    assert_eq!(view.copy(&table).as_deref(), Some("only\n"));
}

#[test]
fn row_number_targets_use_the_visible_rows_and_ignore_headers_and_empty_space() {
    use ratatui::layout::Rect;
    use sqln_ui::ui::{grid_cell_at, grid_row_number_at};

    let mut result = ResultTab::new(1, vec!["a".into(), "b".into()]);
    result
        .table
        .append((0..12).map(|_| row(&["a", "b"])).collect(), 0);
    result.view.top = 10;
    result.view.left = 1;
    let area = Rect::new(7, 3, 40, 8);
    assert_eq!(grid_row_number_at(&result, area, 7, 4), Some(10));
    assert_eq!(grid_row_number_at(&result, area, 8, 5), Some(11));
    assert_eq!(grid_cell_at(&result, area, 12, 4), Some((10, 1)));
    for (column, row) in [(6, 4), (9, 4), (10, 4), (12, 4), (7, 3), (7, 6), (7, 11)] {
        assert_eq!(grid_row_number_at(&result, area, column, row), None);
    }
    for width in 0..=3 {
        assert_eq!(
            grid_row_number_at(&result, Rect { width, ..area }, 7, 4),
            None
        );
    }
    result.table.rows.clear();
    assert_eq!(grid_row_number_at(&result, area, 7, 4), None);
}

#[test]
fn the_scroll_bar_column_is_out_of_every_grid_target() {
    use ratatui::layout::Rect;
    use sqln_ui::ui::{column_edge_at, grid_cell_at, header_column_at};

    let mut result = ResultTab::new(1, vec!["a".into()]);
    result.table.append(vec![row(&["a"])], 0);
    result.table.set_width(0, 100);
    // The column fills the body, so its end is the scroll bar column, the last one.
    let area = Rect::new(0, 0, 20, 5);
    assert_eq!(grid_cell_at(&result, area, 18, 1), Some((0, 0)));
    assert_eq!(grid_cell_at(&result, area, 19, 1), None);
    assert_eq!(header_column_at(&result, area, 18, 0), Some(0));
    assert_eq!(header_column_at(&result, area, 19, 0), None);
    // The edge stays there, so a drag can narrow the column.
    assert_eq!(column_edge_at(&result, area, 19, 0), Some(0));
}

#[test]
fn the_search_ignores_case_and_reads_each_column() {
    let table = table(&[&["alpha", "BETA"], &["gamma", "Ação"], &["delta", "beta"]]);
    let (found, first) = search(&table, "beta", (0, 0));
    assert_eq!(first, Some((0, 1)));
    assert_eq!(found.total(), 2);
    assert!(found.is_match(2, 1));
    assert!(!found.is_match(1, 1));

    let (found, first) = search(&table, "AÇÃO", (0, 0));
    assert_eq!(first, Some((1, 1)));
    assert_eq!(found.total(), 1);
}

#[test]
fn the_search_reads_every_value_kind() {
    let mut table = ResultTable::new(vec!["a".into(), "b".into(), "c".into()]);
    let row: Row = [
        Value::Null,
        Value::Number("12345"),
        Value::binary(&[0xFF, 0xAB]),
    ]
    .into_iter()
    .collect();
    table.append(vec![row], 0);
    assert_eq!(search(&table, "null", (0, 0)).1, Some((0, 0)));
    assert_eq!(search(&table, "234", (0, 0)).1, Some((0, 1)));
    assert_eq!(search(&table, "0xffab", (0, 0)).1, Some((0, 2)));
}

#[test]
fn the_search_finds_a_value_past_the_visible_part() {
    let long = format!("{}needle", "x".repeat(10_000));
    let table = table(&[&[long.as_str()]]);
    assert_eq!(search(&table, "NEEDLE", (0, 0)).0.total(), 1);
}

#[test]
fn an_empty_query_does_no_work_and_a_miss_reports_no_position() {
    let table = table(&[&["a"], &["b"]]);
    let (found, first) = search(&table, "", (0, 0));
    assert_eq!(first, None);
    assert!(!found.has_work(&table));

    let (mut found, first) = search(&table, "zzz", (0, 0));
    assert_eq!(first, None);
    assert_eq!((found.position(), found.total()), (0, 0));
    assert!(!found.is_partial(&table));
    assert_eq!(found.advance(true), None);
    assert_eq!(found.advance(false), None);
}

#[test]
fn the_first_result_is_at_or_after_the_cursor() {
    let table = table(&[&["a", "x"], &["a", "x"], &["x", "a"]]);
    assert_eq!(search(&table, "a", (1, 0)).1, Some((1, 0)));
    assert_eq!(search(&table, "a", (1, 1)).1, Some((2, 1)));
}

#[test]
fn without_a_result_after_the_cursor_the_search_uses_the_first_one() {
    let table = table(&[&["a"], &["b"], &["b"]]);
    assert_eq!(search(&table, "a", (2, 0)).1, Some((0, 0)));
}

#[test]
fn the_results_wrap_in_both_directions() {
    let table = table(&[&["a"], &["b"], &["a"]]);
    let (mut found, _) = search(&table, "a", (0, 0));
    assert_eq!(found.position(), 1);
    assert_eq!(found.advance(true), Some((2, 0)));
    assert_eq!(found.position(), 2);
    assert!(found.is_current(2, 0));
    assert_eq!(found.advance(true), Some((0, 0)));
    assert_eq!(found.advance(false), Some((2, 0)));
}

#[test]
fn a_new_query_starts_again() {
    let table = table(&[&["ab"], &["ac"]]);
    let (mut found, _) = search(&table, "ab", (0, 0));
    assert_eq!(found.total(), 1);
    found.pop();
    assert_eq!(found.query(), "a");
    assert_eq!(found.total(), 0);
    assert!(found.has_work(&table));
    found.scan(&table, later());
    assert_eq!(found.total(), 2);
}

#[test]
fn an_expired_deadline_reads_one_row_and_the_work_continues() {
    let table = table(&[&["a"], &["a"], &["a"]]);
    let mut found = RowSearch::new((0, 0));
    found.push_str("a");
    found.scan(&table, Instant::now());
    assert_eq!(found.total(), 1);
    assert!(found.has_work(&table));
    assert!(found.is_partial(&table));
    found.scan(&table, later());
    assert_eq!(found.total(), 3);
    assert!(!found.is_partial(&table));
}

#[test]
fn rows_that_arrive_later_enter_the_search() {
    let mut table = table(&[&["a"]]);
    let (mut found, _) = search(&table, "a", (0, 0));
    assert!(!found.has_work(&table));
    table.append(vec![row(&["a"])], 0);
    assert!(found.has_work(&table));
    found.scan(&table, later());
    assert_eq!(found.total(), 2);
}

#[test]
fn the_list_of_results_has_a_limit() {
    let columns = (0..10).map(|index| format!("c{index}")).collect();
    let mut table = ResultTable::new(columns);
    let rows: Vec<Row> = (0..100_100).map(|_| row(&["a"; 10])).collect();
    table.append(rows, 0);
    let (found, _) = search(&table, "a", (0, 0));
    assert_eq!(found.total(), 1_000_000);
    assert!(!found.has_work(&table));
    assert!(found.is_partial(&table));
}

/// Values at each length where the head of a cell changes size.
#[test]
fn a_row_returns_each_kind_of_value_at_each_length() {
    let bytes = |length: usize| "a".repeat(length);
    for length in [0, 1, 30, 31, 32, 157, 158, 159, 16_414, 16_415, 2_097_182] {
        let text = bytes(length);
        let hex = vec![0xFF; length];
        let values = [
            Value::Text(&text),
            Value::Null,
            Value::Number(&text),
            Value::binary(text.as_bytes()),
            Value::binary(&hex),
            Value::Text("last"),
        ];
        let row: Row = values.into_iter().collect();
        assert_eq!(row.cells().collect::<Vec<_>>(), values, "{length}");
        assert_eq!(row.columns(), values.len(), "{length}");
        assert_eq!(row.get(5), Some(Value::Text("last")), "{length}");
        assert_eq!(row.get(6), None, "{length}");
    }
}

#[test]
fn a_row_keeps_text_of_many_bytes_and_each_value_kind_apart() {
    let row: Row = [
        Value::Text("ação 日本語 🦀"),
        Value::Number("1"),
        Value::Text("NULL"),
        Value::Null,
        Value::Text(""),
        Value::binary(b"text"),
        Value::binary(&[0xFF]),
        Value::binary(&[]),
    ]
    .into_iter()
    .collect();
    assert_eq!(row.get(0).unwrap().display(), "ação 日本語 🦀");
    assert!(matches!(row.get(1), Some(Value::Number("1"))));
    assert_ne!(row.get(2), row.get(3), "a text is not a NULL");
    assert_ne!(row.get(3), row.get(4), "an empty text is not a NULL");
    let binary = |column: usize| match row.get(column) {
        Some(Value::Binary(bytes)) => bytes,
        other => panic!("not binary: {other:?}"),
    };
    assert_eq!(binary(5).text(), Some("text"));
    assert_eq!(binary(6).text(), None);
    assert_eq!(&binary(6)[..], &[0xFF]);
    assert_eq!(binary(7).text(), Some(""), "no bytes are valid text");
}

#[test]
fn a_preallocated_row_has_the_predicted_cell_sizes_and_keeps_types() {
    for length in [0, 1, 30, 31, 32, 158, 159, 160, 16_414, 16_415, 65_536] {
        let text = "x".repeat(length);
        let values = [
            Value::Null,
            Value::Text(&text),
            Value::Number("42"),
            Value::binary(text.as_bytes()),
        ];
        let bytes = values.iter().copied().map(RowWriter::cell_bytes).sum();
        let mut writer = RowWriter::with_capacity(bytes);
        for value in values {
            writer.push(value);
        }
        let row = writer.into_row();
        assert_eq!(row.bytes(), bytes);
        assert_eq!(row.cells().collect::<Vec<_>>(), values);
    }
}

#[test]
fn a_writer_starts_each_row_empty() {
    let mut writer = RowWriter::default();
    let large = "a".repeat(100_000);
    for text in ["short", &large, "after"] {
        writer.push(Value::Text(text));
        let row = writer.finish();
        assert_eq!(row.cells().collect::<Vec<_>>(), [Value::Text(text)]);
    }
    assert_eq!(writer.finish(), Row::default());
}

#[test]
fn the_budget_counts_the_block_of_a_row_and_finds_a_value_above_the_limit() {
    let row: Row = [text("a"), text("bc")].into_iter().collect();
    assert_eq!(row.bytes(), 5, "a head and its value for each cell");
    let budget = Budget::new(size_of::<Row>() + 4);
    assert_eq!(budget.reserve(&row), Reservation::BudgetReached);
    let budget = Budget::new(1);
    assert_eq!(budget.reserve(&row), Reservation::ValueTooLarge);
}

#[test]
fn the_copy_of_a_row_with_fewer_cells_pads_with_nulls() {
    let mut table = ResultTable::new(vec!["a".into(), "b".into()]);
    let short: Row = vec![text("x")].into_iter().collect();
    table.append(vec![short], 0);
    assert_eq!(table.tsv(0, 0, 0, 1), "x\t\n");
}

#[test]
fn a_manual_width_stays_when_new_rows_arrive() {
    let mut table = ResultTable::new(vec!["a".into()]);
    assert_eq!(table.width(0), 4);
    table.resize(0, 2);
    assert_eq!(table.width(0), 6);
    table.append(vec![row(&["a long value of the column"])], 0);
    assert_eq!(table.width(0), 6);
    table.reset_width(0);
    assert_eq!(table.width(0), 26);
}

#[test]
fn the_width_has_limits() {
    let mut table = ResultTable::new(vec!["a".into()]);
    table.resize(0, -100);
    assert_eq!(table.width(0), 4);
    table.resize(0, 1000);
    assert_eq!(table.width(0), 200);
    table.resize(7, 1);
    table.reset_width(7);
}

#[test]
fn the_automatic_width_keeps_its_limit() {
    let table = table(&[&[&"x".repeat(100)]]);
    assert_eq!(table.width(0), 40);
}

#[test]
fn a_preview_is_the_start_of_the_display_text() {
    let values = [
        Value::Null,
        text("plain"),
        text("a\tb\nc"),
        text("日本語のテキスト"),
        Value::Number("12345"),
        Value::binary(&[0xFF, 0x00, 0xAB, 0x10]),
        Value::binary(b"text"),
    ];
    for value in values {
        let display = value.display();
        for width in [0, 1, 2, 3, 5, 8, 40] {
            let preview = value.preview(width);
            if matches!(value, Value::Null) {
                continue;
            }
            assert!(display.starts_with(&preview), "{display:?} {preview:?}");
        }
        assert_eq!(value.preview(100), display);
    }
}

#[test]
fn a_preview_of_a_large_value_reads_only_its_start() {
    let long = "x".repeat(50_000_000);
    let value = text(&long);
    let started = Instant::now();
    for _ in 0..1000 {
        assert_eq!(value.preview(40).len(), 40);
    }
    assert!(
        started.elapsed() < Duration::from_millis(500),
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn a_sink_that_nobody_finishes_returns_its_rows_to_the_budget() {
    let (events, _inbox) = tokio::sync::mpsc::channel::<ExecEvent>(8);
    let budget = std::sync::Arc::new(Budget::new(1 << 20));
    let key = StatementKey {
        console: 1,
        execution: 1,
        index: 0,
    };
    let mut sink = ResultSink::new(key, events, budget.clone(), 1000);
    sink.push_blocking(row(&["a value in the batch"]));
    assert!(budget.used() > 0);
    drop(sink);
    assert_eq!(budget.used(), 0);
}

fn rows_of(text: &str, width: usize) -> Vec<String> {
    let mut wrapped = WrappedText::new(text.to_owned());
    wrapped.set_width(width);
    let mut rows = Vec::new();
    while let Some(row) = wrapped.row(rows.len()) {
        rows.push(row.to_owned());
    }
    rows
}

#[test]
fn a_row_breaks_after_a_space_and_keeps_the_text() {
    assert_eq!(rows_of("one two three", 8), ["one two ", "three"]);
    assert_eq!(rows_of("one two", 7), ["one two"]);
    assert_eq!(rows_of("one two", 3), ["one", " ", "two"]);
}

#[test]
fn a_long_word_breaks_at_the_width() {
    assert_eq!(rows_of("abcdefgh", 3), ["abc", "def", "gh"]);
}

#[test]
fn line_breaks_start_new_rows_and_keep_empty_rows() {
    assert_eq!(rows_of("a\n\nb\n", 10), ["a", "", "b", ""]);
    assert_eq!(rows_of("", 10), [""]);
}

#[test]
fn wide_characters_stay_inside_the_width() {
    assert_eq!(rows_of("日本語テ", 5), ["日本", "語テ"]);
    assert_eq!(
        rows_of("日本", 1),
        ["日", "本"],
        "a wide character needs its own row"
    );
    assert_eq!(rows_of("ação", 2), ["aç", "ão"]);
}

#[test]
fn every_row_joins_back_to_the_text() {
    let text =
        "SELECT 'ação' FROM t;\n\tdois  espaços  日本語 and a_very_long_word_without_spaces\n";
    for width in 1..40 {
        let joined: String = rows_of(text, width).join("\n");
        let plain: String = joined.chars().filter(|c| *c != '\n').collect();
        let expected: String = text.chars().filter(|c| *c != '\n').collect();
        assert_eq!(plain, expected, "{width}");
    }
}

#[test]
fn a_new_width_reads_the_rows_again_and_the_last_row_limits_the_view() {
    let mut wrapped = WrappedText::new("abcdefgh".to_owned());
    wrapped.set_width(2);
    assert_eq!(wrapped.row(3), Some("gh"));
    assert_eq!(wrapped.row(4), None);
    assert_eq!(wrapped.last_row_at(50), 3);
    wrapped.set_width(4);
    assert_eq!(wrapped.row(1), Some("efgh"));
    assert_eq!(wrapped.last_row_at(50), 1);
    assert_eq!(wrapped.to_text(), "abcdefgh");
}

#[test]
fn a_row_of_a_large_text_reads_only_that_row() {
    let mut wrapped = WrappedText::new("x".repeat(100_000_000));
    wrapped.set_width(80);
    let started = Instant::now();
    for index in 0..30 {
        assert_eq!(wrapped.row(index).unwrap().len(), 80);
    }
    assert!(
        started.elapsed() < Duration::from_millis(100),
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn a_binary_value_keeps_its_bytes_and_shows_the_digits_of_each_row() {
    let bytes: Vec<u8> = (0..=255u8).collect();
    let expected: String = std::iter::once("0x".to_owned())
        .chain(bytes.iter().map(|byte| format!("{byte:02X}")))
        .collect();
    let mut wrapped = WrappedText::from_source(Content::Hex(bytes.into()));
    wrapped.set_width(7);
    let mut joined = String::new();
    let mut index = 0;
    while let Some(row) = wrapped.row(index) {
        assert!(row.len() <= 7, "row {index} holds {}", row.len());
        joined.push_str(row);
        index += 1;
    }
    assert_eq!(joined, expected);
    assert_eq!(wrapped.to_text(), expected);
}

#[test]
fn a_binary_value_reads_only_the_rows_on_screen() {
    let bytes = vec![0x5Au8; 64 * 1024 * 1024];
    let mut wrapped = WrappedText::from_source(Content::Hex(bytes.into()));
    wrapped.set_width(200);
    let started = Instant::now();
    for index in 0..30 {
        assert_eq!(wrapped.row(index).unwrap().len(), 200);
    }
    assert!(
        started.elapsed() < Duration::from_millis(50),
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn a_sink_drops_the_rows_after_the_stop_request() {
    let (events, _inbox) = tokio::sync::mpsc::channel::<ExecEvent>(8);
    let budget = std::sync::Arc::new(Budget::new(1 << 20));
    let key = StatementKey {
        console: 1,
        execution: 1,
        index: 0,
    };
    let mut sink = ResultSink::new(key, events, budget.clone(), 1000);
    sink.set_typed_columns_blocking(vec!["a".to_owned()], Vec::new());
    assert_eq!(sink.push_blocking(row(&["kept"])), Flow::Continue);
    let used = budget.used();

    sink.stop_token().cancel();
    assert_eq!(sink.push_blocking(row(&["dropped"])), Flow::Discard);
    assert_eq!(budget.used(), used);
    assert_eq!(sink.finish_blocking().0, 1);
}

#[test]
fn a_live_sink_keeps_the_rows_that_arrived_with_the_stop() {
    let (events, _inbox) = tokio::sync::mpsc::channel::<ExecEvent>(8);
    let budget = std::sync::Arc::new(Budget::new(1 << 20));
    let key = StatementKey {
        console: 1,
        execution: 1,
        index: 0,
    };
    let mut sink = ResultSink::new(key, events, budget, 1000);
    sink.live();
    sink.set_typed_columns_blocking(vec!["a".to_owned()], Vec::new());
    sink.stop_token().cancel();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    runtime.block_on(sink.push_received(row(&["received"])));
    assert_eq!(sink.push_blocking(row(&["later"])), Flow::Discard);
    assert_eq!(sink.finish_blocking().0, 1);
}

#[test]
fn json_keeps_the_order_of_the_keys_and_each_digit() {
    assert_eq!(
        pretty(r#"{"z":1,"a":12345678901234567890123.50,"z":2}"#).unwrap(),
        "{\n  \"z\": 1,\n  \"a\": 12345678901234567890123.50,\n  \"z\": 2\n}"
    );
}

#[test]
fn json_colors_classify_keys_strings_numbers_and_literals_without_changing_text() {
    use sqln_core::grid::json::{Highlights, Kind};
    let text =
        r#" {"b":-12345678901234567890123.50e+2,"a":"x \" : 日本 \\","b":[true,false,null]} "#;
    let highlights = Highlights::new(text).unwrap();
    let tokens: Vec<_> = highlights
        .in_range(0..text.len())
        .map(|(range, kind)| (&text[range], kind))
        .collect();
    assert_eq!(
        tokens,
        [
            (r#""b""#, Kind::Key),
            ("-12345678901234567890123.50e+2", Kind::Number),
            (r#""a""#, Kind::Key),
            (r#""x \" : 日本 \\""#, Kind::String),
            (r#""b""#, Kind::Key),
            ("true", Kind::Literal),
            ("false", Kind::Literal),
            ("null", Kind::Literal),
        ]
    );
}

#[test]
fn json_validation_reports_unicode_columns_and_limits() {
    use sqln_core::grid::json::{Validation, validation};
    match validation("{\"é\": }").unwrap() {
        Validation::Invalid {
            line,
            column,
            reason,
        } => {
            assert_eq!((line, column), (1, 7));
            assert!(!reason.is_empty());
        }
        other => panic!("{other:?}"),
    }
    assert!(matches!(validation("{}"), Some(Validation::Valid)));
    assert!(validation("plain text").is_none());
    assert!(matches!(
        validation(&format!("[\"{}\"]", "x".repeat(FORMAT_LIMIT))),
        Some(Validation::TooLarge)
    ));
}

#[test]
fn json_colors_clip_tokens_to_visible_ranges_and_skip_empty_ranges() {
    use sqln_core::grid::json::{Highlights, Kind};
    let text = r#"{"key":"long string"}"#;
    let highlights = Highlights::new(text).unwrap();
    assert_eq!(
        highlights.in_range(9..13).collect::<Vec<_>>(),
        [(9..13, Kind::String)]
    );
    assert_eq!(highlights.in_range(10..10).count(), 0);
    assert_eq!(highlights.in_range(text.len()..text.len()).count(), 0);
    let text = "{\n \"key\"\n :\n \"value\"\n}";
    let highlights = Highlights::new(text).unwrap();
    assert_eq!(
        highlights.in_range(0..text.len()).next().unwrap().1,
        Kind::Key
    );
}

#[test]
fn json_colors_require_a_valid_object_or_array_within_the_input_limit() {
    use sqln_core::grid::json::Highlights;
    for text in [
        "",
        "text",
        "1",
        "\"\"",
        "null",
        "true",
        "{",
        "[1,]",
        "{\"key\":}",
    ] {
        assert!(Highlights::new(text).is_none(), "{text}");
    }
    assert!(Highlights::new("[]").is_some());
    assert!(Highlights::new("{}").is_some());
    let long = format!("[\"{}\"]", "x".repeat(FORMAT_LIMIT));
    assert!(Highlights::new(&long).is_none());
}

#[test]
fn json_nests_and_keeps_empty_parts_on_one_row() {
    assert_eq!(
        pretty(r#"[ {"a": [1, 2], "b": { }}, [ ] ]"#).unwrap(),
        "[\n  {\n    \"a\": [\n      1,\n      2\n    ],\n    \"b\": {}\n  },\n  []\n]"
    );
}

#[test]
fn json_keeps_each_string_as_it_is() {
    let text = r#"{"a":"x \" , : { } [ ] é 😀 \\","b":"  "}"#;
    assert_eq!(
        pretty(text).unwrap(),
        "{\n  \"a\": \"x \\\" , : { } [ ] é 😀 \\\\\",\n  \"b\": \"  \"\n}"
    );
}

#[test]
fn json_ignores_the_space_around_the_value() {
    assert_eq!(pretty(" \n[1]\t").unwrap(), "[\n  1\n]");
}

#[test]
fn only_a_valid_object_or_array_is_json_for_the_window() {
    for text in [
        "", "1", "\"a\"", "null", "true", "{", "[1,]", "{\"a\":}", "{} x", "{a:1}",
    ] {
        assert_eq!(pretty(text), None, "{text}");
    }
}

#[test]
fn json_above_the_limit_keeps_its_text() {
    let fits = format!("[\"{}\"]", "x".repeat(FORMAT_LIMIT - 4));
    assert!(pretty(&fits).is_some());
    let long = format!("[\"{}\"]", "x".repeat(FORMAT_LIMIT - 3));
    assert_eq!(pretty(&long), None);
}

#[test]
fn json_with_a_very_long_form_stays_as_text_and_ends_fast() {
    let deep = format!("{}{}", "[".repeat(100_000), "]".repeat(100_000));
    let wide = format!("{}{}{}", "[".repeat(2000), "1,".repeat(400_000), "1");
    let wide = wide + &"]".repeat(2000);
    let start = Instant::now();
    assert_eq!(pretty(&deep), None);
    assert_eq!(pretty(&wide), None);
    assert!(
        start.elapsed() < Duration::from_secs(2),
        "{:?}",
        start.elapsed()
    );
}

#[test]
fn json_of_a_normal_depth_opens_formatted() {
    let text = format!("{}1{}", "[".repeat(64), "]".repeat(64));
    let formatted = pretty(&text).unwrap();
    assert!(formatted.contains(&format!("\n{}1\n", "  ".repeat(64))));
}

fn result_of(columns: &[&str], rows: Vec<Row>) -> ResultTab {
    let names = columns.iter().map(|name| (*name).to_owned()).collect();
    let mut tab = ResultTab::new(1, names);
    tab.table.append(rows, 0);
    tab
}

#[test]
fn the_row_window_writes_one_aligned_line_for_each_column() {
    let values: Row = vec![
        Value::Number("1"),
        Value::Null,
        Value::binary(&[0, 255]),
        text("first\nsecond"),
    ]
    .into_iter()
    .collect();
    let tab = result_of(&["id", "deleted_at", "hash", "note"], vec![values]);
    let window = tab.row_window(0).unwrap();
    assert_eq!(
        window.text,
        "id         : 1\ndeleted_at : NULL\nhash       : 0x00FF\nnote       : first↵second"
    );
    assert_eq!(window.title, " row 1 of 1 loaded ");
    assert_eq!(window.footer, " 4 columns ");
    assert_eq!(window.indent, 13);
    assert_eq!(tab.row_window(1), None);
}

#[test]
fn the_row_window_marks_a_cut_value_and_a_cut_name() {
    let exact = "x".repeat(4096);
    let long = "y".repeat(5000);
    let tab = result_of(&["a", &"n".repeat(40)], vec![row(&[&exact, &long])]);
    let window = tab.row_window(0).unwrap();
    let lines: Vec<&str> = window.text.lines().collect();
    assert!(lines[0].ends_with(&format!(" : {exact}")), "an exact value");
    assert!(lines[1].starts_with(&format!("{} : y", "n".repeat(32))));
    assert!(lines[1].ends_with(&format!("{}…", "y".repeat(4096))));
    assert!(!lines[1].contains(&"y".repeat(4097)));
}

fn indented_rows(text: &str, indent: usize, width: usize) -> Vec<(usize, String)> {
    let mut wrapped = WrappedText::with_indent(text.to_owned(), indent);
    wrapped.set_width(width);
    let mut rows = Vec::new();
    while let Some(row) = wrapped.row(rows.len()) {
        let row = row.to_owned();
        rows.push((wrapped.row_indent(rows.len()), row));
    }
    rows
}

#[test]
fn a_wrapped_row_keeps_the_columns_of_its_indent() {
    assert_eq!(
        indented_rows("name : one two three four\nid   : 1", 7, 16),
        [
            (0, "name : one two ".to_owned()),
            (7, "three ".to_owned()),
            (7, "four".to_owned()),
            (0, "id   : 1".to_owned()),
        ]
    );
}

#[test]
fn a_narrow_window_gives_the_indent_to_the_text() {
    let rows = indented_rows("name : one two three", 7, 10);
    assert!(rows.iter().all(|(indent, _)| *indent == 0), "{rows:?}");
    assert_eq!(
        rows.iter().map(|(_, row)| row.as_str()).collect::<String>(),
        "name : one two three"
    );
}

#[test]
fn text_selection_preserves_controls_and_original_line_breaks() {
    let mut text = WrappedText::new("a\t日本\u{1b}\nb".into());
    text.set_width(20);
    text.select_at(0, 1, false);
    text.select_at(1, 1, true);
    assert_eq!(text.copy_text(), "\t日本\u{1b}\nb");
    assert_eq!(text.row_selection(0), 1..9);
    text.select_at(0, 3, false);
    text.select_at(0, 4, true);
    assert_eq!(
        text.copy_text(),
        "日",
        "a click inside a wide character uses its start"
    );
}

#[test]
fn selection_of_empty_text_and_empty_lines_stays_valid() {
    let mut empty = WrappedText::new(String::new());
    empty.select_at(20, 40, false);
    for (horizontal, vertical) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
        assert_eq!(empty.extend_selection(horizontal, vertical), 0);
        assert_eq!(empty.copy_text(), "");
    }
    let mut lines = WrappedText::new("\n\nx".into());
    lines.set_width(10);
    lines.extend_selection(0, 1);
    assert_eq!(lines.copy_text(), "\n");
    lines.extend_selection(0, 1);
    assert_eq!(lines.copy_text(), "\n\n");
}

#[test]
fn binary_selection_copies_only_the_selected_digits() {
    let mut text = WrappedText::from_source(Content::Hex(vec![0xAB, 0xCD].into()));
    text.set_width(3);
    text.select_at(0, 1, false);
    text.select_at(1, 2, true);
    assert_eq!(text.copy_text(), "xABC");
    text.set_width(20);
    assert_eq!(text.copy_text(), "xABC");
    text.extend_selection(1, 0);
    assert_eq!(text.copy_text(), "xABCD");
}

#[test]
fn selecting_a_small_part_of_a_large_value_keeps_the_source() {
    let mut text = WrappedText::new("x".repeat(100_000_000));
    text.set_width(80);
    text.select_at(0, 1, false);
    text.select_at(1, 3, true);
    assert_eq!(text.copy_text(), "x".repeat(82));
    assert_eq!(text.row(2), Some("x".repeat(80).as_str()));
}

#[test]
fn cell_search_bounds_work_and_can_cancel_a_large_scan() {
    use std::time::Instant;
    let mut text = WrappedText::new("x".repeat(1_000_000));
    text.set_width(80);
    text.open_search();
    text.paste_search("missing");
    assert_eq!(text.continue_search(Instant::now()), None);
    assert!(text.search_has_work());
    text.on_search_key(crossterm::event::KeyEvent::new(
        crossterm::event::KeyCode::Esc,
        crossterm::event::KeyModifiers::NONE,
    ));
    assert!(!text.search_has_work());
    assert!(text.search().is_none());
}

#[test]
fn cell_search_reads_hexadecimal_without_expanding_the_complete_value() {
    let mut text = WrappedText::from_source(Content::Hex(vec![0xAB, 0xCD, 0xAB, 0xCD].into()));
    text.set_width(4);
    text.open_search();
    text.paste_search("abcd");
    while text.search_has_work() {
        text.continue_search(Instant::now() + Duration::from_secs(1));
    }
    assert_eq!(text.search().unwrap().matches, [2..6, 6..10]);
    assert_eq!(text.copy_text(), "0xABCDABCD");
}

#[test]
fn selected_character_count_keeps_unicode_line_breaks_and_resize() {
    let mut text = WrappedText::new("ação 日本\nnext".into());
    text.set_width(20);
    text.select_at(0, 1, false);
    text.select_at(1, 2, true);
    assert_eq!(text.selected_character_count(), 9);
    assert_eq!(
        text.copy_text().chars().count(),
        text.selected_character_count()
    );
    text.set_width(3);
    assert_eq!(text.selected_character_count(), 9);
}

fn live_tab(cap: usize) -> ResultTab {
    let mut tab = ResultTab::new(1, vec!["message".to_owned()]);
    tab.live = Some(cap);
    tab
}

fn messages(tab: &ResultTab) -> Vec<String> {
    tab.table
        .rows
        .iter()
        .map(|row| row.get(0).unwrap().display())
        .collect()
}

#[test]
fn a_live_result_keeps_the_newest_rows_at_the_row_cap() {
    let budget = Budget::new(1 << 20);
    let mut tab = live_tab(3);
    tab.append_live(vec![row(&["1"]), row(&["2"])], 3, &budget);
    tab.append_live(vec![row(&["3"]), row(&["4"]), row(&["5"])], 3, &budget);

    assert_eq!(messages(&tab), ["3", "4", "5"]);
    assert_eq!(tab.dropped, 2);
    assert_eq!(
        budget.used(),
        tab.table.bytes,
        "dropped rows leave the budget"
    );
    assert!(tab.summary.contains("2 dropped"), "{}", tab.summary);
}

#[test]
fn a_live_result_drops_the_oldest_rows_at_a_full_budget() {
    let one = sqln_core::grid::row_cost(&row(&["1"]));
    let budget = Budget::new(one * 2);
    let mut tab = live_tab(100);
    tab.append_live(vec![row(&["1"]), row(&["2"]), row(&["3"])], 100, &budget);

    assert_eq!(messages(&tab), ["2", "3"]);
    assert_eq!(tab.dropped, 1);
    assert_eq!(budget.used(), one * 2);
}

#[test]
fn a_live_row_larger_than_the_budget_is_dropped() {
    let budget = Budget::new(64);
    let mut tab = live_tab(10);
    let large = "x".repeat(100);
    tab.append_live(vec![row(&[&large])], 10, &budget);

    assert!(tab.table.rows.is_empty());
    assert_eq!(tab.dropped, 1);
    assert_eq!(budget.used(), 0);
}

#[test]
fn the_cursor_of_a_live_result_stays_on_its_row_or_follows_the_end() {
    let budget = Budget::new(1 << 20);
    let mut tab = live_tab(4);
    tab.append_live(vec![row(&["1"]), row(&["2"]), row(&["3"])], 4, &budget);
    assert_eq!(tab.view.row, 2, "a cursor on the last row follows new rows");

    tab.view.row = 2;
    tab.view.anchor = Some((1, 0));
    tab.append_live(vec![row(&["4"]), row(&["5"])], 4, &budget);
    // "3" was the last row, so the cursor follows the end.
    assert_eq!(tab.view.row, 3);

    tab.view.row = 1;
    tab.view.anchor = Some((1, 0));
    tab.append_live(vec![row(&["6"])], 4, &budget);
    assert_eq!(messages(&tab), ["3", "4", "5", "6"]);
    assert_eq!(tab.view.row, 0, "the cursor stays on row 4");
    assert_eq!(tab.view.anchor, Some((0, 0)));
}

#[test]
fn the_search_of_a_live_result_follows_its_rows() {
    let budget = Budget::new(1 << 20);
    let mut tab = live_tab(3);
    tab.append_live(vec![row(&["a"]), row(&["hit"]), row(&["b"])], 3, &budget);
    let mut search = RowSearch::new((0, 0));
    search.push_str("hit");
    assert_eq!(search.scan(&tab.table, later()), Some((1, 0)));
    tab.search = Some(search);

    tab.append_live(vec![row(&["c"])], 3, &budget);
    let search = tab.search.as_mut().unwrap();
    assert!(search.is_match(0, 0));
    assert!(search.is_current(0, 0));

    tab.append_live(vec![row(&["d"])], 3, &budget);
    let search = tab.search.as_mut().unwrap();
    assert_eq!(search.total(), 0, "the match left the grid");
    assert_eq!(search.position(), 0);
}

#[test]
fn a_sink_sends_the_column_types_only_when_the_connector_gives_them() {
    let (events, mut inbox) = tokio::sync::mpsc::channel::<ExecEvent>(8);
    let budget = std::sync::Arc::new(Budget::new(1 << 20));
    let key = StatementKey {
        console: 1,
        execution: 1,
        index: 0,
    };
    let mut sink = ResultSink::new(key, events, budget, 1000);
    let types = |inbox: &mut tokio::sync::mpsc::Receiver<ExecEvent>| match inbox.try_recv() {
        Ok(ExecEvent::Sink(SinkEvent::Columns { types, .. })) => types,
        other => panic!("{other:?}"),
    };
    sink.set_typed_columns_blocking(vec!["a".to_owned()], Vec::new());
    assert!(types(&mut inbox).is_empty());
    sink.set_typed_columns_blocking(
        vec!["a".to_owned(), "b".to_owned()],
        vec![Some("int4".to_owned()), None],
    );
    assert_eq!(types(&mut inbox), [Some("int4".to_owned()), None]);
}

#[test]
fn a_table_tab_keeps_the_hidden_columns_of_its_pages() {
    let budget = Budget::new(1 << 20);
    let relation = sqln_core::catalog::RelationRef {
        schema: "main".to_owned(),
        relation: "items".to_owned(),
    };
    let mut tab =
        sqln_ui::table::TableTab::new(7, 1, relation, false, sqln_sql::sql::Dialect::Sqlite, 50);
    let columns = |execution, masked| {
        ExecEvent::Sink(SinkEvent::Columns {
            key: StatementKey {
                console: 7,
                execution,
                index: 0,
            },
            columns: vec!["id".to_owned(), "secret".to_owned()],
            types: Vec::new(),
            live: None,
            progress: None,
            chart: None,
            masked,
        })
    };
    tab.started(1, true, None);
    tab.on_event(columns(1, 1), &budget);
    assert_eq!(tab.result.masked, 1, "the first page records its mask");
    // A later page read without the mask keeps the hidden values of the first page.
    tab.started(2, false, None);
    tab.on_event(columns(2, 0), &budget);
    assert_eq!(tab.result.masked, 1);
}

#[test]
fn columns_out_of_view_take_the_last_row_for_the_horizontal_bar() {
    use ratatui::buffer::Buffer;
    use ratatui::layout::Rect;
    use sqln_ui::ui::console::draw_grid;
    use sqln_ui::ui::grid_cell_at;
    use sqln_ui::ui::theme::Theme;

    let names: Vec<String> = (0..10).map(|n| format!("c{n}")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let rows = (0..10).map(|_| row(&["0123456789"; 10])).collect();
    let mut result = result_of(&names, rows);
    let area = Rect::new(0, 0, 40, 6);
    let mut buffer = Buffer::empty(area);
    draw_grid(&mut buffer, area, &mut result, true, &Theme::ansi());
    let bar = result.column_bar.clone().expect("columns are out of view");
    assert_eq!(bar.area().y, 5);
    let symbols: String = (0..40).map(|x| buffer[(x, 5)].symbol()).collect();
    assert!(symbols.contains('▄') && symbols.contains('─'), "{symbols}");
    // The bar row holds no row, and the row above it holds the fourth row.
    assert_eq!(grid_cell_at(&result, area, 10, 5), None);
    assert_eq!(grid_cell_at(&result, area, 10, 4), Some((3, 0)));

    // A grid with only one row keeps it for data.
    let area = Rect { height: 2, ..area };
    let mut buffer = Buffer::empty(area);
    draw_grid(&mut buffer, area, &mut result, true, &Theme::ansi());
    assert!(result.column_bar.is_none());
    assert_eq!(grid_cell_at(&result, area, 10, 1), Some((0, 0)));

    // Without columns out of view, the grid shows no bar.
    let mut result = result_of(&["a"], vec![row(&["x"])]);
    let area = Rect::new(0, 0, 40, 6);
    let mut buffer = Buffer::empty(area);
    draw_grid(&mut buffer, area, &mut result, true, &Theme::ansi());
    assert!(result.column_bar.is_none());
}

#[test]
fn the_horizontal_bar_reaches_its_end_when_the_last_window_starts_early() {
    use ratatui::buffer::Buffer;
    use ratatui::layout::Rect;
    use sqln_ui::ui::console::draw_grid;
    use sqln_ui::ui::scroll_grid_columns;
    use sqln_ui::ui::theme::Theme;

    // The first column is wide. The window that holds the last column starts at the second
    // column, before the start that the count of the columns suggests.
    let values = ["012345678901234567890123456789", "a", "b", "c", "d", "e"];
    let names: Vec<String> = values.iter().map(|value| (*value).to_owned()).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let rows = (0..3).map(|_| row(&values)).collect();
    let mut result = result_of(&names, rows);
    let area = Rect::new(0, 0, 40, 6);
    let mut buffer = Buffer::empty(area);
    draw_grid(&mut buffer, area, &mut result, true, &Theme::ansi());
    let width = usize::from(result.column_bar.as_ref().map_or(0, |bar| bar.area().width));
    assert!(width > 0, "columns are out of view");
    let first_fitting = result.view.fitting_columns(&result.table, width);
    let last_start = result.view.last_window_start(&result.table, width);
    assert_eq!(result.view.left, 0);
    assert!(
        last_start < names.len() - first_fitting,
        "the last window starts before the end: {last_start}, {first_fitting}"
    );

    // The thumb starts at the start of the track.
    let bar = result.column_bar.clone().expect("the bar stays").area();
    let symbols: String = (bar.x..bar.right())
        .map(|x| buffer[(x, bar.y)].symbol())
        .collect();
    assert!(
        symbols.starts_with('▄') && symbols.ends_with('─'),
        "{symbols}"
    );

    // A move to the end of the columns shows the last window, and the thumb ends at the
    // end of the track.
    scroll_grid_columns(&mut result, area, usize::MAX);
    assert_eq!(result.view.left, last_start);
    assert_eq!(
        result.view.fitting_columns(&result.table, width),
        names.len() - last_start,
        "the last window holds the columns to the end"
    );
    draw_grid(&mut buffer, area, &mut result, true, &Theme::ansi());
    let bar = result.column_bar.clone().expect("the bar stays").area();
    let symbols: String = (bar.x..bar.right())
        .map(|x| buffer[(x, bar.y)].symbol())
        .collect();
    assert!(
        symbols.starts_with('─') && symbols.ends_with('▄'),
        "{symbols}"
    );

    // A move back to the start shows the first column.
    scroll_grid_columns(&mut result, area, 0);
    assert_eq!(result.view.left, 0);
}

fn numbers(values: &[Option<&str>]) -> ResultTab {
    let mut result = ResultTab::new(1, vec!["n".to_owned()]);
    let rows = values
        .iter()
        .map(|value| std::iter::once(value.map_or(Value::Null, Value::Number)).collect::<Row>())
        .collect();
    result.table.append(rows, 0);
    result
}

fn column(result: &ResultTab) -> Vec<String> {
    result
        .table
        .rows
        .iter()
        .map(|row| row.get(0).unwrap().full_text())
        .collect()
}

#[test]
fn a_memory_order_compares_numbers_by_value_and_puts_null_last() {
    let mut result = numbers(&[Some("10"), None, Some("-2.5"), Some("2")]);
    result.view.row = 3;
    result.sort_by_header(0).unwrap();
    assert_eq!(column(&result), ["-2.5", "2", "10", "NULL"]);
    assert_eq!(result.view.row, 1, "the cursor stays on its row");
    result.sort_by_header(0).unwrap();
    assert_eq!(column(&result), ["NULL", "10", "2", "-2.5"]);
    result.sort_by_header(0).unwrap();
    assert_eq!(column(&result), ["10", "NULL", "-2.5", "2"]);
    assert_eq!(result.sort(), None);
    assert_eq!(result.view.row, 3);
}

#[test]
fn new_rows_take_their_place_in_the_order_and_the_read_order_comes_back() {
    let mut result = numbers(&[Some("3"), Some("1")]);
    result.sort_by_header(0).unwrap();
    let more = [Some("2"), Some("0")]
        .iter()
        .map(|value| std::iter::once(value.map_or(Value::Null, Value::Number)).collect::<Row>())
        .collect();
    result.table.append(more, 0);
    result.sort_new_rows();
    assert_eq!(column(&result), ["0", "1", "2", "3"]);
    result.sort_by_header(0).unwrap();
    result.sort_by_header(0).unwrap();
    assert_eq!(column(&result), ["3", "1", "2", "0"]);
}

#[test]
fn a_live_result_or_a_plan_refuses_a_memory_order() {
    let mut result = numbers(&[Some("2"), Some("1")]);
    result.live = Some(10);
    assert!(result.sort_by_header(0).is_err());
    result.live = None;
    result.plan = true;
    assert!(result.sort_by_header(0).is_err());
    assert_eq!(column(&result), ["2", "1"]);
}

#[test]
fn a_memory_order_keeps_the_search_query() {
    let mut result = numbers(&[Some("20"), Some("10")]);
    let mut search = RowSearch::new((0, 0));
    search.push_str("10");
    result.search = Some(search);
    result.sort_by_header(0).unwrap();
    assert_eq!(result.search.as_ref().unwrap().query(), "10");
}

#[test]
fn a_changed_mark_keeps_the_full_value_in_a_narrow_column() {
    use ratatui::buffer::Buffer;
    use ratatui::layout::Rect;
    use sqln_exec::analysis::RefreshPrint;
    use sqln_ui::ui::console::draw_grid;
    use sqln_ui::ui::theme::Theme;
    let old = result_of(&["name"], vec![row(&["xxxxx"])]);
    let print = RefreshPrint::of(&old.table, &[]);
    let mut result = result_of(&["name"], vec![row(&["abcde"])]);
    result.refresh_marks = print.marks(&result.table);
    let area = Rect::new(0, 0, 30, 5);
    let mut buffer = Buffer::empty(area);
    draw_grid(&mut buffer, area, &mut result, false, &Theme::ansi());
    let line: String = (0..30).map(|x| buffer[(x, 1)].symbol()).collect();
    assert!(line.contains("*abcde"), "{line}");
}

#[test]
fn the_marks_of_an_auto_refresh_show_until_the_table_changes() {
    use ratatui::buffer::Buffer;
    use ratatui::layout::Rect;
    use sqln_exec::analysis::RefreshPrint;
    use sqln_ui::ui::console::draw_grid;
    use sqln_ui::ui::theme::Theme;

    let old = result_of(&["id", "name"], vec![row(&["1", "a"]), row(&["2", "b"])]);
    let print = RefreshPrint::of(&old.table, &[]);
    let mut result = result_of(
        &["id", "name"],
        vec![row(&["1", "a"]), row(&["2", "x"]), row(&["3", "c"])],
    );
    result.refresh_marks = print.marks(&result.table);
    assert_eq!(
        result.refresh_summary().as_deref(),
        Some("1 row changed, 1 new")
    );
    let area = Rect::new(0, 0, 30, 5);
    let mut buffer = Buffer::empty(area);
    draw_grid(&mut buffer, area, &mut result, false, &Theme::ansi());
    let line = |y: u16| -> String { (0..30).map(|x| buffer[(x, y)].symbol()).collect() };
    assert!(line(2).contains("*x"), "{}", line(2));
    assert!(line(3).contains('+'), "{}", line(3));
    assert!(
        !line(1).contains('*') && !line(1).contains('+'),
        "{}",
        line(1)
    );

    // A change of the rows, such as a sort, hides the marks.
    result.table.invalidate();
    assert!(!result.refresh_changed(1, 1) && !result.refresh_added(2));
    assert_eq!(result.refresh_summary(), None);
}
