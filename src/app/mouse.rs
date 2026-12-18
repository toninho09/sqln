//! The mouse: clicks, the wheel, and the drag of dividers and columns.

use std::time::{Duration, Instant};

use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::{Position, Rect};

use super::{App, MAX_EDITOR_RATIO, MIN_EDITOR_RATIO, Screen};
use crate::arrange::{self, Target};
use crate::console::Focus;
use crate::exec::ConnectionId;
use crate::export_form::Field;
use crate::filter_list::ListRequest;
use crate::form::FormRequest;
use crate::input::Action;
use crate::navigator::{MIN_MAIN_WIDTH, MIN_WIDTH, Navigator, Row, RowKind};
use crate::result::ResultTab;
use crate::settings::{Field as SettingsField, SettingsRequest};
use crate::store::Scope;
use crate::store::config::ExplorerSide;
use crate::table::TableFocus;
use crate::ui::console::Control;
use crate::ui::kit::input::click_char;
use crate::ui::navigator::TREE_PAD;
use crate::ui::text;
use crate::ui::{
    TableControl, column_edge_at, grid_cell_at, grid_row_number_at, header_column_at, main_tab_at,
    scroll_grid_columns, section_at, tab_at,
};

mod context;
mod windows;

const WHEEL_ROWS: isize = 3;
/// One gesture of a touchpad sends many events, so one event moves one column.
const WHEEL_COLUMNS: isize = 1;
/// Two clicks on the same cell in this time open a table.
const DOUBLE_CLICK: Duration = Duration::from_millis(400);

#[derive(Clone, Copy)]
pub(super) enum Drag {
    /// The edge of a column in the grid header.
    Column {
        column: usize,
        start: u16,
        width: usize,
    },
    /// The thumb of the horizontal bar of a grid: the area of the bar at the press and
    /// the place of the pointer in the thumb.
    ColumnBar {
        area: Rect,
        grab: usize,
    },
    Navigator,
    Editor,
    /// The picture of a diagram, with the last place of the pointer.
    Diagram {
        column: u16,
        row: u16,
    },
    /// A connection or a folder of the explorer. A folder is named by its first
    /// connection. `over` is the place under the pointer, after the pointer leaves the
    /// first row.
    Tree {
        connection: ConnectionId,
        folder: bool,
        origin: usize,
        over: Option<DropAt>,
    },
}

/// The place under the pointer while the mouse moves an item of the explorer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DropAt {
    /// A row of the tree.
    Row(usize),
    /// The empty area below the last row: the end of the scope of the item.
    End,
}

impl App {
    pub(super) fn on_overlay_mouse(&mut self, mouse: MouseEvent) {
        let area = self.view.layout.overlay;
        let Some(overlay) = &mut self.modals.overlay else {
            return;
        };
        let position = Position::new(mouse.column, mouse.row);
        match mouse.kind {
            MouseEventKind::ScrollUp => overlay.scroll = overlay.scroll.saturating_sub(3),
            MouseEventKind::ScrollDown => overlay.scroll = overlay.scroll.saturating_add(3),
            MouseEventKind::Down(MouseButton::Left) if area.contains(position) => {
                overlay.dragging = true;
                overlay.contents.select_at(
                    overlay.scroll + usize::from(mouse.row - area.y),
                    usize::from(mouse.column - area.x),
                    mouse
                        .modifiers
                        .contains(crossterm::event::KeyModifiers::SHIFT),
                );
            }
            MouseEventKind::Drag(MouseButton::Left) if overlay.dragging && !area.is_empty() => {
                if mouse.row < area.y {
                    overlay.scroll = overlay.scroll.saturating_sub(1);
                } else if mouse.row >= area.bottom() {
                    overlay.scroll = overlay.scroll.saturating_add(1);
                }
                overlay.scroll = overlay.contents.last_row_at(overlay.scroll);
                let row = mouse.row.clamp(area.y, area.bottom() - 1) - area.y;
                let column = mouse.column.clamp(area.x, area.right()) - area.x;
                overlay.contents.select_at(
                    overlay.scroll + usize::from(row),
                    usize::from(column),
                    true,
                );
            }
            MouseEventKind::Up(MouseButton::Left) => overlay.dragging = false,
            _ => {}
        }
    }

