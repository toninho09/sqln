//! The mouse reaches the commands: the right button opens the commands of the panel under
//! the pointer, and a double click acts as `Enter`.

use super::*;

impl Fixture {
    fn right_click(&mut self, column: u16, row: u16) {
        self.screen();
        self.app
            .on_event(mouse(MouseEventKind::Down(MouseButton::Right), column, row));
    }

    /// Returns the column and the row of the first cell that shows `text`.
    fn place_of(&mut self, text: &str) -> (u16, u16) {
        let screen = self.screen();
        for (y, line) in screen.lines().enumerate() {
            if let Some(byte) = line.find(text) {
                return (line[..byte].chars().count() as u16, y as u16);
            }
        }
        panic!("{text:?} is not on the screen:\n{screen}");
    }
}

/// The tree shows the table `t` of the first connection.
fn tree_with_table(name: &str) -> Fixture {
    let mut f = Fixture::sqlite(name, &numbered(3), Settings::default());
    f.prefix('h');
    f.code(KeyCode::Right);
    f.pump_until(|f| f.app.connections()[0].catalog().is_some());
    f.code(KeyCode::Down);
    f.code(KeyCode::Down);
    f.code(KeyCode::Right);
    f.assert_sees("▸ t");
    f
}

#[test]
fn the_right_button_on_a_cell_moves_the_cursor_and_lists_the_commands_of_the_grid() {
    let mut f = Fixture::sqlite("right-cell", &numbered(3), Settings::default());
    f.open_table("t");
    let (column, row) = f.place_of("row3");
    f.right_click(column, row);
    let view = &f.app.table().unwrap().result.view;
    assert_eq!((view.row, view.col), (2, 1));
    f.assert_sees("Table · t (table)");
    let screen = f.screen();
    let row = screen
        .lines()
        .find_map(|line| {
            line.split_once("Edit the selected cell")
                .map(|(_, rest)| rest)
        })
        .unwrap();
    let inside = row.split(['│', '▐']).next().unwrap();
    assert!(
        inside.trim_end().ends_with("F2"),
        "the key stands at the right: {screen}"
    );
    // A command without a key is in the list too, further down.
    f.assert_not_sees("Start or end the selection");
    for _ in 0..30 {
        let menu = row_of(&f.screen(), "Table · t");
        f.app
            .on_event(mouse(MouseEventKind::ScrollDown, column, menu));
    }
    f.assert_sees("Start or end the selection");
    for _ in 0..30 {
        let menu = row_of(&f.screen(), "Table · t");
        f.app
            .on_event(mouse(MouseEventKind::ScrollUp, column, menu));
    }
    f.click_text("Copy as TSV");
    assert_eq!(f.clipboard.borrow().text, "row3\n");
}

#[test]
fn the_right_button_on_a_tree_row_selects_it_and_lists_its_commands() {
    let mut f = tree_with_table("right-tree");
    f.code(KeyCode::Up);
    let (column, row) = f.place_of("▸ t");
    f.right_click(column + 2, row);
    f.assert_sees("Explorer · t");
    assert!(f.app.tables().is_empty(), "the right button only selects");
    let screen = f.screen();
    let first = screen
        .lines()
        .find(|line| line.contains("Explorer · t"))
        .and_then(|_| {
            screen
                .lines()
                .skip_while(|line| !line.contains("Explorer · t"))
                .nth(1)
        })
        .unwrap();
    assert!(first.contains("Enter"), "{screen}");
    let (column, row) = f.place_of(first.split('│').nth(1).unwrap().trim());
    f.click(column, row);
    f.loaded();
    assert_eq!(f.app.tables().len(), 1, "the first command opens the table");
}

#[test]
fn the_right_button_outside_a_panel_opens_the_palette() {
    let mut f = Fixture::sqlite("right-tabs", &numbered(3), Settings::default());
    f.right_click(30, 0);
    let screen = f.screen();
    assert!(crate::common::palette_offers_command(&screen), "{screen}");
}

