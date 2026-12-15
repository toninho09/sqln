//! First-use authorization. No pending operation reaches a connector before this gate.

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};

use crossterm::event::{KeyEvent, MouseButton, MouseEvent, MouseEventKind};

use super::export::ExportRead;
use super::import::ImportStep;
use super::{App, DialogAction};
use crate::catalog::RelationRef;
use crate::connection::{ConnectionKey, Definition};
use crate::connector::ConnectError;
use crate::connector::target::Secret;
use crate::console::Phase;
use crate::creds::{Credentials, Identity, Lookup, PlainFile, SystemVault, Vault, VaultError};
use crate::editor::RunPlan;
use crate::exec::{ConnectionId, ConsoleId, RunOptions};
use crate::grid::printable;
use crate::plan::Explain;
use crate::prompt::{PasswordAction, PasswordPrompt};
use crate::store::config::CredentialName;
use crate::store::{Scope, Store};
use crate::table::{PageKind, PageRequest};
use crate::trust::{Required, Trust, TrustError};
use crate::ui::text;

mod dispatch;
mod password;
mod queue;
mod trust;
mod vault;

pub(super) enum Use {
    AiSchema(ConnectionId, u64),
    Agent {
        console: ConsoleId,
        job: String,
    },
    /// The connection and the number of the read.
    Catalog(ConnectionId, u64),
    Columns(ConnectionId, RelationRef),
    Run {
        console: ConsoleId,
        connection: ConnectionId,
        plan: RunPlan,
        options: RunOptions,
        revision: u64,
        /// The plan to show, in place of the run of the statements.
        explain: Option<Explain>,
    },
    Page {
        console: ConsoleId,
        connection: ConnectionId,
        request: PageRequest,
    },
    /// The catalog queries of a diagram tab.
    Diagram {
        console: ConsoleId,
        connection: ConnectionId,
        statements: Vec<String>,
    },
    /// A read of one side of a compare tab. A read of rows has no time limit.
    Compare {
        console: ConsoleId,
        connection: ConnectionId,
        statements: Vec<String>,
        schema: String,
        untimed: bool,
    },
    /// The read of the DDL of an object, in a temporary task.
    Definition {
        console: ConsoleId,
        connection: ConnectionId,
        statements: Vec<String>,
        schema: String,
    },
    /// The run of the statement of a result on another connection.
    RemoteRun {
        console: ConsoleId,
        connection: ConnectionId,
        statements: Vec<String>,
        schema: Option<String>,
        parameters: Vec<crate::sql::parameters::Parameter>,
    },
    /// The run of a transfer script, in one transaction of the target connection.
    TransferRun {
        console: ConsoleId,
        connection: ConnectionId,
        statements: Vec<String>,
        schema: String,
    },
    Export {
        console: ConsoleId,
        read: ExportRead,
    },
    Import {
        console: ConsoleId,
        step: ImportStep,
    },
    Edit {
        console: ConsoleId,
        job: crate::data_edit::Job,
    },
    /// A test of the form. With `names`, it also reads the names of the schemas.
    Test {
        test: u64,
        names: bool,
    },
    Save,
    /// Asks for a new password after a refusal. It runs nothing.
    NewPassword,
    /// Opens a session that reads the dialect of the server, then continues the run that
    /// waits for it.
    Dialect {
        connection: ConnectionId,
        wait: Option<super::run_sql::DialectWait>,
    },
}

impl Use {
    /// Returns true for a read that SQLN starts without an action of the user. After a
    /// refused password, such a read stops and asks for no password: the catalog at a
    /// key, the columns of a completion, and the schema of AI completion. Each new kind
    /// of background read belongs here. The read of the dialect for an agent is not one:
    /// the agent asks again, and the dialog explains the refusal.
    fn background(&self) -> bool {
        match self {
            Self::AiSchema(..) | Self::Catalog(..) | Self::Columns(..) => true,
            Self::Agent { .. }
            | Self::Run { .. }
            | Self::Page { .. }
            | Self::Diagram { .. }
            | Self::Compare { .. }
            | Self::Definition { .. }
            | Self::RemoteRun { .. }
            | Self::TransferRun { .. }
            | Self::Export { .. }
            | Self::Import { .. }
            | Self::Edit { .. }
            | Self::Test { .. }
            | Self::Save
            | Self::NewPassword
            | Self::Dialect { .. } => false,
        }
    }