    pub(super) fn on_mouse(&mut self, mouse: MouseEvent) {
        if self.editor_has_focus() && self.console().editor.dragging_scrollbar() {
            self.console_mut().editor.on_mouse(mouse);
            return;
        }
        let position = Position::new(mouse.column, mouse.row);
        if !self.view.layout.agent_card.area.contains(position) && self.on_review_mouse(mouse) {
            return;
        }
        match mouse.kind {
            // The access card is above the panels, so it takes their clicks.
            MouseEventKind::Down(MouseButton::Left)
                if self.view.layout.agent_card.area.contains(position) =>
            {
                self.on_agent_card(position);
            }
            MouseEventKind::Down(MouseButton::Left) => self.on_press(mouse, position),
            MouseEventKind::Down(MouseButton::Right) => self.on_context_press(mouse, position),
            MouseEventKind::Drag(MouseButton::Left) if self.input.drag.is_some() => {
                self.on_drag(mouse)
            }
            MouseEventKind::Up(_) if self.input.drag.is_some() => self.end_drag(),
            MouseEventKind::Drag(MouseButton::Left) if self.grid_has_focus() => {
                self.point_at_cell(mouse, true);
            }
            MouseEventKind::ScrollUp
            | MouseEventKind::ScrollDown
            | MouseEventKind::ScrollLeft
            | MouseEventKind::ScrollRight => self.on_wheel(mouse, position),
            _ if self.view.layout.console.editor.contains(position) && self.editor_has_focus() => {
                self.console_mut().editor.on_mouse(mouse);
            }
            _ => {}
        }
    }

    /// Returns the result grid that the mouse acts on, with its area on the screen.
    pub(super) fn active_grid(&mut self) -> Option<(&mut ResultTab, Rect)> {
        match self.tabs.screen {
            Screen::Diagram(_) => return None,
            Screen::Compare(index) => {
                let tab = &mut self.tabs.compares[index];
                return tab
                    .done
                    .then_some((&mut tab.result, self.view.layout.compare));
            }
            Screen::Transfer(index) => {
                let tab = &mut self.tabs.transfers[index];
                return tab
                    .done
                    .then_some((&mut tab.result, self.view.layout.transfer));
            }
            Screen::Table(index) => {
                return Some((
                    &mut self.tabs.tables[index].result,
                    self.view.layout.table.grid,
                ));
            }
            Screen::Console => {}
        }
        let area = self.view.layout.console.results;
        let console = &mut self.tabs.consoles[self.tabs.active];
        let active = console.active;
        // A chart covers the grid, so the mouse must not move the hidden cells.
        console
            .results
            .get_mut(active)
            .filter(|result| result.chart.is_none())
            .map(|result| (result, area))
    }

    fn on_press(&mut self, mouse: MouseEvent, position: Position) {
        let layout = &self.view.layout;
        if layout.divider == Some(mouse.column) && layout.body.contains(position) {
            self.input.drag = Some(Drag::Navigator);
        } else if layout.quit.contains(position) {
            self.request_exit();
        } else if layout.menu.contains(position) {
            self.input.pending_key = None;
            self.input.command_page = None;
            self.perform(Action::OpenPalette, false);
        } else if layout.agent_bar.review.contains(position) {
            self.input.pending_key = None;
            self.input.command_page = None;
            self.review_agent_next();
        } else if layout.agent_bar.stop.contains(position) {
            if self.command_available(Action::AgentStop) {
                self.input.pending_key = None;
                self.input.command_page = None;
                self.perform(Action::AgentStop, false);
            }
        } else if let Some(tab) = main_tab_at(&layout.main_tabs, position) {
            if tab.close.is_some_and(|close| mouse.column >= close) {
                self.close_tab(tab.index);
            } else {
                self.select_tab(tab.index);
            }
        } else if layout.navigator_filter.contains(position) {
            self.focus_navigator();
            self.workspace.navigator.open_filter();
        } else if layout.navigator.contains(position) {
            self.on_navigator_press(mouse);
        } else if layout.navigator_title.contains(position) {
            self.focus_navigator();
        } else {
            match self.tabs.screen {
                Screen::Diagram(_) => self.on_diagram_press(mouse, position),
                Screen::Compare(_) | Screen::Transfer(_) => self.on_result_press(mouse, position),
                Screen::Table(_) => self.on_table_press(mouse, position),
                Screen::Console => self.on_console_press(mouse, position),
            }
        }
    }

