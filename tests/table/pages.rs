//! Load of pages.

use super::*;

impl Fixture {
    pub(super) fn sees_text(&mut self, text: &str) -> bool {
        self.screen().contains(text)
    }
}

#[test]
fn load_more_adds_the_next_page_to_the_rows() {
    let (mut f, recorder) = Fixture::recorded(Recorder {
        rows: 250,
        ..Recorder::default()
    });
    f.open_table("users");
    f.load_more();
    assert_eq!(f.rows_loaded(), 200);
    assert_eq!(first_cell(&f), "0", "the first rows stay");
    f.assert_sees("200 rows loaded · more rows available");
    f.load_more();
    assert_eq!(f.rows_loaded(), 250);
    f.assert_sees("250 rows loaded · no more rows");
    let statements = recorder.statements();
    assert!(
        statements[1].ends_with("LIMIT 101 OFFSET 100"),
        "{statements:?}"
    );
    assert!(
        statements[2].ends_with("LIMIT 101 OFFSET 200"),
        "{statements:?}"
    );
    // Without more rows, the key asks nothing.
    f.code(KeyCode::Char('m'));
    f.assert_sees("no more rows to load");
    assert_eq!(recorder.count(), 3);
}

#[test]
fn a_page_with_zero_fewer_exact_and_more_rows_than_the_page_size() {
    for (rows, more) in [(0, false), (99, false), (100, false), (101, true)] {
        let (mut f, recorder) = Fixture::recorded(Recorder {
            rows,
            ..Recorder::default()
        });
        f.open_table("users");
        assert_eq!(f.rows_loaded(), rows.min(100), "{rows} rows");
        assert_eq!(f.app.table().unwrap().has_more, more, "{rows} rows");
        assert_eq!(recorder.count(), 1);
        if rows == 0 {
            // A result without rows keeps its columns and says zero rows.
            f.assert_sees("id");
            f.assert_sees("0 rows loaded · no more rows");
        }
    }
}

#[test]
fn the_page_size_comes_from_the_settings() {
    let settings = Settings {
        page_size: 7,
        ..Settings::default()
    };
    let (mut f, recorder) = Fixture::recorded_with(
        Recorder {
            rows: 30,
            ..Recorder::default()
        },
        settings,
    );
    f.open_table("users");
    assert_eq!(f.rows_loaded(), 7);
    assert!(recorder.statements()[0].ends_with("LIMIT 8 OFFSET 0"));
    f.load_more();
    assert_eq!(f.rows_loaded(), 14);
}

#[test]
fn the_load_more_button_and_its_key_do_the_same() {
    let (mut f, recorder) = Fixture::recorded(Recorder {
        rows: 150,
        ..Recorder::default()
    });
    f.open_table("users");
    f.click_text("[Load more]");
    f.loaded();
    assert_eq!(f.rows_loaded(), 150);
    assert_eq!(recorder.count(), 2);
}

#[test]
fn each_page_uses_one_session_and_gives_it_back() {
    let (mut f, recorder) = Fixture::recorded(Recorder {
        rows: 250,
        ..Recorder::default()
    });
    f.open_table("users");
    f.assert_sees("Pool 0/5");
    f.load_more();
    f.load_more();
    f.assert_sees("Pool 0/5");
    assert_eq!(
        recorder.opened.load(Ordering::SeqCst),
        1,
        "no extra session"
    );
}

#[test]
fn the_grid_of_a_table_copies_tsv_without_a_header() {
    let (mut f, _) = Fixture::recorded(Recorder {
        rows: 3,
        ..Recorder::default()
    });
    f.open_table("users");
    f.grid();
    f.press(ctrl('c'));
    assert_eq!(f.clipboard.borrow().text, "0\n");
    f.press(ctrl('a'));
    f.press(ctrl('c'));
    assert_eq!(f.clipboard.borrow().text, "0\tname0\n1\tname1\n2\tname2\n");
}
