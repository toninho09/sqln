mod form;
mod plaintext;
mod trust;
mod vault;
mod wait;

use std::cell::RefCell;
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use crate::common::Drive as _;
use crate::common::{ctrl, temp_dir};
use crossterm::event::{Event, KeyCode};
use sqln::app::{App, Options};
use sqln::clipboard::MemoryClipboard;
use sqln::connection::{ConnectionKey, Definition, Source};
use sqln::connector::target::{Address, Engine, NetworkTarget, Secret, Tls, parse_uri};
use sqln::console::Phase;
use sqln::creds::{Identity, PlainFile, Vault, VaultError};
use sqln::form::Field;
use sqln::store::config::{self, CredentialName};
use sqln::store::workspace::{self, OpenTab, OpenTabs};
use sqln::store::{Root, Scope, Store};
use sqln::trust::Trust;
use sqln::ui::theme::Theme;

const ID: &str = "0f3726f5-16d2-46af-82f9-54736aaa81f8";
const PASSWORD: &str = "private-password-α";

#[derive(Default)]
struct State {
    values: HashMap<Identity, Secret>,
    reads: usize,
    writes: usize,
    read_error: Option<VaultError>,
    write_error: Option<VaultError>,
}

#[derive(Default)]
struct FakeVault {
    state: Mutex<State>,
    blocked: Mutex<bool>,
    wake: Condvar,
}

impl FakeVault {
    fn release(&self) {
        *self.blocked.lock().unwrap() = false;
        self.wake.notify_all();
    }
}

impl Vault for FakeVault {
    fn read(&self, identity: &Identity) -> Result<Option<Secret>, VaultError> {
        self.state.lock().unwrap().reads += 1;
        let blocked = self.blocked.lock().unwrap();
        let (blocked, _) = self
            .wake
            .wait_timeout_while(blocked, Duration::from_secs(2), |blocked| *blocked)
            .unwrap();
        if *blocked {
            return Err(VaultError::Failed);
        }
        let state = self.state.lock().unwrap();
        if let Some(error) = state.read_error {
            return Err(error);
        }
        Ok(state.values.get(identity).cloned())
    }

    fn write(&self, identity: &Identity, password: &Secret) -> Result<(), VaultError> {
        let mut state = self.state.lock().unwrap();
        state.writes += 1;
        if let Some(error) = state.write_error {
            return Err(error);
        }
        state.values.insert(identity.clone(), password.clone());
        Ok(())
    }

    fn delete(&self, identity: &Identity) -> Result<bool, VaultError> {
        Ok(self.state.lock().unwrap().values.remove(identity).is_some())
    }
}

fn definition() -> Definition {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    Definition::new(
        "test-db",
        Source::Network(NetworkTarget {
            engine: Engine::Postgres,
            address: Address::Tcp {
                host: "127.0.0.1".into(),
                port,
            },
            user: "test_user".into(),
            password: None,
            database: None,
            tls: Tls::Disabled,
            kafka: Default::default(),
            databricks: Default::default(),
            mongodb: Default::default(),
            elastic: Default::default(),
            http: Default::default(),
            local_port: None,
        }),
    )
}

struct Fixture {
    app: App,
    store: Store,
    base: PathBuf,
    vault: Arc<FakeVault>,
    definition: Definition,
}

impl Fixture {
    fn new(credential: CredentialName, trusted: bool) -> Self {
        Self::with_definition(definition(), credential, trusted)
    }

    fn with_definition(definition: Definition, credential: CredentialName, trusted: bool) -> Self {
        let base = temp_dir!(&format!("auth-{}", uuid::Uuid::new_v4()));
        let store = Store {
            global: Root::global(base.join("global")),
            project: None,
        };
        let vault = Arc::new(FakeVault::default());
        fs::create_dir_all(&store.global.dir).unwrap();
        let mut entry = config::to_entry(ID, &definition);
        entry.credential = credential;
        fs::write(
            store.global.config_file(),
            serde_json::to_vec(&serde_json::json!({"version":1,"connections":[entry]})).unwrap(),
        )
        .unwrap();
        let identity = Identity::of(
            &ConnectionKey {
                scope: Scope::Global,
                id: ID.into(),
            },
            &definition,
        )
        .unwrap();
        if trusted {
            Trust::new(&store).confirm(&identity, None, None).unwrap();
        }
        let app = App::new(
            Options {
                store: Some(store.clone()),
                vault: Some(vault.clone()),
                ..Options::default()
            },
            Rc::new(RefCell::new(MemoryClipboard::default())),
            Theme::plain(),
        );
        Self {
            app,
            store,
            base,
            vault,
            definition,
        }
    }