    fn on_console_press(&mut self, mouse: MouseEvent, position: Position) {
        let layout = &self.view.layout;
        let in_tabs = layout.console.tabs.contains(position);
        let in_results = layout.console.results.contains(position);
        let in_editor = layout.console.editor.contains(position);
        let in_controls = layout.console.controls.contains(position);
        if self
            .view
            .layout
            .console
            .parameters
            .header
            .contains(position)
        {
            self.perform(Action::ToggleParameters, false);
        } else if let Some(index) = self
            .view
            .layout
            .console
            .parameters
            .names
            .iter()
            .find(|(_, area)| area.contains(position))
            .map(|(index, _)| *index)
        {
            // The name selects the row and keeps the field in focus and its text.
            self.workspace.navigator_focused = false;
            let console = self.console_mut();
            console.focus = Focus::Parameters;
            console.editor.close_suggestions();
            console.parameters.selected = index;
        } else if let Some((index, column, rect)) = self
            .view
            .layout
            .console
            .parameters
            .rows
            .iter()
            .find_map(|(index, areas)| {
                areas
                    .iter()
                    .enumerate()
                    .find(|(_, area)| area.contains(position))
                    .map(|(column, rect)| (*index, column, *rect))
            })
        {
            let was_editing = !self.workspace.navigator_focused
                && self.console().focus == Focus::Parameters
                && self.console().parameters.selected == index
                && self.console().parameters.column == 1;
            self.workspace.navigator_focused = false;
            let console = self.console_mut();
            console.focus = Focus::Parameters;
            console.editor.close_suggestions();
            console.parameters.selected = index;
            console.parameters.column = column;
            if column == 1 {
                let field = &mut console.parameters.fields[index];
                let visible = rect.width as usize;
                let text = field.input.text();
                let start = if was_editing {
                    crate::ui::parameters::input_start(&field.input, visible)
                } else {
                    0
                };
                let mut width = 0;
                let mut byte = start;
                for (offset, c) in text[start..].char_indices() {
                    if width >= usize::from(mouse.column.saturating_sub(rect.x)) {
                        break;
                    }
                    width += unicode_width::UnicodeWidthChar::width(c).unwrap_or(0);
                    byte = start + offset + c.len_utf8();
                }
                field.input.set_byte_cursor(byte);
            } else {
                console.parameters.on_key(crossterm::event::KeyEvent::new(
                    crossterm::event::KeyCode::Enter,
                    crossterm::event::KeyModifiers::NONE,
                ));
            }
        } else if in_controls {
            self.on_control_press(position);
        } else if in_tabs {
            match tab_at(self.console(), self.view.layout.console.tabs, mouse.column) {
                Some(tab) => self.console_mut().active = tab,
                None => self.input.drag = Some(Drag::Editor),
            }
        } else if self.view.layout.console.range.contains(position) {
            self.workspace.navigator_focused = false;
            let layout = self.view.layout.console.range;
            let console = self.console_mut();
            console.focus = Focus::Results;
            let field = console.results.get(console.active).and_then(|result| {
                result
                    .range
                    .as_ref()
                    .and_then(|bar| crate::ui::searchbar::range_field_at(layout, bar, mouse.column))
            });
            if let Some(field) = field
                && let Some(bar) = console
                    .results
                    .get_mut(console.active)
                    .and_then(|result| result.range.as_mut())
            {
                bar.focus = field;
            }
        } else if in_results {
            self.workspace.navigator_focused = false;
            let console = self.console_mut();
            console.focus = Focus::Results;
            if let Some(bar) = console
                .results
                .get_mut(console.active)
                .and_then(|result| result.range.as_mut())
            {
                bar.focus = crate::result::RangeFocus::None;
            }
            if !self.on_chart_press(position)
                && !self.start_grid_drag(mouse)
                && !self.press_console_header(mouse)
            {
                self.press_cell(mouse);
            }
        } else if in_editor {
            self.workspace.navigator_focused = false;
            self.console_mut().focus = Focus::Editor;
            self.console_mut().editor.on_mouse(mouse);
        }
    }