    fn console(&self) -> Option<ConsoleId> {
        match self {
            Self::Agent { console, .. }
            | Self::Run { console, .. }
            | Self::Page { console, .. }
            | Self::Diagram { console, .. }
            | Self::Compare { console, .. }
            | Self::Definition { console, .. }
            | Self::RemoteRun { console, .. }
            | Self::TransferRun { console, .. }
            | Self::Export { console, .. }
            | Self::Edit { console, .. }
            | Self::Import { console, .. } => Some(*console),
            Self::Dialect {
                wait: Some(wait), ..
            } => Some(wait.console),
            _ => None,
        }
    }
}

#[derive(Clone)]
struct Target {
    connection: Option<ConnectionId>,
    generation: u64,
    key: ConnectionKey,
    definition: Definition,
    credential: CredentialName,
    store: Option<Store>,
    project: Option<PathBuf>,
    local: bool,
    new_identity: bool,
    form_snapshot: Option<Definition>,
    /// The database refused the password. A new one needs a check before any other use.
    refused: bool,
}

impl Target {
    #[expect(
        clippy::expect_used,
        reason = "only network definitions enter authorization"
    )]
    fn identity(&self) -> Identity {
        Identity::of(&self.key, &self.definition)
            .expect("Only network definitions enter authorization.")
    }

    fn password(&self) -> Option<Secret> {
        self.definition.password()
    }

    fn set_password(&mut self, password: Option<Secret>) {
        self.definition.set_password(password);
    }
}

#[derive(Clone, Copy)]
enum Step {
    Trust,
    Confirm,
    Read,
    Write,
    WritePlain,
    Session,
    Reference,
    Verify,
    Migrate,
    RemovePlain,
}

struct Attempt {
    token: u64,
    target: Target,
    action: Use,
    step: Step,
    save_reference: bool,
    /// This computer has no vault, so a save goes to the plain text file.
    no_vault: bool,
    /// The identity of the connection test that checks a new password.
    verify: Option<u64>,
}

enum Reply {
    Trust(Result<Required, TrustError>),
    Lookup(Result<Lookup, VaultError>),
    Password(Result<Option<Secret>, VaultError>),
    Saved(Result<(), VaultError>),
    Migrated(Result<(), VaultError>),
    PlainRemoved(Result<bool, VaultError>),
    /// A separate deletion. It has no attempt, so its token is `DELETION`.
    Deleted(Result<bool, VaultError>),
}

const DELETION: u64 = 0;

/// The refusals of one definition. A changed definition ends them.
#[derive(Clone, Copy)]
struct Refusal {
    generation: u64,
    count: u32,
}

pub(super) struct Auth {
    credentials: Arc<Mutex<Credentials<Arc<dyn Vault>>>>,
    job: Arc<AtomicU64>,
    sender: mpsc::Sender<(u64, Reply)>,
    receiver: mpsc::Receiver<(u64, Reply)>,
    queue: VecDeque<Attempt>,
    active: Option<Attempt>,
    pub prompt: Option<PasswordPrompt>,
    ready: HashMap<ConnectionId, u64>,
    pub local: HashMap<ConnectionId, (u64, bool)>,
    refused: HashMap<ConnectionId, Refusal>,
    next: u64,
}

impl Auth {
    pub fn new(vault: Option<Arc<dyn Vault>>, plain: Option<PlainFile>) -> Self {
        let (sender, receiver) = mpsc::channel();
        Self {
            credentials: Arc::new(Mutex::new(
                Credentials::new(vault.unwrap_or_else(|| Arc::new(SystemVault::new())))
                    .with_plain(plain),
            )),
            job: Arc::new(AtomicU64::new(0)),
            sender,
            receiver,
            queue: VecDeque::new(),
            active: None,
            prompt: None,
            ready: HashMap::new(),
            local: HashMap::new(),
            refused: HashMap::new(),
            next: 1,
        }
    }

    pub fn shutdown(&mut self) {
        self.job.store(0, Ordering::Release);
        self.active = None;
        self.prompt = None;
        self.queue.clear();
    }
}

impl App {
    /// Returns true when an action on the connection needs no sign-in step, so it cannot
    /// open a question.
    pub(super) fn signed_in(&self, id: ConnectionId) -> bool {
        self.connection(id).is_some_and(|connection| {
            let credentials = connection
                .definition()
                .is_some_and(|definition| definition.has_credentials());
            !credentials
                || connection.key().is_none()
                || (self.auth.ready.get(&id) == Some(&connection.generation())
                    && !self.is_refused(id))
        })
    }

