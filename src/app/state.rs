//! The parts of the application state. Each method of a part borrows only that part,
//! so a caller can hold two parts at once.

use super::*;
use crate::connector::sqlite::SqliteTarget;

/// The connections of the session, their tree, and the rules of a console without one.
pub(super) struct Workspace {
    pub(super) connections: Vec<Connection>,
    pub(super) navigator: Navigator,
    pub(super) navigator_focused: bool,
    /// The catalog of a console without a connection.
    pub(super) fallback_catalog: Option<Catalog>,
    /// The SQL rules of a console that has no connection.
    pub(super) fallback_dialect: Dialect,
    /// The saved connection that `--read-only` keeps read-only. Its definition does
    /// not change, so no save writes the option.
    pub(super) session_read_only: Option<ConnectionKey>,
}

impl Workspace {
    /// Returns true when `--read-only` applies to the saved connection `id`.
    pub(super) fn is_session_read_only(&self, id: ConnectionId) -> bool {
        let key = self.connection(id).and_then(|item| item.key());
        key.is_some() && key == self.session_read_only.as_ref()
    }

    pub(super) fn connection(&self, id: ConnectionId) -> Option<&Connection> {
        self.connections
            .iter()
            .find(|connection| connection.id == id)
    }

    pub(super) fn connection_mut(&mut self, id: ConnectionId) -> Option<&mut Connection> {
        self.connections
            .iter_mut()
            .find(|connection| connection.id == id)
    }

    /// Returns the catalog that a connection already read.
    pub(super) fn catalog(&self, id: ConnectionId) -> Option<&Catalog> {
        self.connection(id)?.catalog()
    }

    /// Returns the catalog of an editor: the catalog of its connection, or the fallback
    /// catalog for a console without a connection.
    pub(super) fn editor_catalog(
        &self,
        connection: Option<ConnectionId>,
        console_connection: Option<ConnectionId>,
    ) -> Option<&Catalog> {
        match connection {
            Some(id) => self.catalog(id),
            None if console_connection.is_none() => self.fallback_catalog.as_ref(),
            None => None,
        }
    }
}

/// The execution manager, its events, and the memory budget of the results.
pub(super) struct Runtime {
    pub(super) manager: Option<Manager>,
    pub(super) events: Option<Receiver<ExecEvent>>,
    /// True when the last read found execution events.
    pub(super) events_flow: bool,
    /// Wakes the main loop when background work delivers a result.
    pub(super) wake: crate::wake::Wake,
    pub(super) budget: Arc<Budget>,
    /// The hash of the consoles, names, and active console that the manager knows for the
    /// command history. An equal hash skips the update.
    pub(super) history_signature: Option<u64>,
}

/// The settings of the files and of the command line, and the files that hold them.
pub(super) struct Config {
    pub(super) settings: Settings,
    pub(super) preferences: Preferences,
    pub(super) keymap: Keymap,
    pub(super) database: Option<PathBuf>,
    /// The connection options of the command line for `database`.
    pub(super) target_options: crate::connector::target::ConnectionOptions,
    /// The files of the application. It is `None` when nothing loads or saves.
    pub(super) persist: Option<persist::Persist>,
}

impl Config {
    /// Returns the definition of the file of the command line. It follows the limits of
    /// the settings, and the connection options of the command line replace them.
    pub(super) fn sqlite_definition(&self, target: SqliteTarget) -> Result<Definition, String> {
        let mut definition = Definition::sqlite(target);
        definition.max_connections = self.settings.max_connections;
        definition.connect_timeout = self.settings.connect_timeout;
        definition.sql_timeout = self.settings.sql_timeout;
        definition.idle_timeout = self.settings.idle_timeout;
        definition.apply(&self.target_options)?;
        Ok(definition)
    }

    /// Returns the settings of a connection: the saved settings, those of its definition,
    /// and the read-only mode of `--read-only`.
    pub(super) fn connection_settings(
        &self,
        workspace: &Workspace,
        id: Option<ConnectionId>,
        definition: Option<&Definition>,
    ) -> Settings {
        let mut settings = definition.map_or_else(
            || self.settings.clone(),
            |definition| definition.settings(&self.settings),
        );
        settings.read_only |= id.is_some_and(|id| workspace.is_session_read_only(id));
        settings
    }
}