    /// Returns true when this click and the one before it hit the same cell. On a header,
    /// a double click counts as one click, so it does not skip the descending order.
    pub(super) fn is_double_click(&mut self, mouse: MouseEvent) -> bool {
        let now = Instant::now();
        let double = self.input.last_click.is_some_and(|(at, column, row)| {
            column == mouse.column && row == mouse.row && now.duration_since(at) <= DOUBLE_CLICK
        });
        self.input.last_click = if double {
            None
        } else {
            Some((now, mouse.column, mouse.row))
        };
        double
    }

    fn on_table_press(&mut self, mouse: MouseEvent, position: Position) {
        let layout = &self.view.layout.table;
        let area = layout.grid;
        if layout.controls.contains(position) {
            self.on_table_control_press(mouse.column);
        } else if layout.sections.contains(position) {
            let sections = self.table().map(|tab| tab.sections()).unwrap_or(&[]);
            if let Some(section) = section_at(sections, layout.sections, mouse.column) {
                self.focus_table(TableFocus::Grid);
                self.show_section(section);
            }
        } else if layout.summary.contains(position) {
            self.on_pager_press(mouse.column);
        } else if layout.filter.contains(position) || layout.order.contains(position) {
            let (focus, spot) = if layout.filter.contains(position) {
                (TableFocus::Filter, &layout.filter_text)
            } else {
                (TableFocus::Order, &layout.order_text)
            };
            let cursor = spot.as_ref().and_then(|spot| spot.char_under(position));
            self.focus_table(focus);
            if let Some(cursor) = cursor
                && let Some(field) = self.table_mut().and_then(|tab| tab.focused_field())
            {
                field.set_cursor(cursor);
            }
        } else if area.contains(position) {
            self.focus_table(TableFocus::Grid);
            if self.start_grid_drag(mouse) {
                return;
            }
            let header = self
                .table()
                .and_then(|tab| header_column_at(&tab.result, area, mouse.column, mouse.row));
            match header {
                Some(column) => {
                    if !self.is_double_click(mouse) {
                        self.sort_table(column);
                    }
                }
                None => self.press_cell(mouse),
            }
        }
    }

    /// A click on the grid of a finished compare or transfer: a column border starts a
    /// width drag, and a cell or a row number moves the cursor.
    fn on_result_press(&mut self, mouse: MouseEvent, position: Position) {
        if !self
            .active_grid()
            .is_some_and(|(_, area)| area.contains(position))
        {
            return;
        }
        self.workspace.navigator_focused = false;
        if !self.start_grid_drag(mouse) && !self.press_result_header(mouse) {
            self.press_cell(mouse);
        }
    }

    fn on_table_control_press(&mut self, column: u16) {
        let buttons = &self.view.layout.table.buttons;
        let control = buttons
            .iter()
            .find(|(_, rect)| column >= rect.x && column < rect.right());
        match control.map(|(control, _)| *control) {
            Some(TableControl::Apply) => self.apply_table(),
            Some(TableControl::Clear) => self.clear_table(),
            Some(TableControl::ApplyEdits) => {
                self.perform_on_table(Action::GridSaveEdits);
            }
            Some(TableControl::ReviewEdits) => {
                self.perform_on_table(Action::GridReviewEdits);
            }
            Some(TableControl::DiscardEdits) => {
                self.perform_on_table(Action::GridDiscardEdits);
            }
            Some(TableControl::LoadMore) => self.load_more(),
            Some(TableControl::Stop) => self.stop_table(),
            _ => {}
        }
    }

