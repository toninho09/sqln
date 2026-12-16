// Tests of the password command. The driver records the password that it gets, so a
// test sees the token that each session used.

use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use futures_util::FutureExt;
use sqln_session::connector::target::{Engine, NetworkTarget, Tls, parse_uri};
use sqln_session::connector::token::{TOKEN_BYTES, TokenConnector, check};
use sqln_session::connector::{ConnectError, Connector, ErrorKind, Fix, Session, StatementEnd};
use sqln_sql::sql::Dialect;
use sqln_testkit::mock::MockConnector;

/// The passwords that the drivers received. A test looks for its own token.
static SEEN: Mutex<Vec<String>> = Mutex::new(Vec::new());

struct Driver(NetworkTarget);

#[async_trait]
impl Connector for Driver {
    fn dialect(&self) -> Dialect {
        Dialect::Postgres
    }

    async fn connect(&self) -> Result<Box<dyn Session>, ConnectError> {
        let password = self
            .0
            .password
            .as_ref()
            .map(|password| password.expose().to_owned())
            .unwrap_or_default();
        SEEN.lock().unwrap().push(password.clone());
        if password.starts_with("wrong") {
            return Err(ConnectError::refused_password(
                "password authentication failed",
            ));
        }
        MockConnector::new(
            Dialect::Postgres,
            Arc::new(|_, _| async { Ok(StatementEnd::default()) }.boxed()),
        )
        .connect()
        .await
    }
}

fn open(target: NetworkTarget) -> Arc<dyn Connector> {
    Arc::new(Driver(target))
}

fn connector(command: &str) -> TokenConnector {
    let mut target = parse_uri("postgres://u@db.internal").unwrap();
    target.tls = Tls::Disabled;
    TokenConnector::new(target, command.to_owned(), open)
}

fn seen(token: &str) -> usize {
    SEEN.lock()
        .unwrap()
        .iter()
        .filter(|seen| *seen == token)
        .count()
}

#[tokio::test]
async fn each_session_runs_the_command_and_uses_its_output_as_the_password() {
    let connector = connector("echo token-each");
    connector.connect().await.unwrap();
    connector.connect().await.unwrap();
    assert_eq!(seen("token-each"), 2);
}

#[tokio::test]
async fn the_command_reads_the_target_from_its_environment() {
    let connector = connector("echo \"$SQLN_USER@$SQLN_HOST:$SQLN_PORT\"");
    connector.connect().await.unwrap();
    assert_eq!(seen("u@db.internal:5432"), 1);
}

#[tokio::test]
async fn a_failed_command_names_its_status_and_first_message() {
    let connector = connector("echo 'no credentials\nsecond line' >&2; exit 3");
    let Err(error) = connector.connect().await else {
        panic!("the command failed");
    };
    assert!(
        error.message.contains("exit status: 3"),
        "{}",
        error.message
    );
    assert!(
        error.message.contains("no credentials"),
        "{}",
        error.message
    );
    assert!(!error.message.contains("second line"), "{}", error.message);
    assert_eq!(error.fix, Some(Fix::PasswordCommand));
    assert!(!error.password_refused);
}

#[tokio::test]
async fn an_empty_output_is_an_error_and_no_session_opens() {
    let connector = connector("true");
    let Err(error) = connector.connect().await else {
        panic!("the output was empty");
    };
    assert_eq!(error.message, sqln_core::text::PASSWORD_COMMAND_EMPTY);
}

#[tokio::test]
async fn an_output_of_two_lines_is_an_error() {
    let connector = connector("printf 'one\\ntwo\\n'");
    assert!(connector.connect().await.is_err());
}

#[tokio::test]
async fn an_output_over_the_limit_is_an_error() {
    let connector = connector(&format!(
        "head -c {} /dev/zero | tr '\\0' a",
        TOKEN_BYTES + 100
    ));
    let Err(error) = connector.connect().await else {
        panic!("the output was too long");
    };
    assert_eq!(error.message, sqln_core::text::PASSWORD_COMMAND_LONG);
}

#[tokio::test]
async fn a_command_that_writes_past_the_limits_does_not_wait_for_the_limit_of_time() {
    // Regression: each pipe closed at its limit, so a command that wrote more than a pipe
    // holds never ended, and the connect waited for the limit of 60 seconds.
    let block = 256 * 1024;
    let connector = connector(&format!(
        "head -c {block} /dev/zero | tr '\\0' m >&2; head -c {block} /dev/zero | tr '\\0' a"
    ));
    let limit = std::time::Duration::from_secs(20);
    let result = tokio::time::timeout(limit, connector.connect())
        .await
        .expect("the command ended before the limit of time");
    let Err(error) = result else {
        panic!("the output was too long");
    };
    assert_eq!(error.message, sqln_core::text::PASSWORD_COMMAND_LONG);
}

#[tokio::test]
async fn a_token_that_the_server_refuses_is_not_a_question_for_the_user() {
    let connector = connector("echo wrong-token");
    let Err(error) = connector.connect().await else {
        panic!("the server refused the token");
    };
    assert!(!error.password_refused);
    assert_eq!(error.message, sqln_core::text::PASSWORD_COMMAND_REFUSED);
}

/// True while the process is alive.
fn alive(process: &str) -> bool {
    Command::new("kill")
        .args(["-0", process])
        .stderr(Stdio::null())
        .status()
        .unwrap()
        .success()
}

fn wait_for(what: &str, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !done() {
        assert!(Instant::now() < deadline, "{what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[tokio::test]
async fn a_release_ends_a_command_that_runs() {
    let connector = Arc::new(connector("sleep 30"));
    let waiting = connector.clone();
    let task = tokio::spawn(async move { waiting.connect().await });
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    connector.release().await;
    let Err(error) = task.await.unwrap() else {
        panic!("the release ended the connect");
    };
    assert_eq!(error.kind, ErrorKind::Canceled);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_release_stops_the_whole_process_group_of_the_command() {
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join("token-group");
    let _ = std::fs::remove_file(&path);
    let connector = Arc::new(connector(&format!(
        "sleep 30 & echo \"$$ $!\" > '{}'; wait",
        path.display()
    )));
    let waiting = connector.clone();
    let task = tokio::spawn(async move { waiting.connect().await });
    wait_for("the command started", || {
        std::fs::read_to_string(&path).is_ok_and(|line| line.split_whitespace().count() == 2)
    });
    let started: Vec<String> = std::fs::read_to_string(&path)
        .unwrap()
        .split_whitespace()
        .map(str::to_owned)
        .collect();
    connector.release().await;
    let Err(error) = task.await.unwrap() else {
        panic!("the release ended the connect");
    };
    assert_eq!(error.kind, ErrorKind::Canceled);
    for process in &started {
        wait_for("the process still runs", || !alive(process));
    }
}

#[tokio::test]
async fn a_release_before_a_connect_ends_it_at_once() {
    let connector = connector("echo token-after-release");
    connector.release().await;
    let Err(error) = connector.connect().await else {
        panic!("the release ended the connect");
    };
    assert_eq!(error.kind, ErrorKind::Canceled);
    assert_eq!(seen("token-after-release"), 0);
}

#[test]
fn the_check_refuses_other_sources() {
    assert!(check("echo x", Engine::Postgres).is_ok());
    assert!(check("echo x", Engine::MySql).is_ok());
    assert!(check("echo x", Engine::Redis).is_err());
}
