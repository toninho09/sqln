//! Diagram tabs: opening, the read, the keys, the mouse, and their place in the tab row.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseEvent, MouseEventKind};
use ratatui::layout::Position;

mod rules;

use self::rules::Target;
use super::App;
use super::auth::Use;
use super::modal::{DiagramSave, ImageKind};
use super::mouse::Drag;
use super::tables::{Screen, Tab};
use crate::console::Phase;
use crate::diagram::Focus;
use crate::diagram::layout::Direction;
use crate::diagram::sql::diagram_sql;
use crate::diagram_tab::DiagramTab;
use crate::exec::{ConnectionId, RunOptions};
use crate::grid::printable;
use crate::input::Action;
use crate::navigator::Row;
use crate::sql::Dialect;
use crate::store::file::{self, Expect, WriteError};
use crate::structure::Scope;
use crate::ui::text;

/// The rows of one turn of the mouse wheel, and the columns of a turn to the side.
const WHEEL_ROWS: i64 = 3;
const WHEEL_COLUMNS: i64 = 6;

impl App {
    pub fn diagrams(&self) -> &[DiagramTab] {
        &self.tabs.diagrams
    }

    /// Returns the diagram tab on screen.
    pub fn diagram(&self) -> Option<&DiagramTab> {
        self.diagram_index().map(|index| &self.tabs.diagrams[index])
    }

    pub(super) fn diagram_mut(&mut self) -> Option<&mut DiagramTab> {
        self.diagram_index()
            .map(|index| &mut self.tabs.diagrams[index])
    }

    /// Returns true when the console on screen receives the keys of a console: no table,
    /// no diagram, and no compare is on screen.
    pub(super) fn console_on_screen(&self) -> bool {
        self.tabs.screen == Screen::Console
    }

    /// Returns true when the home screen is on screen: no tab is open, and the active
    /// console is the hidden console.
    pub fn home(&self) -> bool {
        self.console_on_screen() && self.console().hidden
    }

    /// Returns true when an action of the diagram region has an effect now.
    pub(super) fn diagram_command_available(&self, action: Action) -> bool {
        self.diagram()
            .is_some_and(|tab| rules::command_available(tab, action))
    }

    /// Returns true when the row of the explorer can open a diagram.
    pub(super) fn can_open_diagram(&self) -> bool {
        self.workspace
            .navigator
            .current(&self.workspace.connections)
            .is_some_and(|row| self.row_diagram(&row).is_ok())
    }