    fn on_pager_press(&mut self, column: u16) {
        let buttons = &self.view.layout.table.pager;
        let control = buttons
            .iter()
            .find(|(_, rect)| column >= rect.x && column < rect.right());
        let Some(control) = control.map(|(control, _)| *control) else {
            return;
        };
        self.focus_table(TableFocus::Grid);
        match control {
            TableControl::PreviousPage => self.previous_table_page(),
            TableControl::NextPage => self.next_table_page(),
            _ => {}
        }
    }

    /// Focuses the explorer and selects the row under the pointer. It returns the index
    /// and the row, or `None` below the last row.
    fn select_navigator_row(&mut self, mouse: MouseEvent) -> Option<(usize, Row)> {
        self.workspace.navigator_focused = true;
        let area = self.view.layout.navigator;
        let index = self.workspace.navigator.top + usize::from(mouse.row - area.y);
        let rows = self.workspace.navigator.rows(&self.workspace.connections);
        let row = rows.get(index).copied()?;
        self.workspace
            .navigator
            .select_index(index, &self.workspace.connections);
        Some((index, row))
    }

    fn on_navigator_press(&mut self, mouse: MouseEvent) {
        let area = self.view.layout.navigator;
        let Some((index, row)) = self.select_navigator_row(mouse) else {
            return;
        };
        // One click on a row of more items shows the next items.
        if matches!(row.kind, RowKind::More(_)) {
            self.workspace
                .navigator
                .show_more(&row, &self.workspace.connections);
            return;
        }
        // The mark of a branch stands after the indent of its row.
        let mark = usize::from(area.x + TREE_PAD) + row.indent() * 2;
        if usize::from(mouse.column) == mark && Navigator::is_branch(&row) {
            self.toggle(&row);
            return;
        }
        if matches!(row.kind, RowKind::Connection | RowKind::Folder) {
            self.input.drag = Some(Drag::Tree {
                connection: self.workspace.connections[row.connection].id,
                folder: row.kind == RowKind::Folder,
                origin: index,
                over: None,
            });
        }
        if self.is_double_click(mouse) {
            match row.kind {
                RowKind::Table | RowKind::View => self.open_table(&row),
                RowKind::Console => self.open_tree_console(&row),
                RowKind::Object(_) => self.open_row_definition(&row),
                // As `Enter`: the console of the connection opens.
                RowKind::Connection => self.perform(Action::NavigatorOpen, false),
                _ => {}
            }
        }
    }

    fn on_control_press(&mut self, position: Position) {
        let control = self
            .view
            .layout
            .console
            .control_buttons
            .iter()
            .find(|(_, rect)| rect.contains(position));
        let Some((control, _)) = control else {
            return;
        };
        let action = match *control {
            Control::Run => Action::Run,
            Control::Script => Action::RunScript,
            Control::Stop => Action::Stop,
            Control::Mode => Action::ToggleMode,
            Control::Commit => Action::Commit,
            Control::Rollback => Action::Rollback,
            Control::Schema => Action::ChooseSchema,
            Control::NewConsole => Action::AgentSqlToConsole,
            Control::Clear => Action::AgentSqlClear,
            Control::Access => Action::AgentSession,
            Control::Tasks => Action::AgentTasks,
        };
        self.perform(action, false);
    }

    fn on_wheel(&mut self, mouse: MouseEvent, position: Position) {
        if self.diagram_index().is_some() && self.on_diagram_wheel(mouse, position) {
            return;
        }
        let (rows, columns) = match mouse.kind {
            MouseEventKind::ScrollUp => (-WHEEL_ROWS, 0),
            MouseEventKind::ScrollDown => (WHEEL_ROWS, 0),
            MouseEventKind::ScrollLeft => (0, -WHEEL_COLUMNS),
            MouseEventKind::ScrollRight => (0, WHEEL_COLUMNS),
            _ => return,
        };
        // Only the grid and the editor move to the side.
        let vertical = columns == 0;
        if vertical
            && self.console_on_screen()
            && self.view.layout.console.parameters.area.contains(position)
        {
            let panel = &mut self.console_mut().parameters;
            panel.selected = panel
                .selected
                .saturating_add_signed(rows)
                .min(panel.fields.len().saturating_sub(1));
        } else if vertical && self.view.layout.navigator.contains(position) {
            self.workspace
                .navigator
                .move_by(rows, &self.workspace.connections);
        } else if vertical
            && self.console_on_screen()
            && self.console().showing_messages()
            && self.view.layout.console.results.contains(position)
        {
            self.console_mut().scroll_messages(rows);
        } else if self.console_on_screen()
            && self.view.layout.console.results.contains(position)
            && self.on_chart_wheel(rows > 0 || columns > 0)
        {
        } else if let Some((result, area)) = self.active_grid()
            && area.contains(position)
        {
            result.view.move_by(rows, columns, &result.table, false);
        } else if self.console_on_screen() && self.view.layout.console.editor.contains(position) {
            // The wheel scrolls the editor under the pointer and keeps the focus, as on the grid.
            self.console_mut().editor.on_mouse(mouse);
        }
    }