    /// Ready connectors and explicit, unsaved definitions are local inputs, not imported configuration.
    pub(super) fn authorize(&mut self, id: ConnectionId, action: Use) {
        if self.config_blocked() {
            return;
        }
        if action
            .console()
            .is_some_and(|id| self.association_pending(id))
        {
            self.status = Some(text::CONNECTION_CHANGE_PENDING.to_owned());
            return;
        }
        let Some(connection) = self.connection(id) else {
            return;
        };
        let Some(definition) = connection
            .definition()
            .filter(|definition| definition.has_credentials())
            .cloned()
        else {
            self.dispatch_authorized(action, None);
            return;
        };
        let Some(key) = connection.key().cloned() else {
            self.dispatch_authorized(action, Some(definition));
            return;
        };
        let refused = self.is_refused(id) && !matches!(action, Use::Save);
        // Only an action of the user can reach the database after a refusal.
        if refused && action.background() {
            self.cancel_auth_use(&action);
            return;
        }
        if !matches!(action, Use::Save)
            && self.auth.ready.get(&id) == Some(&connection.generation())
        {
            self.dispatch_authorized(action, Some(definition));
            return;
        }
        let scope = key.scope;
        let target =
            Target {
                connection: Some(id),
                generation: connection.generation(),
                key,
                definition,
                credential: connection.credential(),
                store: self
                    .config
                    .persist
                    .as_ref()
                    .map(|persist| persist.store.clone()),
                project: self
                    .persist_root(scope)
                    .filter(|_| scope == Scope::Project)
                    .map(|root| root.base),
                local: self
                    .auth
                    .local
                    .get(&id)
                    .is_some_and(|(generation, _)| *generation == connection.generation()),
                new_identity: self.auth.local.get(&id).is_some_and(|(generation, new)| {
                    *generation == connection.generation() && *new
                }),
                form_snapshot: None,
                refused,
            };
        self.enqueue_auth(target, action);
    }

    /// Tests the definition of the form. With `names`, the test also reads the names of
    /// the schemas.
    pub(super) fn authorize_test(&mut self, mut definition: Definition, test: u64, names: bool) {
        let Some(form) = &self.modals.form else {
            return;
        };
        if self.config.persist.is_none() || !definition.has_credentials() {
            self.dispatch_authorized(Use::Test { test, names }, Some(definition));
            return;
        }
        let snapshot = definition.clone();
        let scope = self.form_scope().unwrap_or(Scope::Global);
        let root = self.persist_root(scope);
        definition.base = root.as_ref().map(|root| root.base.clone());
        let target = Target {
            connection: None,
            generation: 0,
            key: ConnectionKey {
                scope,
                id: form.connection_id.clone(),
            },
            definition,
            credential: form.credential,
            store: self
                .config
                .persist
                .as_ref()
                .map(|persist| persist.store.clone()),
            project: root
                .filter(|_| scope == Scope::Project)
                .map(|root| root.base),
            local: form.editing.is_none(),
            new_identity: form.editing.is_none(),
            form_snapshot: Some(snapshot),
            refused: false,
        };
        self.enqueue_auth(target, Use::Test { test, names });
    }

    fn finish_auth(&mut self, password: Option<Secret>) {
        if self
            .auth
            .active
            .as_ref()
            .is_none_or(|attempt| !self.auth_current(attempt))
        {
            self.cancel_active_auth();
            return;
        }
        let Some(mut attempt) = self.auth.active.take() else {
            return;
        };
        self.auth.job.store(0, Ordering::Release);
        self.auth.prompt = None;
        attempt.target.set_password(password);
        if let Some(id) = attempt.target.connection {
            let definition = attempt.target.definition.clone();
            let changed = self
                .connection(id)
                .and_then(|connection| connection.definition())
                != Some(&definition);
            if changed {
                if self
                    .runtime
                    .manager
                    .as_ref()
                    .is_some_and(|manager| manager.is_connected(id))
                {
                    self.cancel_auth_use(&attempt.action);
                    self.status = Some(text::SESSION_IN_USE.to_owned());
                    self.next_auth();
                    return;
                }
                let settings = self.connection_settings(Some(id), Some(&definition));
                self.discard_url_file(id);
                if let Some(manager) = &mut self.runtime.manager {
                    manager.replace_connection(id, crate::connector::open(&definition), settings);
                }
                if let Some(connection) = self.connection_mut(id) {
                    connection.set_definition(Some(definition));
                }
            }
            if !matches!(attempt.action, Use::Save) {
                self.auth.ready.insert(id, attempt.target.generation);
            }
        }
        self.dispatch_authorized(attempt.action, Some(attempt.target.definition));
        self.next_auth();
    }
}

impl DialogAction {
    fn auth_token(&self) -> Option<u64> {
        match self {
            Self::AuthCancel(token)
            | Self::AuthConfirm(token)
            | Self::AuthRetry(token)
            | Self::AuthSession(token)
            | Self::AuthPlain(token)
            | Self::AuthMigrate(token)
            | Self::AuthRemovePlain(token) => Some(*token),
            _ => None,
        }
    }
}
