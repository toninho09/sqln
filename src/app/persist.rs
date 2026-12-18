//! The files of the running application: the configuration, the autosave of the
//! consoles, the changes that other programs make, and the state of the session.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use super::history::HistoryLog;
use super::profile::ProfileLog;
use super::{App, DialogAction, Options};
use crate::arrange::Arrangement;
use crate::connection::{Connection, ConnectionKey, Definition, refresh_labels};
use crate::connector::kafka::command::DEFAULT_SCAN;
use crate::editor::{KeyboardMode, SqlEditor};
use crate::exec::Settings;
use crate::exec::{ConnectionId, ConsoleId};
use crate::export::ExportChoices;
use crate::import::ImportChoices;
use crate::script_file::{SaveWorker, Trouble};
use crate::settings::SettingsForm;
use crate::store::audit::AuditWriter;
use crate::store::config::{self, Change, Config, ConfigError, CredentialName, Loaded, Stored};
use crate::store::scripts::{self, ScriptMeta};
use crate::store::workspace::{self, EditorState, Position};
use crate::store::{self, Root, Scope, Store};
use crate::store::{file, history};
use crate::ui::schemes::Scheme;
use crate::ui::text;
use crate::ui::theme::{CustomTheme, ThemeCatalog};

mod configuration;
mod consoles;
mod exit;
mod saves;
mod settings;

/// The time between two checks of the files for a change by another program.
const POLL_EVERY: Duration = Duration::from_secs(1);

#[cfg(test)]
mod tests;

#[derive(Default)]
pub(super) struct SaveIntent {
    manual: bool,
    close: bool,
    associate: Option<ConnectionId>,
    overwrite: bool,
    metadata: bool,
    association_running: Option<ConnectionId>,
    rename: Option<(String, String)>,
}

pub(super) struct Persist {
    worker: SaveWorker,
    pub(super) saves: HashMap<ConsoleId, SaveIntent>,
    pub store: Store,
    /// The hash of each configuration file at the last load or check.
    pub hashes: Vec<(Scope, Option<u64>)>,
    /// The hash of the themes folder of each scope at the last load or check.
    pub(super) theme_hashes: Vec<(Scope, Option<u64>)>,
    /// The stamp of each configuration file at the last check. An equal stamp skips the
    /// read and the hash; a scope that is absent was not checked yet.
    config_stamps: Vec<(Scope, Option<file::Stamp>)>,
    /// The stamp of the themes folder of each scope at the last check.
    theme_stamps: Vec<(Scope, Option<u64>)>,
    /// The last list of the saved consoles of each scope.
    pub(super) scripts: scripts::ListCache,
    /// The error of the last load. It blocks the connections to databases.
    pub error: Option<ConfigError>,
    /// The scripts whose problem the user already saw. They stay paused.
    pub presented: HashSet<String>,
    next_poll: Instant,
    /// True while a question about a changed configuration is open.
    config_prompt: bool,
    /// The folder where the user can start a project.
    project_offer: Option<PathBuf>,
    /// True when the start opens the tabs of the last session.
    pub reopen_tabs: bool,
    /// False when the list of tabs in the file must stay as it is.
    pub tabs_known: bool,
    /// True when each statement of a console goes to the history file.
    pub query_history: bool,
    /// True when the value window opens a JSON value in its formatted form.
    pub format_json: bool,
    /// True when a range result of PromQL or LogQL opens as a chart.
    pub chart_auto_open: bool,
    /// A run of this time or more rings the bell at its end. The value 0 stops the bell.
    pub bell_after_seconds: u64,
    /// A write on a production connection that changes more rows waits for Commit or
    /// Rollback. The value 0 turns the limit off.
    pub production_row_limit: u64,
    pub history: HistoryLog,
    pub profile: ProfileLog,
    /// True when each statement on a production connection goes to the audit log.
    pub audit_production: bool,
    /// The writer of the audit log. It stays while the option is on.
    pub audit: Option<AuditWriter>,
    /// True after a failed write of the audit log, so the warning shows once.
    audit_warned: bool,
}

/// Records the stamp of a scope. It returns true when the stamp differs from the last
/// one, or when the scope has no stamp yet, so the caller reads the file.
fn moved<T: PartialEq>(stamps: &mut Vec<(Scope, T)>, scope: Scope, stamp: T) -> bool {
    match stamps.iter_mut().find(|(item, _)| *item == scope) {
        Some((_, known)) if *known == stamp => false,
        Some((_, known)) => {
            *known = stamp;
            true
        }
        None => {
            stamps.push((scope, stamp));
            true
        }
    }
}