    fn on_drag(&mut self, mouse: MouseEvent) {
        match self.input.drag {
            Some(Drag::Column { .. }) => self.drag_column(mouse),
            Some(Drag::ColumnBar { area, grab }) => self.drag_column_bar(mouse, area, grab),
            Some(Drag::Navigator) => {
                let body = self.view.layout.body;
                let limit = body.width.saturating_sub(MIN_MAIN_WIDTH);
                let width = match self.config.preferences.explorer_side {
                    ExplorerSide::Left => mouse.column.saturating_sub(body.x),
                    // The divider is the column before the explorer.
                    ExplorerSide::Right => {
                        body.right().saturating_sub(mouse.column.saturating_add(1))
                    }
                };
                self.workspace.navigator.width = width.clamp(MIN_WIDTH.min(limit), limit);
            }
            Some(Drag::Diagram { .. }) => self.drag_diagram(mouse),
            Some(Drag::Tree { .. }) => self.drag_tree(mouse),
            Some(Drag::Editor) => {
                let area = self.view.layout.console.split;
                if area.height > 0 {
                    let rows = mouse.row.saturating_sub(area.y);
                    let ratio = u32::from(rows) * 100 / u32::from(area.height);
                    let ratio = u16::try_from(ratio).unwrap_or(MAX_EDITOR_RATIO);
                    self.view.editor_ratio = ratio.clamp(MIN_EDITOR_RATIO, MAX_EDITOR_RATIO);
                }
            }
            None => {}
        }
    }

    /// Returns the item of a drag in the explorer.
    fn drag_source(&self) -> Option<Target> {
        let Some(Drag::Tree {
            connection, folder, ..
        }) = self.input.drag
        else {
            return None;
        };
        let index = self.connection_index(connection)?;
        if folder {
            arrange::folder_of(&self.workspace.connections[index]).map(Target::Folder)
        } else {
            Some(Target::Connection(index))
        }
    }