/// The look of the current frame and the areas that the last frame drew.
pub(super) struct View {
    /// The theme of the current frame. `choose_theme` writes it at the start of each
    /// frame, so a change of tab or of a choice needs no other step.
    pub(super) theme: Theme,
    pub(super) layout: ScreenLayout,
    pub(super) editor_ratio: u16,
    pub(super) notice: Notice,
}

/// The screen areas of the last frame. The mouse uses them.
#[derive(Clone, Debug, Default)]
pub(super) struct ScreenLayout {
    pub(super) navigator_title: Rect,
    /// The field of the filter of the tree.
    pub(super) navigator_filter: Rect,
    /// The rows of the tree, without its title and without the field of its filter.
    pub(super) navigator: Rect,
    /// The full name of the cursor row of the tree, when the row shows a different text.
    pub(super) tree_name: Option<String>,
    pub(super) divider: Option<u16>,
    pub(super) main_tabs: Vec<MainTab>,
    /// The **Quit** button at the right end of the main tabs.
    pub(super) quit: Rect,
    /// The **Menu** button before **Quit**. It opens the command palette.
    pub(super) menu: Rect,
    pub(super) agent_bar: crate::ui::agent::BarTargets,
    pub(super) agent_card: crate::ui::agent::CardTargets,
    /// The item of the card in the last frame. A click acts on this item.
    pub(super) agent_notice: Option<agent::Notice>,
    pub(super) body: Rect,
    pub(super) console: ConsoleLayout,
    pub(super) table: TableLayout,
    /// The picture of the diagram on screen.
    pub(super) diagram: Rect,
    /// The grid of the compare on screen.
    pub(super) compare: Rect,
    /// The grid of the transfer tab on screen.
    pub(super) transfer: Rect,
    /// The input of the open text prompt: rename, the file of a picture, or an AI request.
    pub(super) text_prompt: crate::ui::prompt::TextPromptLayout,
    pub(super) compare_form: CompareLayout,
    pub(super) transfer_form: crate::ui::transfer::TransferLayout,
    pub(super) table_form: crate::ui::table_form::TableFormLayout,
    pub(super) overlay: Rect,
    pub(super) form: FormLayout,
    pub(super) settings: SettingsLayout,
    pub(super) export: ExportLayout,
    pub(super) import: ImportLayout,
    pub(super) edit: crate::ui::data_edit::EditLayout,
    /// The area of the startup SQL window of the connection form.
    pub(super) startup: ratatui::layout::Rect,
    pub(super) conflicts: ConflictLayout,
    pub(super) password: crate::ui::prompt::PasswordLayout,
    /// The options of the open dialog, with the row of those options and the
    /// serial of the dialog that the frame drew.
    pub(super) dialog: (Vec<(u16, u16, usize)>, u16, u64),
    /// The area of the open list, with the index of its first row.
    pub(super) picker: crate::ui::kit::list::ListPlace,
    /// The list of the command palette, with the index of its first row.
    pub(super) palette: crate::ui::kit::list::ListPlace,
    /// The list of the query history, with the index of its first row.
    pub(super) history: crate::ui::kit::list::ListPlace,
    /// The list of the statement runs, with the index of its first row.
    pub(super) runs: crate::ui::kit::list::ListPlace,
    /// The list of the file browser, with the index of its first row.
    pub(super) browser: (Rect, usize),
}

/// The settings of `config.json` that the application reads on each use. A reload of the
/// configuration writes them together in `apply_config`.
pub(super) struct Preferences {
    pub(super) keyboard: KeyboardMode,
    pub(super) undo_limit: usize,
    pub(super) suggestion_keys: SuggestionKeys,
    pub(super) explorer_side: ExplorerSide,
    pub(super) show_system_commands: bool,
    pub(super) pin_sessions: bool,
    pub(super) header_sort: HeaderSort,
    pub(super) chart_numbers: crate::store::config::NumberFormat,
}

/// The state of the message on the clock and of the bell.
#[derive(Default)]
pub(super) struct Notice {
    /// The message on the clock, with the time of its first frame.
    pub(super) shown: Option<(String, Instant)>,
    /// True when a long run ended and the main loop did not ring the bell yet.
    pub(super) bell: bool,
}