#[test]
fn a_double_click_on_a_cell_opens_the_value_and_one_click_does_not() {
    let mut f = Fixture::sqlite("double-cell", &numbered(3), Settings::default());
    f.open_table("t");
    let (column, row) = f.place_of("row3");
    f.click(column, row);
    let before = f.screen();
    f.click(column, row);
    let after = f.screen();
    assert_ne!(before, after, "the second click opens the value");
    f.code(KeyCode::Esc);
    assert_eq!(f.screen(), before, "Esc closes the window of the value");
}

#[test]
fn a_double_click_on_a_connection_opens_a_console() {
    let mut f = tree_with_table("double-connection");
    let consoles = f.app.consoles().len();
    let (column, row) = f.place_of("▾ double-connection.db");
    let column = column + 2;
    f.click(column, row);
    f.click(column, row);
    f.pump_until(|f| f.app.consoles().len() > consoles || !f.app.navigator_focused());
    assert!(!f.app.navigator_focused(), "{}", f.screen());
}

#[test]
fn a_command_that_no_longer_applies_when_chosen_is_refused_with_a_reason() {
    let (mut f, recorder) = Fixture::recorded(Recorder::default());
    recorder.hold.store(true, Ordering::SeqCst);
    crate::common::open_table(&mut f.app, 0, "users");
    f.pump_until(|f| f.app.table().is_some_and(|tab| tab.is_busy()));
    let screen = f.screen();
    // The middle of the screen is the grid of the table.
    let row = (screen.lines().count() / 2) as u16;
    f.right_click(60, row);
    let screen = f.screen();
    let (menu_row, line) = screen
        .lines()
        .enumerate()
        .find(|(_, line)| line.contains("│ Stop"))
        .unwrap_or_else(|| panic!("no Stop in the menu:\n{screen}"));
    let column = line[..line.find("│ Stop").unwrap()].chars().count() as u16 + 2;
    // The load ends while the menu is open, so Stop no longer applies.
    recorder.hold.store(false, Ordering::SeqCst);
    recorder.release.notify_one();
    f.loaded();
    f.click(column, menu_row as u16);
    f.assert_sees(&sqln::ui::text::menu_command_gone("Stop the script"));
}

#[test]
fn the_right_button_on_the_fields_and_buttons_of_a_table_lists_the_commands_of_the_table() {
    let mut f = Fixture::sqlite("right-bar", &numbered(3), Settings::default());
    f.open_table("t");
    f.focus_filter();
    for text in ["WHERE", "[Apply filters]"] {
        f.code(KeyCode::Esc);
        f.focus_filter();
        let (column, row) = f.place_of(text);
        f.right_click(column + 1, row);
        f.assert_sees("Table · t (table)");
        f.assert_sees("Edit the WHERE filter or the range");
        let view = &f.app.table().unwrap().result.view;
        assert_eq!((view.row, view.col), (0, 0), "the cursor of the grid stays");
    }
}

#[test]
fn a_click_outside_the_menu_closes_it_and_a_click_on_its_border_does_not() {
    for button in [MouseButton::Left, MouseButton::Right] {
        let mut f = Fixture::sqlite("right-close", &numbered(3), Settings::default());
        f.open_table("t");
        let (column, row) = f.place_of("row3");
        f.right_click(column, row);
        let (left, top) = f.place_of("╭ Table · t (table)");
        // The top left corner belongs to the window.
        f.click(left, top);
        f.assert_sees("╭ Table · t (table)");
        let before = f.app.table().unwrap().result.view.row;
        f.screen();
        f.app.on_event(mouse(MouseEventKind::Down(button), 0, 0));
        f.assert_not_sees("╭ Table · t (table)");
        assert_eq!(f.app.table().unwrap().result.view.row, before, "{button:?}");
        assert!(f.app.tables().len() == 1, "the click only closes the menu");
    }
}

#[test]
fn a_click_outside_the_palette_closes_it() {
    let mut f = Fixture::sqlite("palette-close", &numbered(3), Settings::default());
    f.open_table("t");
    f.click_text("[Menu]");
    let screen = f.screen();
    assert!(crate::common::palette_offers_command(&screen), "{screen}");
    f.click(0, 23);
    let screen = f.screen();
    assert!(!crate::common::palette_offers_command(&screen), "{screen}");
}

fn row_of(screen: &str, text: &str) -> u16 {
    let row = screen.lines().position(|line| line.contains(text)).unwrap();
    u16::try_from(row + 1).unwrap()
}
