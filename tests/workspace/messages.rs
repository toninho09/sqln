//! Messages of the hint bar.

use super::*;

#[test]
fn a_message_leaves_the_hint_bar_after_its_time() {
    let mut f = Fixture::new("message-time", "");
    f.code(KeyCode::F(5));
    f.assert_sees(REFUSAL);
    let start = Instant::now();
    f.app.tick_at(start);
    assert!(
        !f.app
            .tick_at(start + MESSAGE_TIME - Duration::from_millis(100))
    );
    f.assert_sees(REFUSAL);
    assert!(
        f.app.tick_at(start + MESSAGE_TIME),
        "the screen must draw again"
    );
    f.assert_not_sees(REFUSAL);
    f.assert_sees("F5 run");
}

#[test]
fn a_repeated_message_gets_a_full_time() {
    let mut f = Fixture::new("message-again", "");
    let start = Instant::now();
    f.code(KeyCode::F(5));
    f.app.tick_at(start);
    let later = start + Duration::from_secs(7);
    f.app.tick_at(later);
    f.code(KeyCode::F(5));
    f.app.tick_at(later);
    f.app.tick_at(later + Duration::from_secs(7));
    f.assert_sees(REFUSAL);
    f.app.tick_at(later + MESSAGE_TIME);
    f.assert_not_sees(REFUSAL);
}

#[test]
fn a_click_removes_a_message_and_the_pointer_and_the_wheel_do_not() {
    let mut f = Fixture::new("message-click", "");
    f.code(KeyCode::F(5));
    f.buffer();
    f.app.on_event(mouse(MouseEventKind::Moved, 60, 10));
    f.app.on_event(mouse(MouseEventKind::ScrollDown, 60, 10));
    f.assert_sees(REFUSAL);
    f.click(60, 10);
    f.assert_not_sees(REFUSAL);
}

#[test]
fn a_click_keeps_the_message_of_its_own_action() {
    let mut f = Fixture::new("message-own", "");
    f.click_text("[Run statement]");
    f.assert_sees(REFUSAL);
}

#[test]
fn a_message_of_the_editor_leaves_with_a_key_of_another_panel() {
    let mut f = fixture_without_clipboard("message-panel");
    f.press(ctrl('v'));
    f.assert_sees(NO_CLIPBOARD);
    f.navigator();
    f.assert_not_sees(NO_CLIPBOARD);
}

#[test]
fn a_message_of_the_editor_leaves_after_its_time() {
    let mut f = fixture_without_clipboard("message-editor");
    f.press(ctrl('v'));
    let start = Instant::now();
    f.app.tick_at(start);
    f.assert_sees(NO_CLIPBOARD);
    f.app.tick_at(start + MESSAGE_TIME);
    f.assert_not_sees(NO_CLIPBOARD);
}