    fn copied_project(&mut self) {
        let old = self.base.join("original-project");
        let copied = Root::project(&self.base.join("copied-project"));
        fs::create_dir_all(&old).unwrap();
        fs::create_dir_all(&copied.dir).unwrap();
        let key = ConnectionKey {
            scope: Scope::Project,
            id: ID.into(),
        };
        let identity = Identity::of(&key, &self.definition).unwrap();
        Trust::new(&self.store)
            .confirm(&identity, Some(&old), None)
            .unwrap();
        fs::rename(self.store.global.config_file(), copied.config_file()).unwrap();
        self.store.project = Some(copied);
        self.app.shutdown();
        self.app = App::new(
            Options {
                store: Some(self.store.clone()),
                vault: Some(self.vault.clone()),
                ..Options::default()
            },
            Rc::new(RefCell::new(MemoryClipboard::default())),
            Theme::plain(),
        );
    }

    fn identity(&self) -> Identity {
        Identity::of(
            &ConnectionKey {
                scope: Scope::Global,
                id: ID.into(),
            },
            &self.definition,
        )
        .unwrap()
    }

    fn prefix(&mut self, c: char) {
        self.app.on_event(Event::Key(ctrl('w')));
        self.code(KeyCode::Char(c));
    }
    fn run(&mut self) {
        self.paste("SELECT 1;");
        self.code(KeyCode::F(5));
    }
    fn step(&mut self) {
        self.app.drain_events();
    }

    fn wait(&mut self, mut predicate: impl FnMut(&mut Self) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(4);
        loop {
            self.step();
            if predicate(self) {
                break;
            }
            assert!(Instant::now() < deadline, "{}", self.screen());
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    fn sees(&mut self, text: &str) {
        self.wait(|fixture| fixture.screen().contains(text));
    }
    fn confirm(&mut self) {
        self.code(KeyCode::Tab);
        self.code(KeyCode::Enter);
    }
    fn enter_password(&mut self, save: bool) {
        self.paste(PASSWORD);
        assert!(!self.screen().contains(PASSWORD));
        if save {
            self.code(KeyCode::Tab);
            self.code(KeyCode::Char(' '));
            self.code(KeyCode::Tab);
        }
        self.code(KeyCode::Enter);
    }
    fn idle(&mut self) {
        self.wait(|fixture| fixture.app.console().phase == Phase::Idle);
    }
    fn password(&self) -> Option<&str> {
        let Source::Network(target) = &self.app.connections()[0]
            .definition
            .as_ref()
            .unwrap()
            .source
        else {
            panic!("Network definition expected")
        };
        target.password.as_ref().map(Secret::expose)
    }
    fn focus(&mut self, field: Field) {
        crate::common::focus_form_field(&mut self.app, field);
    }
    fn edit(&mut self) {
        self.prefix('h');
        self.code(KeyCode::Char('e'));
        assert!(self.app.form().is_some());
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        self.vault.release();
        self.app.shutdown();
        let _ = fs::remove_dir_all(&self.base);
    }
}

impl crate::common::Drive for Fixture {
    fn app_mut(&mut self) -> &mut App {
        &mut self.app
    }
}

const WAIT_MESSAGE: &str = "Preparing credentials";

/// Moves the focus of an open dialog to one option, and presses it.
fn choose(f: &mut Fixture, option: usize) {
    for _ in 0..option {
        f.code(KeyCode::Tab);
    }
    f.code(KeyCode::Enter);
}

fn plain_file(f: &Fixture) -> PlainFile {
    PlainFile::new(&f.store.global)
}

/// Asks the open palette for the technical name of the action.
fn paste_palette(f: &mut Fixture, query: &str) {
    f.app.on_event(Event::Key(ctrl('p')));
    f.paste(query);
    assert!(
        crate::common::palette_offers_command(&f.screen()),
        "{query}: {}",
        f.screen()
    );
    f.code(KeyCode::Esc);
}