    /// Marks the place under the pointer, and says what the release does.
    fn drag_tree(&mut self, mouse: MouseEvent) {
        let area = self.view.layout.navigator;
        let rows = self.workspace.navigator.rows(&self.workspace.connections);
        let place = area
            .contains(Position::new(mouse.column, mouse.row))
            .then(|| self.workspace.navigator.top + usize::from(mouse.row - area.y))
            .map(|index| {
                if index < rows.len() {
                    DropAt::Row(index)
                } else {
                    DropAt::End
                }
            });
        let Some(Drag::Tree { origin, over, .. }) = &mut self.input.drag else {
            return;
        };
        // The first row starts no move, so a click stays a click.
        if over.is_none() && place == Some(DropAt::Row(*origin)) {
            return;
        }
        *over = place;
        let source = self.drag_source();
        let global = source
            .as_ref()
            .and_then(|source| arrange::scope_of(&self.workspace.connections, source).ok())
            .map(|scope| scope == Scope::Global);
        self.workspace.navigator.drop_target = match place {
            Some(DropAt::Row(index)) => Some(index),
            _ => None,
        };
        self.workspace.navigator.drop_end = match (place, global) {
            (Some(DropAt::End), Some(global)) => Some(text::drop_end_row(global)),
            _ => None,
        };
        let (Some(source), Some(place)) = (source, place) else {
            self.status = Some(text::DROP_OUTSIDE.to_owned());
            return;
        };
        let name = |target: &Target| match target {
            Target::Connection(index) => self.workspace.connections[*index].name.clone(),
            Target::Folder(folder) => arrange::folder_label(&self.workspace.connections, folder),
        };
        let DropAt::Row(index) = place else {
            self.status = Some(
                match (
                    arrange::drop_at_end(&self.workspace.connections, &source),
                    global,
                ) {
                    (Ok(_), Some(global)) => text::drop_end(&name(&source), global),
                    (Err(reason), _) => reason.to_owned(),
                    (Ok(_), None) => text::MOVE_NOT_SAVED.to_owned(),
                },
            );
            return;
        };
        let row = rows[index];
        let target = row
            .folder(&self.workspace.connections)
            .map_or(Target::Connection(row.connection), Target::Folder);
        self.status = Some(
            match arrange::drop_on(&self.workspace.connections, &source, &target) {
                Err(reason) => reason.to_owned(),
                Ok(_) => match (&source, &target) {
                    (Target::Connection(index), Target::Folder(folder))
                        if arrange::leaves_folder(&self.workspace.connections, *index, folder) =>
                    {
                        text::drop_out(&name(&source), &name(&target))
                    }
                    (Target::Connection(_), Target::Folder(_)) => {
                        text::drop_into(&name(&source), &name(&target))
                    }
                    _ => text::drop_at(&name(&source), &name(&target)),
                },
            },
        );
    }

    /// Ends a drag. A drag in the explorer moves its item to the marked place.
    fn end_drag(&mut self) {
        let source = self.drag_source();
        let over = match self.input.drag.take() {
            Some(Drag::Tree { over, .. }) => over,
            _ => return,
        };
        self.workspace.navigator.drop_target = None;
        self.workspace.navigator.drop_end = None;
        let (Some(source), Some(place)) = (source, over) else {
            if over.is_none() && self.status.as_deref() == Some(text::DROP_OUTSIDE) {
                self.status = None;
            }
            return;
        };
        let row = match place {
            DropAt::Row(index) => match self
                .workspace
                .navigator
                .rows(&self.workspace.connections)
                .get(index)
            {
                Some(row) => Some(*row),
                None => return,
            },
            DropAt::End => None,
        };
        self.status = None;
        self.drop_tree_item(&source, row.as_ref());
    }

    /// A press on the horizontal bar or on a column edge of the grid starts a drag.
    fn start_grid_drag(&mut self, mouse: MouseEvent) -> bool {
        self.start_column_bar_drag(mouse) || self.start_column_drag(mouse)
    }

    /// A press on the track moves the view to that place, and a press on the thumb only
    /// holds it.
    fn start_column_bar_drag(&mut self, mouse: MouseEvent) -> bool {
        let Some((result, area)) = self.active_grid() else {
            return false;
        };
        let Some(track) = result
            .column_bar
            .clone()
            .filter(|track| track.contains(Position::new(mouse.column, mouse.row)))
        else {
            return false;
        };
        let (grab, jump) = track.press(mouse);
        if let Some(left) = jump {
            scroll_grid_columns(result, area, left);
        }
        self.input.drag = Some(Drag::ColumnBar {
            area: track.area(),
            grab,
        });
        true
    }

    /// A new size of the grid moves its bar, so the drag ends.
    fn drag_column_bar(&mut self, mouse: MouseEvent, start: Rect, grab: usize) {
        let moved = self.active_grid().is_some_and(|(result, area)| {
            let Some(track) = result.column_bar.clone().filter(|t| t.area() == start) else {
                return false;
            };
            scroll_grid_columns(result, area, track.target(mouse, grab));
            true
        });
        if !moved {
            self.input.drag = None;
        }
    }

    fn start_column_drag(&mut self, mouse: MouseEvent) -> bool {
        let Some((result, area)) = self.active_grid() else {
            return false;
        };
        let edge =
            column_edge_at(result, area, mouse.column, mouse.row).map(|column| Drag::Column {
                column,
                start: mouse.column,
                width: result.table.width(column),
            });
        self.input.drag = edge;
        self.input.drag.is_some()
    }

