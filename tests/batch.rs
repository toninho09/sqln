//! The real batch command with closed stdin and no controlling terminal.
#![cfg(unix)]

mod output;
mod saved;
mod script;
mod sources;
mod timeout;
mod watch;

use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

use rustix::pty::{OpenptFlags, grantpt, openpt, ptsname, unlockpt};

use serde_json::{Value, json};
use sqln::connection::ConnectionKey;
use sqln::connector::target::parse_uri;
use sqln::creds::Identity;
use sqln::store::{Root, Scope, Store, config};
use sqln::trust::Trust;

pub(crate) struct Home(pub(crate) PathBuf);

impl Home {
    pub(crate) fn new() -> Self {
        let path = std::env::temp_dir().join(format!("sqln-batch-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn command(&self, arguments: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_sqln"));
        command
            .current_dir(&self.0)
            .env("HOME", &self.0)
            .env("XDG_CONFIG_HOME", &self.0)
            .env_remove("SQLN_PASSWORD")
            .args(arguments)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        // SAFETY: setsid is the only operation after fork.
        #[allow(unsafe_code)]
        unsafe {
            command.pre_exec(|| {
                rustix::process::setsid()?;
                Ok(())
            });
        }
        command
    }

    pub(crate) fn run(&self, arguments: &[&str]) -> Output {
        self.command(arguments).output().unwrap()
    }

    fn query(&self, sql: &str, format: &str) -> Output {
        self.run(&[":memory:", "--execute", sql, "--output", format])
    }

    pub(crate) fn config(&self, project: bool, connections: Value) {
        self.config_with(project, json!({}), connections);
    }

    pub(crate) fn config_with(&self, project: bool, preferences: Value, connections: Value) {
        let folder = self.0.join(if project { ".sqln" } else { "sqln" });
        fs::create_dir_all(&folder).unwrap();
        fs::write(
            folder.join("config.json"),
            json!({"version":1,"preferences":preferences,"connections":connections}).to_string(),
        )
        .unwrap();
    }

    pub(crate) fn database(&self) -> PathBuf {
        let path = self.0.join("one.db");
        let connection = rusqlite::Connection::open(&path).unwrap();
        connection
            .execute_batch("CREATE TABLE items(id INTEGER); INSERT INTO items VALUES (1), (2);")
            .unwrap();
        path
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn wait(child: &mut Child) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while child.try_wait().unwrap().is_none() {
        if Instant::now() >= deadline {
            let _ = child.kill();
            panic!("The batch process does not stop.");
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn success(output: &Output) -> String {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout.clone()).unwrap()
}

fn network_credentials(variable: &str) {
    let Some(uri) = server(variable) else { return };
    let home = Home::new();
    let target = parse_uri(&uri).unwrap();
    let password = target
        .password
        .clone()
        .expect("The integration server has a password.");
    let definition =
        sqln::connection::Definition::new("network", sqln::connection::Source::Network(target));
    let mut entry = config::to_entry("g1", &definition);
    entry.credential = config::CredentialName::None;
    home.config(false, serde_json::to_value(vec![entry]).unwrap());
    let identity = Identity::of(
        &ConnectionKey {
            scope: Scope::Global,
            id: "g1".into(),
        },
        &definition,
    )
    .unwrap();
    let args = [
        "--connection",
        "network",
        "--execute",
        "SELECT 1 AS n",
        "--output",
        "csv",
        "--yes",
    ];
    let refused = home.run(&args);
    assert_eq!(refused.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&refused.stderr).contains("trust"));
    assert!(!home.0.join("sqln/trust.json").exists());
    Trust::new(&Store {
        global: Root::global(home.0.join("sqln")),
        project: None,
    })
    .confirm(&identity, None, None)
    .unwrap();
    let password_file = home.0.join("password");
    fs::write(&password_file, format!("{}\r\n", password.expose())).unwrap();
    let mut environment = home.command(&args);
    environment.env("SQLN_PASSWORD", password.expose());
    assert_eq!(success(&environment.output().unwrap()), "n\n1\n");
    let mut file = home.command(&args);
    file.env("SQLN_PASSWORD", "wrong-password")
        .args(["--password-file", password_file.to_str().unwrap()]);
    assert_eq!(success(&file.output().unwrap()), "n\n1\n");
    let mut invalid = home.command(&args);
    invalid
        .env("SQLN_PASSWORD", password.expose())
        .args(["--password-file", "absent-secret"]);
    let output = invalid.output().unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(!String::from_utf8_lossy(&output.stderr).contains(password.expose()));
    assert!(!home.0.join("sqln/credentials.json").exists());
}

fn server(name: &str) -> Option<String> {
    match std::env::var(name) {
        Ok(uri) => Some(uri),
        Err(_) => {
            println!("skipped: {name} is not set");
            None
        }
    }
}

/// Fills a separate output stream before the batch process starts.
fn full_output() -> (std::os::unix::net::UnixStream, Stdio) {
    let (reader, mut writer) = std::os::unix::net::UnixStream::pair().unwrap();
    writer.set_nonblocking(true).unwrap();
    for bytes in [&[b'x'; 4096][..], &b"x"[..]] {
        loop {
            match writer.write(bytes) {
                Ok(_) => {}
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => break,
                Err(error) => panic!("Cannot fill the output stream: {error}"),
            }
        }
    }
    writer.set_nonblocking(false).unwrap();
    (reader, Stdio::from(std::os::fd::OwnedFd::from(writer)))
}

fn wait_for_batch(log: &std::path::Path) {
    let ready = Instant::now() + Duration::from_secs(20);
    while !fs::read_to_string(log)
        .unwrap_or_default()
        .contains("batch started")
    {
        assert!(Instant::now() < ready, "The batch executor does not start.");
        std::thread::sleep(Duration::from_millis(5));
    }
}