/// Reads the custom themes of both scopes. A project id wins over a global id
/// with the same name, and a file that cannot load gives a note.
/// The settings dialog with the hashes of the files that it read.
pub(super) struct LoadedSettings {
    pub(super) form: SettingsForm,
    pub(super) hashes: Vec<(Scope, Option<u64>)>,
    /// The first note of the custom themes.
    pub(super) note: Option<String>,
}

pub(super) fn load_themes(store: &Store) -> (ThemeCatalog, Vec<String>) {
    let mut catalog = ThemeCatalog::default();
    let mut notes = Vec::new();
    for (scope, root) in store.scopes() {
        let (themes, mut trouble) = crate::store::themes::load(root);
        notes.append(&mut trouble);
        for theme in themes {
            catalog.insert(CustomTheme {
                id: theme.id,
                name: theme.name,
                scheme: Scheme::from_colors(&theme.colors),
                scope,
                file: Some(theme.hash),
            });
        }
    }
    (catalog, notes)
}

/// The manifest hash of the themes folder of each scope.
pub(super) fn theme_manifests(store: &Store) -> Vec<(Scope, Option<u64>)> {
    store
        .scopes()
        .into_iter()
        .map(|(scope, root)| (scope, crate::store::themes::manifest(root)))
        .collect()
}

impl Persist {
    /// Reads the configuration for the start. A good configuration sets the preferences
    /// in the options. It returns the saved connections to add.
    pub(super) fn start(options: &mut Options) -> Option<(Self, Vec<Stored>)> {
        let store = options.store.take()?;
        let Loaded { hashes, config } = config::load(&store);
        let mut error = None;
        let mut stored = Vec::new();
        let mut reopen_tabs = false;
        let mut query_history = false;
        let mut audit_production = false;
        let mut format_json = config::DEFAULT_FORMAT_JSON;
        let mut chart_auto_open = config::DEFAULT_CHART_AUTO_OPEN;
        let mut bell_after_seconds = config::DEFAULT_BELL_AFTER_SECONDS;
        let mut production_row_limit = config::DEFAULT_PRODUCTION_ROW_LIMIT;
        match config {
            Ok(config) => {
                reopen_tabs = config.reopen_tabs;
                query_history = config.query_history;
                audit_production = config.audit_production;
                format_json = config.format_json;
                chart_auto_open = config.chart_auto_open;
                bell_after_seconds = config.bell_after_seconds;
                production_row_limit = config.production_row_limit;
                stored = Self::apply_preferences(options, config);
            }
            Err(failure) => error = Some(failure),
        }
        let session_target = options.session_target;
        let (custom_themes, theme_notes) = load_themes(&store);
        let theme_hashes = theme_manifests(&store);
        options.custom_themes = custom_themes;
        options.theme_notes = theme_notes;
        let mut persist = Self {
            worker: SaveWorker::new(),
            saves: HashMap::new(),
            store,
            hashes,
            theme_hashes,
            config_stamps: Vec::new(),
            theme_stamps: Vec::new(),
            scripts: scripts::ListCache::default(),
            error,
            presented: HashSet::new(),
            next_poll: Instant::now() + POLL_EVERY,
            config_prompt: false,
            project_offer: options.offer_project.take().filter(|_| !session_target),
            reopen_tabs: reopen_tabs && !session_target,
            tabs_known: !session_target,
            query_history,
            format_json,
            chart_auto_open,
            bell_after_seconds,
            production_row_limit,
            history: HistoryLog::default(),
            profile: ProfileLog::default(),
            audit_production,
            audit: None,
            audit_warned: false,
        };
        persist.set_audit(audit_production, &mut options.settings);
        Some((persist, stored))
    }

    /// Starts or stops the audit log, and gives its sink to the settings of the
    /// connections.
    pub(super) fn set_audit(&mut self, on: bool, settings: &mut Settings) {
        self.audit_production = on;
        if on {
            let writer = self
                .audit
                .get_or_insert_with(|| AuditWriter::start(&self.store.global));
            settings.audit = Some(writer.sink());
        } else {
            settings.audit = None;
            // The drop of the writer waits for the queue.
            self.audit = None;
        }
    }

    /// Returns the warning of the first failed write of the audit log.
    pub(super) fn audit_warning(&mut self) -> Option<String> {
        let message = self.audit.as_ref()?.take_error()?;
        (!std::mem::replace(&mut self.audit_warned, true)).then(|| text::audit_failed(&message))
    }

