//! The panel at the right of a chart that chooses its columns. The console screen draws
//! it; this window takes its keys and its clicks.

use crossterm::event::{KeyCode, KeyEvent, MouseButton, MouseEvent, MouseEventKind};

use super::ModalView;
use crate::app::App;
use crate::chart_panel::PanelKey;
use crate::ui::text;

pub(super) const VIEW: ModalView = ModalView {
    name: "chart panel",
    is_open: App::chart_panel_open,
    key: on_key,
    mouse: on_mouse,
    hint: |_| Some(text::HINT_CHART_PANEL),
    ..ModalView::BASE
};

fn on_key(app: &mut App, key: KeyEvent) {
    let vim = app.vim();
    let key = match key.code {
        KeyCode::Up => PanelKey::Up,
        KeyCode::Down => PanelKey::Down,
        KeyCode::Left => PanelKey::Left,
        KeyCode::Right => PanelKey::Right,
        KeyCode::Char('k') if vim => PanelKey::Up,
        KeyCode::Char('j') if vim => PanelKey::Down,
        KeyCode::Char('h') if vim => PanelKey::Left,
        KeyCode::Char('l') if vim => PanelKey::Right,
        KeyCode::Char(' ') => PanelKey::Mark,
        KeyCode::Enter => PanelKey::Apply,
        KeyCode::Esc => PanelKey::Cancel,
        _ => return,
    };
    app.on_chart_panel(|result| result.on_chart_panel_key(key));
}

/// A click on a row of the panel acts on it, and the wheel moves the focus. A click out
/// of the panel does nothing, so the chart under it stays as the panel shows it.
fn on_mouse(app: &mut App, mouse: MouseEvent) {
    match mouse.kind {
        MouseEventKind::Down(MouseButton::Left) => {
            let layout = &app.view.layout.console.chart_panel;
            if let Some(row) = layout.row_at(mouse.column, mouse.row) {
                app.on_chart_panel(|result| result.on_chart_panel_click(row));
            }
        }
        MouseEventKind::ScrollUp => {
            app.on_chart_panel(|result| result.on_chart_panel_key(PanelKey::Up));
        }
        MouseEventKind::ScrollDown => {
            app.on_chart_panel(|result| result.on_chart_panel_key(PanelKey::Down));
        }
        _ => {}
    }
}