    fn row_diagram(&self, row: &Row) -> Result<Target, &'static str> {
        rules::row_target(&self.workspace.connections, row)
    }

    fn focus_target(&self, connection: ConnectionId, focus: Focus) -> Result<Target, &'static str> {
        rules::focus_target(&self.workspace.connections, connection, focus)
    }

    fn schema_target(
        &self,
        connection: ConnectionId,
        chosen: Option<String>,
    ) -> Result<Target, &'static str> {
        rules::schema_target(&self.workspace.connections, connection, chosen)
    }

    /// Opens the diagram of a navigator row. A row without a diagram gives the reason.
    pub(super) fn open_row_diagram(&mut self, row: &Row) {
        let target = self.row_diagram(row);
        self.go_to_diagram(target);
    }

    /// Returns the diagram that `Ctrl+W D` opens: the row of the explorer when it has the
    /// focus, the diagram or the table of the tab, or the current schema of the console.
    fn diagram_target(&self) -> Result<Target, &'static str> {
        if self.workspace.navigator_focused {
            let row = self
                .workspace
                .navigator
                .current(&self.workspace.connections);
            return self.row_diagram(&row.ok_or(text::NO_SELECTED_CONNECTION)?);
        }
        if let Some(tab) = self.diagram() {
            return Ok(Target::Open(tab.connection, tab.focus.clone()));
        }
        let (connection, table, schema) = match self.table() {
            Some(tab) => {
                let rows = tab
                    .structure
                    .as_ref()
                    .is_none_or(|structure| structure.scope == Scope::Relation);
                (tab.connection, rows.then(|| tab.relation.clone()), None)
            }
            None => {
                let console = self.console();
                let connection = console.connection.ok_or(text::NO_SELECTED_CONNECTION)?;
                (connection, None, console.schema.clone())
            }
        };
        let dialect = self.connection(connection).map(|item| item.dialect);
        if dialect.is_none_or(Dialect::is_command_line) {
            return Err(text::DIAGRAM_REFUSED);
        }
        match table {
            Some(table) => self.focus_target(connection, Focus::Table(table)),
            None => self.schema_target(connection, schema),
        }
    }

    /// Returns true when `Ctrl+W D` opens a new diagram or selects another tab.
    pub(super) fn can_open_diagram_here(&self) -> bool {
        self.diagram_index().is_none() && self.diagram_target().is_ok()
    }

    /// Opens the diagram that `Ctrl+W D` names.
    pub(super) fn open_diagram_here(&mut self) {
        let target = self.diagram_target();
        self.go_to_diagram(target);
    }

    /// Opens a diagram, or reads the catalog that it needs first. Without a diagram, the
    /// status line gives the reason.
    fn go_to_diagram(&mut self, target: Result<Target, &'static str>) {
        match target {
            Ok(Target::Open(connection, focus)) => self.open_diagram(connection, focus),
            Ok(Target::Wait(connection)) => {
                if !self.pending.diagrams.contains(&connection) {
                    self.pending.diagrams.push(connection);
                }
                if !self.ensure_catalog(connection) {
                    self.pending.diagrams.retain(|id| *id != connection);
                }
            }
            Err(reason) => self.status = Some(reason.to_owned()),
        }
    }

    /// Opens the diagram that waited for the catalog of a connection. A failed read
    /// already shows its reason. The other waiting diagrams keep their places.
    pub(super) fn open_pending_diagram(&mut self, connection: ConnectionId, loaded: bool) {
        let Some(index) = self
            .pending
            .diagrams
            .iter()
            .position(|id| *id == connection)
        else {
            return;
        };
        self.pending.diagrams.remove(index);
        if loaded {
            let target = self.schema_target(connection, None);
            self.go_to_diagram(target);
        }
    }

    /// Opens a diagram tab. A diagram that is open only gets the focus. For a source
    /// without tables, the status line gives the reason.
    pub(super) fn open_diagram(&mut self, connection: ConnectionId, focus: Focus) {
        if self.config_blocked() {
            return;
        }
        let Some(dialect) = self.connection(connection).map(|item| item.dialect) else {
            return;
        };
        if diagram_sql(dialect, focus.schema()).is_none() {
            self.status = Some(text::DIAGRAM_REFUSED.to_owned());
            return;
        }
        if let Some(index) = self
            .tabs
            .diagrams
            .iter()
            .position(|tab| tab.is(connection, &focus))
        {
            self.select_diagram(index);
            self.workspace.navigator_focused = false;
            return;
        }
        let Some(id) = self
            .runtime
            .manager
            .as_mut()
            .and_then(|manager| manager.open_console(connection))
        else {
            return;
        };
        let opened = self.next_tab_place();
        self.tabs
            .diagrams
            .push(DiagramTab::new(id, connection, focus, opened));
        self.select_diagram(self.tabs.diagrams.len() - 1);
        self.workspace.navigator_focused = false;
        self.read_diagram();
    }

    pub(super) fn select_diagram(&mut self, index: usize) {
        if index < self.tabs.diagrams.len() {
            self.console_mut().editor.close_suggestions();
            if self.diagram_index() != Some(index) {
                self.leave_tab();
            }
            self.tabs.screen = Screen::Diagram(index);
        }
    }

    /// Reads the diagram on screen again.
    pub(super) fn read_diagram(&mut self) {
        let Some(tab) = self.diagram() else { return };
        if tab.is_busy() {
            self.status = Some(text::TABLE_BUSY.to_owned());
            return;
        }
        let (console, connection) = (tab.id, tab.connection);
        let dialect = self.connection(connection).map(|item| item.dialect);
        let Some(statements) = dialect.and_then(|dialect| tab.statements(dialect)) else {
            return;
        };
        if self.config_blocked() {
            return;
        }
        self.agent.release_retired(console);
        self.authorize(
            connection,
            Use::Diagram {
                console,
                connection,
                statements,
            },
        );
    }

    /// Starts the read that the user authorized. The tab must still be open.
    pub(super) fn start_diagram_read(
        &mut self,
        console: crate::exec::ConsoleId,
        connection: ConnectionId,
        statements: Vec<String>,
    ) {
        let Some(manager) = &self.runtime.manager else {
            return;
        };
        let Some(tab) = self
            .tabs
            .diagrams
            .iter_mut()
            .find(|tab| tab.id == console && tab.connection == connection)
        else {
            return;
        };
        // The diagram needs each row, so only the budget limits the read.
        let options = RunOptions {
            row_cap: Some(usize::MAX),
            skip_audit: true,
            copy_input: None,
            row_limit: None,
            row_limit_unattended: false,
            ..RunOptions::default()
        };
        let execution = self.agent.run(manager, console, statements, options);
        tab.started(execution);
    }

    fn stop_diagram(&mut self) {
        let Some(index) = self.diagram_index() else {
            return;
        };
        if self.cancel_agent_console(self.tabs.diagrams[index].id) {
            return;
        }
        if self.cancel_auth_console(self.tabs.diagrams[index].id) {
            return;
        }
        let tab = &mut self.tabs.diagrams[index];
        if !tab.is_busy() {
            return;
        }
        if let Some(manager) = &self.runtime.manager {
            manager.stop(tab.id);
            tab.phase = Phase::Stopping;
        }
    }

    /// Closes a diagram tab, and the rows of a read in progress leave the budget. The tab
    /// at the same place of the tab row takes the screen.
    pub(super) fn close_diagram(&mut self, index: usize) {
        self.close_item(Tab::Diagram(index), |app| &mut app.tabs.diagrams);
    }

    /// Applies an action to the diagram on screen. It returns false for an action that
    /// does not belong to the diagram.
    pub(super) fn perform_on_diagram(&mut self, action: Action) -> bool {
        let Some(index) = self.diagram_index() else {
            return false;
        };
        let tab = &mut self.tabs.diagrams[index];
        match action {
            Action::DiagramUp => tab.select(Direction::Up),
            Action::DiagramDown => tab.select(Direction::Down),
            Action::DiagramLeft => tab.select(Direction::Left),
            Action::DiagramRight => tab.select(Direction::Right),
            Action::DiagramPanUp => tab.pan_step(Direction::Up),
            Action::DiagramPanDown => tab.pan_step(Direction::Down),
            Action::DiagramPanLeft => tab.pan_step(Direction::Left),
            Action::DiagramPanRight => tab.pan_step(Direction::Right),
            Action::DiagramPageUp => tab.page(false),
            Action::DiagramPageDown => tab.page(true),
            Action::DiagramKeysOnly => tab.toggle_keys_only(),
            Action::DiagramZoomIn | Action::DiagramZoomOut => {
                let more = action == Action::DiagramZoomIn;
                let changed = if more { tab.zoom_in() } else { tab.zoom_out() };
                if !changed {
                    self.status = Some(
                        if more {
                            text::DIAGRAM_ZOOM_MAX
                        } else {
                            text::DIAGRAM_ZOOM_MIN
                        }
                        .to_owned(),
                    );
                }
            }
            Action::DiagramSearch => tab.open_search(),
            Action::DiagramSearchNext | Action::DiagramSearchPrevious => {
                let forward = action == Action::DiagramSearchNext;
                let reason = if tab.search.is_none() {
                    text::DIAGRAM_NO_SEARCH
                } else {
                    text::DIAGRAM_NO_MATCH
                };
                if !tab.search_step(forward) {
                    self.status = Some(reason.to_owned());
                }
            }
            _ => return self.perform_on_diagram_tab(action, index),
        }
        true
    }

    /// Applies an action of the diagram on screen that acts outside its picture.
    fn perform_on_diagram_tab(&mut self, action: Action, index: usize) -> bool {
        let tab = &self.tabs.diagrams[index];
        match action {
            Action::DiagramReload => self.read_diagram(),
            Action::DiagramExport => {
                if tab.model.entities.is_empty() {
                    self.status = Some(text::DIAGRAM_EMPTY_EXPORT.to_owned());
                } else {
                    let name = rules::default_file_name(tab);
                    self.modals.diagram_save = Some(DiagramSave::new(tab.id, &name));
                }
            }
            Action::DiagramCopy => {
                let effect = rules::copy(tab);
                self.apply(effect);
            }
            Action::DiagramOpen | Action::DiagramStructure => {
                let connection = tab.connection;
                let Some(relation) = tab.selected_relation() else {
                    return true;
                };
                if action == Action::DiagramOpen {
                    self.open_relation(connection, relation, false, None);
                } else {
                    let name = relation.relation.clone();
                    self.open_structure(connection, Scope::Relation, relation, name);
                }
            }
            Action::Stop => self.stop_diagram(),
            Action::CloseTab => self.close_diagram(index),
            action if rules::ignores(action) => {}
            _ => return false,
        }
        true
    }

    /// Applies a key to the text of the search of the diagram on screen. `Enter` keeps the
    /// matches and gives the keys back to the diagram, and `Esc` closes the search.
    pub(super) fn on_diagram_search_key(&mut self, key: KeyEvent) {
        let Some(tab) = self.diagram_mut() else {
            return;
        };
        match key.code {
            KeyCode::Enter => tab.keep_search(),
            KeyCode::Esc => tab.close_search(),
            KeyCode::Backspace => tab.search_backspace(),
            KeyCode::Char(c) if (key.modifiers - KeyModifiers::SHIFT).is_empty() => {
                tab.search_type(c);
            }
            _ => {}
        }
    }

    /// Writes the picture of a diagram as SVG in a new file. A name that cannot be used
    /// keeps the prompt open with the reason.
    pub(super) fn save_diagram(&mut self, name: &str) {
        let Some(window) = &self.modals.diagram_save else {
            return;
        };
        let (id, kind, scale) = (window.tab, window.kind, window.scale);
        let refuse = |app: &mut App, reason: String| {
            if let Some(window) = &mut app.modals.diagram_save {
                window.note = Some(reason);
            }
        };
        let path = match rules::save_path(name) {
            Ok(path) => path,
            Err(reason) => return refuse(self, reason),
        };
        let svg = match kind {
            ImageKind::Diagram => {
                let Some(tab) = self.tabs.diagrams.iter().find(|tab| tab.id == id) else {
                    self.modals.diagram_save = None;
                    return;
                };
                tab.svg_scaled(scale)
            }
            ImageKind::Chart => match self.chart_svg(id, scale) {
                Ok(svg) => svg,
                Err(reason) => return refuse(self, reason),
            },
        };
        match file::write_atomic(&path, svg.as_bytes(), Expect::Missing) {
            Ok(_) => {
                self.modals.diagram_save = None;
                let shown = printable(&path.display().to_string());
                self.status = Some(match kind {
                    ImageKind::Diagram => text::diagram_saved(&shown),
                    ImageKind::Chart => text::chart_saved(&shown),
                });
            }
            Err(WriteError::Changed) => refuse(self, text::DIAGRAM_SAVE_EXISTS.to_owned()),
            Err(error) => refuse(self, text::export_failed(&error.to_string())),
        }
    }

    /// Selects the box under a click and starts a drag of the view.
    pub(super) fn on_diagram_press(&mut self, mouse: MouseEvent, position: Position) {
        let area = self.view.layout.diagram;
        if !area.contains(position) {
            return;
        }
        self.workspace.navigator_focused = false;
        if let Some(tab) = self.diagram_mut() {
            tab.select_at(mouse.column - area.x, mouse.row - area.y);
        }
        self.input.drag = Some(Drag::Diagram {
            column: mouse.column,
            row: mouse.row,
        });
    }

    /// Moves the view with the mouse, so the picture follows the pointer.
    pub(super) fn drag_diagram(&mut self, mouse: MouseEvent) {
        let Some(Drag::Diagram { column, row }) = self.input.drag else {
            return;
        };
        if let Some(tab) = self.diagram_mut() {
            tab.pan(
                i64::from(column) - i64::from(mouse.column),
                i64::from(row) - i64::from(mouse.row),
            );
        }
        self.input.drag = Some(Drag::Diagram {
            column: mouse.column,
            row: mouse.row,
        });
    }

    /// Moves the view with the wheel. It returns false when the pointer is not on the
    /// picture.
    pub(super) fn on_diagram_wheel(&mut self, mouse: MouseEvent, position: Position) -> bool {
        if !self.view.layout.diagram.contains(position) {
            return false;
        }
        let Some(tab) = self.diagram_mut() else {
            return false;
        };
        match mouse.kind {
            MouseEventKind::ScrollUp => tab.pan(0, -WHEEL_ROWS),
            MouseEventKind::ScrollDown => tab.pan(0, WHEEL_ROWS),
            MouseEventKind::ScrollLeft => tab.pan(-WHEEL_COLUMNS, 0),
            MouseEventKind::ScrollRight => tab.pan(WHEEL_COLUMNS, 0),
            _ => {}
        }
        true
    }
}
