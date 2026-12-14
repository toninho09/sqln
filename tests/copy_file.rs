// The file of a `COPY ... FROM STDIN`: the refusals and the question of the run come
// before the choice of the file.

use std::time::{Duration, Instant};

use crate::common::{Drive, TestApp, key, screen};
use crossterm::event::{Event, KeyCode};
use sqln::app::Options;
use sqln::connection::{Definition, Source};
use sqln::connector::target::parse_uri;
use sqln::ui::text;

struct Fixture {
    app: TestApp,
}

impl Fixture {
    /// Opens a PostgreSQL connection to a port without a server. Each check of the run
    /// comes before the first use of the connection.
    fn new(change: impl FnOnce(&mut Definition)) -> Self {
        let target = parse_uri("postgres://u@127.0.0.1:1/d").unwrap();
        let mut definition = Definition::new("pg".to_owned(), Source::Network(target));
        change(&mut definition);
        let options = Options {
            connections: vec![definition],
            ..Options::default()
        };
        Self {
            app: TestApp::new(options),
        }
    }

    fn write(&mut self, sql: &str) {
        self.app_mut().on_event(Event::Paste(sql.to_owned()));
    }

    fn idle(&mut self) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while self.app_mut().console().is_busy() {
            self.app_mut().drain_events();
            assert!(Instant::now() < deadline, "the run did not end");
            std::thread::sleep(Duration::from_millis(1));
        }
        self.app_mut().drain_events();
    }

    fn run(&mut self, sql: &str) {
        self.write(sql);
        self.press(key(KeyCode::F(5)));
        self.idle();
    }

    fn assert_sees(&mut self, text: &str) {
        let screen = screen(self.app_mut());
        assert!(
            screen.contains(text),
            "{text:?} is not on the screen:\n{screen}"
        );
    }

    fn assert_not_sees(&mut self, text: &str) {
        let screen = screen(self.app_mut());
        assert!(
            !screen.contains(text),
            "{text:?} is on the screen:\n{screen}"
        );
    }
}

impl Drive for Fixture {
    fn app_mut(&mut self) -> &mut sqln::app::App {
        self.app.app_mut()
    }
}

const COPY: &str = "COPY t FROM STDIN";
/// The start of `text::COPY_FILE_READ_ONLY`. The status line cuts the end of the text.
const REFUSED: &str = "cannot receive the rows of a COPY FROM STDIN";

#[test]
fn a_read_only_connection_refuses_the_copy_and_asks_for_no_file() {
    let mut f = Fixture::new(|definition| definition.read_only = true);
    f.run(COPY);
    f.assert_sees(REFUSED);
    f.assert_not_sees("Choose a file");
    assert!(!f.app_mut().console().is_busy());
}

#[test]
fn the_question_of_the_run_comes_before_the_file_and_escape_ends_the_run() {
    let mut f = Fixture::new(|definition| definition.production = true);
    f.write(COPY);
    f.press(key(KeyCode::F(5)));
    f.assert_sees("Confirm the run");
    f.assert_not_sees("Choose a file");

    // The answer of the question opens the browser, and a cancel leaves no run.
    f.code(KeyCode::Right);
    f.code(KeyCode::Enter);
    f.assert_sees(text::COPY_FILE_TITLE);
    f.code(KeyCode::Esc);
    f.idle();
    f.assert_not_sees(text::COPY_FILE_TITLE);
    f.assert_not_sees("Confirm the run");
    assert!(!f.app_mut().console().is_busy());
}