/// Work that waits for a read or an answer before it continues.
pub(super) struct Pending {
    /// A SQL template that waits for the columns of its relation.
    pub(super) sql: Option<(SqlRequest, Template)>,
    /// The connections whose diagrams wait for their catalogs, which give the current
    /// schemas.
    pub(super) diagrams: Vec<ConnectionId>,
    /// The connection that waits for the `.sql` file of an open.
    pub(super) sql_file_open: Option<ConnectionId>,
    /// The file of a `COPY ... FROM STDIN` that waits for the browser or for its run.
    pub(super) copy_file: super::copy_file::CopyFile,
    /// The file that waits for the answer of the copy-or-linked question.
    pub(super) sql_file: Option<sql_file::PendingSqlFile>,
    /// The table tab whose key `F` or `P` waits for the keys of its table, and true for
    /// `P`, which shows the row of the key.
    pub(super) follow: Option<(ConsoleId, bool)>,
    /// A table tab that opens the import dialog after its first page.
    pub(super) import: Option<ConsoleId>,
    /// The runs that wait for a session to read the dialect of the server.
    pub(super) dialects: Vec<run_sql::DialectWait>,
    /// The reason of the last failed read of the server mode of each connection, until
    /// an agent request takes it.
    pub(super) dialect_failures: Vec<(ConnectionId, String)>,
    /// The column window that waits for the columns of its relation.
    pub(super) peek: Option<super::objects::Inspected>,
    /// A console that opens the object under its cursor when the catalog arrives.
    pub(super) open_object: Option<(ConsoleId, String, usize, super::objects::ObjectIntent)>,
}

/// The reads, exports, imports, and writes in progress.
#[derive(Default)]
pub(super) struct Background {
    pub(super) analysis: Option<crate::analysis::Job>,
    pub(super) exports: export::Exports,
    /// The imports in progress, with at most one for each tab.
    pub(super) imports: Vec<import::ImportRun>,
    /// The runs of a statement on another connection in progress.
    pub(super) remote_runs: Vec<remote_run::RemoteRead>,
    /// The reads of a DDL in progress.
    pub(super) definitions: Vec<definition::DefinitionRead>,
    /// The answers of the file reads of the import dialog.
    pub(super) import_probes: import::ProbeChannel,
    /// The answers of the writes out of the interface thread.
    pub(super) writes: connections::WriteAnswers,
    /// The answers of the catalog cache reads.
    pub(super) cached_catalogs: connections::CachedCatalogs,
    /// The answers of the downloads of a DuckDB extension.
    pub(super) installs: connections::Installs,
    /// The slices of rows that the global search reads from the files.
    pub(super) search: super::search::SearchChannel,
    /// The search of the window "Where used".
    pub(super) usages: Option<super::usages::UsageSearch>,
}

/// The first choices of the next export and import dialogs.
pub(super) struct Choices {
    pub(super) export: ExportChoices,
    pub(super) import: ImportChoices,
}

/// The counters that name new consoles, tests, and catalog reads.
pub(super) struct Counters {
    pub(super) next_console_number: usize,
    pub(super) next_unbound_console: ConsoleId,
    pub(super) next_test: u64,
    /// The count of copies of network data files. A late event of a stopped copy names
    /// an older count.
    pub(super) url_copies: u64,
    /// The count of catalog reads. A new `Connection` keeps its id, so one count serves all.
    pub(super) catalog_reads: u64,
}

/// The theme sources: the terminal, the environment, the choices of the files, and the custom themes.
pub(super) struct Appearance {
    /// The theme of the terminal, before the choices of the configuration.
    pub(super) terminal_theme: Theme,
    pub(super) color_env: ColorEnv,
    /// The `theme` and `icons` choices of the files.
    pub(super) choices: (Option<ThemeName>, Option<IconName>),
    /// The custom themes of both scopes, after the precedence.
    pub(super) custom_themes: ThemeCatalog,
}

/// The times of the main loop.
pub(super) struct Clock {
    /// The start of the application, for the pictures of the mark of a run.
    pub(super) started: Instant,
    /// The time of the last step of the main loop. The screen uses it for each run.
    pub(super) now: Instant,
    pub(super) run_frame: usize,
    /// The whole minutes of the open transaction on screen in the last frame.
    pub(super) transaction_minute: Option<u64>,
}

/// The state of a key sequence, a command page, and the mouse.
pub(super) struct InputState {
    /// The region and keys of a sequence that needs more keys.
    pub(super) pending_key: Option<(Region, Vec<Chord>)>,
    /// The region of the command page that waits for its next key.
    pub(super) command_page: Option<Region>,
    pub(super) drag: Option<Drag>,
    /// The time and the place of the last click in the navigator.
    pub(super) last_click: Option<(Instant, u16, u16)>,
}