    fn apply_preferences(options: &mut Options, config: Config) -> Vec<Stored> {
        let settings = &mut options.settings;
        settings.page_size = config.page_size.unwrap_or(settings.page_size);
        settings.row_cap = config.row_cap.unwrap_or(settings.row_cap);
        settings.max_scan = config.max_scan.unwrap_or(DEFAULT_SCAN);
        settings.cap_in_sql = config.cap_in_sql;
        settings.budget_bytes = config.budget_bytes.unwrap_or(settings.budget_bytes);
        options.keyboard = config.keyboard;
        options.undo_limit = config.undo_limit_bytes;
        options.keymap = Some(config.keymap);
        options.appearance = (config.theme, config.icons);
        options.suggestion_keys = config.suggestion_keys;
        options.explorer_side = config.explorer_side;
        options.show_system_commands = config.show_system_commands;
        options.pin_sessions = config.pin_sessions;
        options.header_sort = config.header_sort;
        options.chart_numbers = config.chart_numbers;
        options.agent = config.agent;
        options.ai_completion = config.ai_completion;
        options.export_choices = config.export;
        options.import_choices = config.import;
        config.connections
    }
}

fn editor_state(editor: &SqlEditor) -> EditorState {
    let cursor = editor.cursor();
    let (column, row) = editor.scroll();
    EditorState {
        cursor: Position {
            row: cursor.row,
            col: cursor.col,
        },
        scroll: Position { row, col: column },
    }
}

impl App {
    pub(super) fn persist_root(&self, scope: Scope) -> Option<Root> {
        self.config.persist.as_ref()?.store.root(scope).cloned()
    }

    /// Returns true when a project is open, so a connection can have its scope.
    pub(super) fn has_project(&self) -> bool {
        self.config
            .persist
            .as_ref()
            .is_some_and(|persist| persist.store.project.is_some())
    }

    /// Returns true, with a message, while an invalid configuration blocks the databases.
    pub(super) fn config_blocked(&mut self) -> bool {
        let blocked = self
            .config
            .persist
            .as_ref()
            .is_some_and(|persist| persist.error.is_some());
        if blocked {
            self.status = Some(text::CONFIG_BLOCKED.to_owned());
        }
        blocked
    }

    /// The last steps of the start: old temporary files, the layout, and the questions.
    pub(super) fn finish_start(&mut self) {
        let Some(persist) = &mut self.config.persist else {
            return;
        };
        for (_, root) in persist.store.scopes() {
            file::remove_old_temporary_files(&root.dir);
            file::remove_old_temporary_files(&root.consoles_dir());
        }
        let offer = persist.project_offer.clone();
        let error = persist.error.clone();
        // The trim only protects the disk, so a failure stays out of the way of the start.
        let _ = history::trim(&persist.store.global);
        let _ = crate::store::profile::trim(&persist.store.global);
        crate::store::catalog::trim(&persist.store.global);
        self.restore_layout();
        self.reopen_tabs();
        if let Some(folder) = offer {
            self.show_dialog(
                text::TITLE_CREATE_PROJECT,
                text::create_project(&folder.display().to_string()),
                vec![
                    (text::OPTION_GLOBAL_ONLY, DialogAction::Dismiss),
                    (text::OPTION_CREATE_PROJECT, DialogAction::CreateProject),
                ],
            );
        }
        if let Some(error) = error {
            self.show_config_error(&error);
        }
    }

    fn show_config_error(&mut self, error: &ConfigError) {
        self.show_dialog(
            text::TITLE_CONFIG_ERROR,
            text::config_error(&error.message, &error.file.display().to_string()),
            vec![
                (text::OPTION_CLOSE, DialogAction::Dismiss),
                (text::OPTION_RELOAD, DialogAction::ReloadConfig),
            ],
        );
    }

    /// Creates the project that the start offered.
    pub(super) fn create_project(&mut self) {
        let Some(persist) = &mut self.config.persist else {
            return;
        };
        let Some(folder) = persist.project_offer.take() else {
            return;
        };
        match store::create_project(&folder) {
            Ok(root) => {
                persist.store.project = Some(root);
                persist.hashes.push((Scope::Project, None));
                self.status = Some(text::PROJECT_CREATED.to_owned());
            }
            Err(error) => self.status = Some(text::project_failed(&error.to_string())),
        }
    }
}

/// Copies the permission to create the database file from the form to a definition that
/// the file gave. The file does not keep it. Another file keeps no permission.
fn keep_allow_create(merged: &mut Definition, form: &Definition) {
    use crate::connection::Source;
    match (&mut merged.source, &form.source) {
        (Source::Sqlite(new), Source::Sqlite(old)) if new.source == old.source => {
            new.allow_create = old.allow_create;
        }
        (Source::Duckdb(new), Source::Duckdb(old)) if new.source == old.source => {
            new.allow_create = old.allow_create;
        }
        _ => {}
    }
}
