//! The right button: it places the cursor as the left button, then opens the commands of
//! the panel under the pointer. Outside a panel it opens the palette.

use crossterm::event::MouseEvent;
use ratatui::layout::Position;

use super::super::{App, Picker, PickerKind, Screen};
use crate::console::Focus;
use crate::input::{Action, Region};
use crate::table::TableFocus;
use crate::ui::text;

impl App {
    pub(in crate::app) fn on_context_press(&mut self, mouse: MouseEvent, position: Position) {
        self.input.pending_key = None;
        self.input.command_page = None;
        if self.point_for_menu(mouse, position) {
            self.open_command_menu(position);
        } else {
            self.perform(Action::OpenPalette, false);
        }
    }

    /// Places the cursor under the pointer without a drag and without a double click.
    /// Returns false when the pointer is outside a panel with commands.
    fn point_for_menu(&mut self, mouse: MouseEvent, position: Position) -> bool {
        let layout = &self.view.layout;
        if layout.navigator.contains(position) {
            self.select_navigator_row(mouse);
            return true;
        }
        if layout.body.contains(position) && !layout.navigator_filter.contains(position) {
            return match self.tabs.screen {
                Screen::Diagram(_) => self.point_diagram(mouse, position),
                Screen::Compare(_) | Screen::Transfer(_) => self.point_grid(mouse, position),
                Screen::Table(_) => {
                    let table = &self.view.layout.table;
                    let in_grid = table.grid.contains(position);
                    // The fields, the buttons, and the pager act on the table, so they
                    // open the commands of the table and keep the cursor of the grid.
                    let on_bar = [
                        table.filter,
                        table.order,
                        table.controls,
                        table.sections,
                        table.summary,
                    ]
                    .iter()
                    .chain(table.pager.iter().map(|(_, area)| area))
                    .any(|area| area.contains(position));
                    if in_grid || on_bar {
                        self.workspace.navigator_focused = false;
                        self.focus_table(TableFocus::Grid);
                    }
                    on_bar || (in_grid && self.point_grid(mouse, position))
                }
                Screen::Console => self.point_console(mouse, position),
            };
        }
        false
    }

    fn point_diagram(&mut self, mouse: MouseEvent, position: Position) -> bool {
        let area = self.view.layout.diagram;
        if !area.contains(position) {
            return false;
        }
        self.workspace.navigator_focused = false;
        if let Some(tab) = self.diagram_mut() {
            tab.select_at(mouse.column - area.x, mouse.row - area.y);
        }
        true
    }

    /// Moves the cursor of the grid to the cell or the row under the pointer. The header
    /// and a chart keep the cursor.
    fn point_grid(&mut self, mouse: MouseEvent, position: Position) -> bool {
        if !self
            .active_grid()
            .is_some_and(|(_, area)| area.contains(position))
        {
            return self.console_on_screen() && self.view.layout.console.results.contains(position);
        }
        self.workspace.navigator_focused = false;
        self.point_at_cell(mouse, false);
        true
    }

    fn point_console(&mut self, mouse: MouseEvent, position: Position) -> bool {
        let layout = &self.view.layout.console;
        // The panel of the parameters selects the row under the pointer and keeps the
        // text of its fields.
        if layout.parameters.area.contains(position) {
            let parameters = &layout.parameters;
            let on_field = parameters.rows.iter().find_map(|(index, areas)| {
                areas
                    .iter()
                    .any(|area| area.contains(position))
                    .then_some(*index)
            });
            let on_name = parameters
                .names
                .iter()
                .find(|(_, area)| area.contains(position))
                .map(|(index, _)| *index);
            let row = on_field.or(on_name);
            self.workspace.navigator_focused = false;
            let console = self.console_mut();
            console.focus = Focus::Parameters;
            console.editor.close_suggestions();
            if let Some(index) = row {
                console.parameters.selected = index;
            }
            return true;
        }
        // The buttons of the console run its SQL, so they open the commands of the
        // editor and keep its cursor.
        if layout.controls.contains(position) {
            self.workspace.navigator_focused = false;
            self.console_mut().focus = Focus::Editor;
            return true;
        }
        if layout.editor.contains(position) && !layout.tabs.contains(position) {
            self.workspace.navigator_focused = false;
            let console = self.console_mut();
            console.focus = Focus::Editor;
            console.editor.close_suggestions();
            console.editor.point_for_menu(mouse.column, mouse.row);
            return true;
        }
        if layout.results.contains(position) {
            self.workspace.navigator_focused = false;
            self.console_mut().focus = Focus::Results;
            return self.point_grid(mouse, position);
        }
        false
    }

    /// Opens the commands of the focused panel as a list, with the commands that have no
    /// key too. A panel without commands opens the palette.
    fn open_command_menu(&mut self, at: Position) {
        // `None` is the panel of the query parameters, which has no region of keys.
        let region = self.context_region();
        if region.is_none() && !self.parameters_focused() {
            self.perform(Action::OpenPalette, false);
            return;
        }
        let actions = self.menu_actions(region);
        if actions.is_empty() {
            self.perform(Action::OpenPalette, false);
            return;
        }
        let items = actions
            .iter()
            .map(|action| self.command_label(*action).to_owned())
            .collect();
        let keys = actions
            .iter()
            .map(|action| self.shown_key(*action).unwrap_or_default())
            .collect();
        let title = match region {
            Some(Region::Navigator) => self.explorer_menu_title(),
            Some(_) => self.context_menu_title(),
            None => text::PARAMETERS_TITLE.to_owned(),
        };
        // The menu of the mouse has no prefix key, so the title names only the panel.
        let title = title
            .trim()
            .trim_start_matches(text::TITLE_PREFIX)
            .trim_start_matches(" · ")
            .to_owned();
        self.modals.picker = Some(Picker {
            kind: PickerKind::Commands {
                region,
                actions,
                keys,
                at,
            },
            title,
            items,
            cursor: 0,
            loading: false,
        });
    }

    /// True when the focus is in the panel of the query parameters of the console.
    fn parameters_focused(&self) -> bool {
        !self.workspace.navigator_focused
            && self.console_on_screen()
            && self.console().focus == Focus::Parameters
    }

    /// The commands of the menu. A running task puts **Stop** first. The editor starts
    /// with the commands of its SQL, which are global keys, as on the first page of
    /// `Ctrl+W`.
    /// The panel of the parameters lists the runs that read them and its collapse.
    fn menu_actions(&self, region: Option<Region>) -> Vec<Action> {
        use Action::*;
        let sql: &[Action] = match region {
            Some(Region::Editor) => &[
                Run,
                RunScript,
                RunSubquery,
                Explain,
                ExplainAnalyze,
                FormatSql,
                ToggleComment,
            ],
            None => &[Run, RunScript, ToggleParameters],
            Some(_) => &[],
        };
        let first = std::iter::once(Stop)
            .chain(sql.iter().copied())
            .filter(|action| self.command_available(*action));
        let panel = region.map(|region| self.context_commands(region));
        let mut actions = Vec::new();
        for action in first.chain(panel.into_iter().flatten()) {
            if !actions.contains(&action) {
                actions.push(action);
            }
        }
        actions
    }

    /// Runs the command of a row of the menu, or explains why it no longer applies.
    pub(in crate::app) fn choose_menu_command(&mut self, region: Option<Region>, action: Action) {
        let same_panel = match region {
            Some(_) => self.context_region() == region,
            None => self.context_region().is_none() && self.parameters_focused(),
        };
        if same_panel && self.command_available(action) {
            self.perform(action, false);
        } else {
            self.status = Some(text::menu_command_gone(self.command_label(action)));
        }
    }
}