    fn drag_column(&mut self, mouse: MouseEvent) {
        let Some(Drag::Column {
            column,
            start,
            width,
        }) = self.input.drag
        else {
            return;
        };
        let Some((result, _)) = self.active_grid() else {
            return;
        };
        let change = isize::from(mouse.column as i16 - start as i16);
        result
            .table
            .set_width(column, width.saturating_add_signed(change));
    }

    fn point_at_cell(&mut self, mouse: MouseEvent, extend: bool) {
        let Some((result, area)) = self.active_grid() else {
            return;
        };
        if !extend && let Some(row) = grid_row_number_at(result, area, mouse.column, mouse.row) {
            result.view.select_row(row, &result.table);
        } else if let Some((row, col)) = grid_cell_at(result, area, mouse.column, mouse.row) {
            result.view.move_to(row, col, &result.table, extend);
        }
    }

    /// A click on a cell of the grid: it moves the cursor, and a second click on the same
    /// cell opens the value as `Enter`.
    fn press_cell(&mut self, mouse: MouseEvent) {
        let on_cell = self.active_grid().is_some_and(|(result, area)| {
            grid_row_number_at(result, area, mouse.column, mouse.row).is_none()
                && grid_cell_at(result, area, mouse.column, mouse.row).is_some()
        });
        self.point_at_cell(mouse, false);
        if on_cell && self.is_double_click(mouse) && self.command_available(Action::GridOpenValue) {
            self.perform(Action::GridOpenValue, false);
        }
    }
}

impl App {
    pub(super) fn on_export_mouse(&mut self, mouse: MouseEvent) {
        if !matches!(mouse.kind, MouseEventKind::Down(MouseButton::Left)) {
            return;
        }
        let position = Position::new(mouse.column, mouse.row);
        let layout = &self.view.layout.export;
        let browse = layout.browse.is_some_and(|area| area.contains(position));
        let format = layout
            .formats
            .iter()
            .position(|area| area.contains(position));
        let field = layout
            .fields
            .iter()
            .find(|(_, area)| area.contains(position))
            .map(|(field, _)| *field);
        let cursor = field.and_then(|field| click_char(&layout.texts, &field, position));
        let Some(form) = &mut self.modals.export_form else {
            return;
        };
        if browse {
            form.focus_on(Field::File);
            self.open_browser();
        } else if let Some(format) = format {
            form.open_format(format);
        } else if let Some(field) = field {
            form.focus_on(field);
            if let Some(cursor) = cursor
                && form.focus == field
            {
                form.set_cursor(cursor);
            }
            let request = form.press();
            self.on_export_request(request);
        }
    }
}

impl App {
    pub(super) fn on_import_mouse(&mut self, mouse: MouseEvent) {
        if !matches!(mouse.kind, MouseEventKind::Down(MouseButton::Left)) {
            return;
        }
        let position = Position::new(mouse.column, mouse.row);
        let layout = &self.view.layout.import;
        let browse = layout.browse.filter(|(_, area)| area.contains(position));
        let section = layout
            .sections
            .iter()
            .position(|area| area.contains(position));
        let column = layout
            .columns
            .iter()
            .find(|(_, area)| area.contains(position))
            .map(|(column, _)| *column);
        let field = layout
            .fields
            .iter()
            .find(|(_, area)| area.contains(position))
            .map(|(field, _)| *field);
        let cursor = field.and_then(|field| click_char(&layout.texts, &field, position));
        let Some(form) = &mut self.modals.import_form else {
            return;
        };
        if let Some((path, _)) = browse {
            form.focus_on(path);
            self.open_browser();
        } else if let Some(section) = section {
            form.open_section(section);
        } else if let Some(column) = column {
            form.select_column(column);
        } else if let Some(field) = field {
            form.focus_on(field);
            if let Some(cursor) = cursor
                && form.focus == field
            {
                form.set_cursor(cursor);
            }
            let action = form.press();
            self.on_import_action(action);
        }
        self.request_probe();
    }
}
