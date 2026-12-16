// Tests of the command before a connection. The command writes its local port to a
// file, and the test listens on that port in place of `ssh`.

use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use futures_util::FutureExt;
use sqln_session::connector::http::endpoint;
use sqln_session::connector::target::{Address, Engine, NetworkTarget, Tls, parse_uri};
use sqln_session::connector::tunnel::{TunnelConnector, check};
use sqln_session::connector::{ConnectError, Connector, ErrorKind, Fix, Session, StatementEnd};
use sqln_sql::sql::Dialect;
use sqln_testkit::mock::MockConnector;

/// A driver that opens a TCP connection to its target, and then gives a fake session.
struct Driver(NetworkTarget);

#[async_trait]
impl Connector for Driver {
    fn dialect(&self) -> Dialect {
        Dialect::Postgres
    }

    async fn connect(&self) -> Result<Box<dyn Session>, ConnectError> {
        let Address::Tcp { host, port } = &self.0.address else {
            panic!("the target has a host");
        };
        tokio::net::TcpStream::connect(self.0.dial(host, *port))
            .await
            .map_err(|error| ConnectError::new(error.to_string()))?;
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

/// A driver that reads a server mode in its first session, as the MySQL driver does.
struct ModeDriver {
    driver: Driver,
    read: AtomicBool,
}

#[async_trait]
impl Connector for ModeDriver {
    fn dialect(&self) -> Dialect {
        if self.read.load(Ordering::SeqCst) {
            Dialect::MySqlNoBackslash
        } else {
            Dialect::MySql
        }
    }

    fn dialect_known(&self) -> bool {
        self.read.load(Ordering::SeqCst)
    }

    async fn connect(&self) -> Result<Box<dyn Session>, ConnectError> {
        let session = self.driver.connect().await?;
        self.read.store(true, Ordering::SeqCst);
        Ok(session)
    }
}

fn open_mode(target: NetworkTarget) -> Arc<dyn Connector> {
    Arc::new(ModeDriver {
        driver: Driver(target),
        read: AtomicBool::new(false),
    })
}

/// A driver of a remote server without TLS: it connects only after the acceptance of a
/// connection without TLS.
struct PlainDriver {
    driver: Driver,
    allowed: AtomicBool,
}

#[async_trait]
impl Connector for PlainDriver {
    fn dialect(&self) -> Dialect {
        Dialect::Postgres
    }

    async fn connect(&self) -> Result<Box<dyn Session>, ConnectError> {
        if !self.allowed.load(Ordering::SeqCst) {
            return Err(ConnectError::new("no TLS").fix(Some(Fix::PlainFallback)));
        }
        self.driver.connect().await
    }

    fn allow_plain_tls(&self) {
        self.allowed.store(true, Ordering::SeqCst);
    }
}

fn open_plain(target: NetworkTarget) -> Arc<dyn Connector> {
    Arc::new(PlainDriver {
        driver: Driver(target),
        allowed: AtomicBool::new(false),
    })
}

fn connector(command: String) -> TunnelConnector {
    let mut target = parse_uri("postgres://u@db.internal").unwrap();
    target.tls = Tls::Disabled;
    TunnelConnector::new(target, command, open)
}

/// A file that no earlier run left.
fn report(name: &str) -> PathBuf {
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("tunnel-{name}"));
    let _ = fs::remove_file(&path);
    path
}

fn lines(path: &Path) -> Vec<Vec<String>> {
    fs::read_to_string(path)
        .unwrap_or_default()
        .split_inclusive('\n')
        .filter(|line| line.ends_with('\n'))
        .map(|line| line.split_whitespace().map(str::to_owned).collect())
        .collect()
}

/// Listens on the port of each new line of the file.
fn listen(path: PathBuf) {
    std::thread::spawn(move || {
        let mut seen = 0;
        let deadline = Instant::now() + Duration::from_secs(20);
        while Instant::now() < deadline {
            for line in lines(&path).into_iter().skip(seen) {
                seen += 1;
                let listener = TcpListener::bind(("127.0.0.1", line[0].parse().unwrap())).unwrap();
                std::thread::spawn(move || for _ in listener.incoming() {});
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    });
}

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

/// A command that writes its port and its processes, and then waits. The shell and its
/// child must both stop.
fn waiting(path: &Path) -> String {
    format!(
        "sleep 30 & echo \"$SQLN_LOCAL_PORT $$ $! $SQLN_HOST $SQLN_PORT\" >> '{}'; wait",
        path.display()
    )
}

fn assert_stopped(processes: &[String]) {
    for process in &processes[1..3] {
        wait_for("the command still runs", || !alive(process));
    }
}

#[tokio::test]
async fn the_command_gets_the_address_and_the_driver_uses_its_port() {
    let path = report("variables");
    listen(path.clone());
    let connector = connector(waiting(&path));
    assert!(lines(&path).is_empty(), "nothing starts before a session");
    connector.connect().await.unwrap();
    connector.connect().await.unwrap();
    let started = lines(&path);
    assert_eq!(started.len(), 1, "one command serves each session");
    assert_eq!(started[0][3..], ["db.internal", "5432"]);
    connector.release().await;
    assert_stopped(&started[0]);
}

#[tokio::test]
async fn the_dialect_comes_from_the_driver_that_opened_the_session() {
    // Regression: the dialect came from a driver that never connects, so the mode that
    // the session read stayed unknown and each run read it again.
    let path = report("mode");
    listen(path.clone());
    let mut target = parse_uri("postgres://u@db.internal").unwrap();
    target.tls = Tls::Disabled;
    let connector = TunnelConnector::new(target, waiting(&path), open_mode);
    assert!(!connector.dialect_known());
    assert_eq!(connector.dialect(), Dialect::MySql);
    connector.connect().await.unwrap();
    assert!(connector.dialect_known());
    assert_eq!(connector.dialect(), Dialect::MySqlNoBackslash);
    connector.release().await;
    assert_stopped(&lines(&path)[0]);
}

#[tokio::test]
async fn a_drop_stops_the_command() {
    let path = report("drop");
    listen(path.clone());
    let connector = connector(waiting(&path));
    connector.connect().await.unwrap();
    drop(connector);
    assert_stopped(&lines(&path)[0]);
}

#[tokio::test]
async fn a_release_before_a_connect_ends_it_at_once() {
    let path = report("released");
    let connector = connector(waiting(&path));
    connector.release().await;
    let Err(error) = connector.connect().await else {
        panic!("the release ended the connect");
    };
    assert_eq!(error.kind, ErrorKind::Canceled);
    assert!(
        lines(&path).is_empty(),
        "no command starts after the release"
    );
}

#[tokio::test]
async fn a_command_that_stopped_gets_a_new_one() {
    let path = report("again");
    listen(path.clone());
    let connector = connector(waiting(&path));
    connector.connect().await.unwrap();
    let first = lines(&path)[0].clone();
    assert!(
        Command::new("kill")
            .arg(&first[1])
            .status()
            .unwrap()
            .success()
    );
    let deadline = Instant::now() + Duration::from_secs(10);
    while lines(&path).len() < 2 {
        connector.connect().await.unwrap();
        assert!(Instant::now() < deadline, "no new command");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_stopped(&first);
}

#[tokio::test]
async fn a_start_that_ends_without_a_session_stops_the_command() {
    let path = report("cancel");
    // Nothing listens on the port.
    let connector = connector(waiting(&path));
    let limit = tokio::time::timeout(Duration::from_secs(1), connector.connect()).await;
    assert!(limit.is_err());
    assert_stopped(&lines(&path)[0]);
}

#[tokio::test]
async fn a_release_ends_each_start_that_waits_for_the_port() {
    let path = report("release");
    // Nothing listens on the port, so the start waits.
    let connector = connector(waiting(&path));
    let release = async {
        while lines(&path).is_empty() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        connector.release().await;
    };
    // The second connect waits behind the first one.
    let all = async { tokio::join!(connector.connect(), connector.connect(), release) };
    let (first, second, ()) = tokio::time::timeout(Duration::from_secs(10), all)
        .await
        .expect("the release waits for the start");
    for session in [first, second] {
        assert_eq!(session.err().unwrap().kind, ErrorKind::Canceled);
    }
    let started = lines(&path);
    assert_eq!(started.len(), 1, "no new command starts");
    assert_stopped(&started[0]);
}

#[tokio::test]
async fn a_command_that_ends_gives_its_status_and_its_messages() {
    let connector =
        connector("echo 'no route to the bastion' >&2; exit 3 # $SQLN_LOCAL_PORT".into());
    let error = connector.connect().await.err().unwrap();
    assert!(
        error.message.contains("exit status: 3"),
        "{}",
        error.message
    );
    assert!(
        error.message.contains("no route to the bastion"),
        "{}",
        error.message
    );
    assert_eq!(error.fix, Some(Fix::PreConnect));
}

#[test]
fn a_command_that_cannot_work_is_refused() {
    let command = "ssh -N -L $SQLN_LOCAL_PORT:db:5432 bastion";
    assert_eq!(check(command, Engine::Postgres, "10.0.0.5"), Ok(()));
    assert_eq!(check(command, Engine::ClickHouse, "db.internal"), Ok(()));
    for (command, engine, host) in [
        (command, Engine::Kafka, "db"),
        (command, Engine::Mongodb, "db"),
        (command, Engine::Cassandra, "db"),
        (command, Engine::Postgres, "/var/run/postgresql"),
        (command, Engine::ClickHouse, "10.0.0.5"),
        (command, Engine::Elasticsearch, "[::1]"),
        ("ssh -N -L 5432:db:5432 bastion", Engine::Postgres, "db"),
        ("echo $SQLN_LOCAL_PORT\nrm file", Engine::Postgres, "db"),
        ("echo $SQLN_LOCAL_PORT \u{1b}[2J", Engine::Postgres, "db"),
        ("  ", Engine::Postgres, "db"),
    ] {
        assert!(check(command, engine, host).is_err(), "{command:?} {host}");
    }
}

#[tokio::test]
async fn an_http_source_sends_the_name_of_its_server_to_the_local_port() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let local = listener.local_addr().unwrap().port();
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut request = Vec::new();
        let mut part = [0; 1024];
        while !request.windows(4).any(|end| end == b"\r\n\r\n") {
            let read = stream.read(&mut part).unwrap();
            assert!(read > 0, "the request ended early");
            request.extend_from_slice(&part[..read]);
        }
        stream
            .write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 0\r\n\r\n")
            .unwrap();
        String::from_utf8(request).unwrap().to_ascii_lowercase()
    });
    let mut target = parse_uri("clickhouse://u@db.invalid:8123").unwrap();
    target.tls = Tls::Disabled;
    target.local_port = Some(local);
    let (base, client) = endpoint(&target, "ClickHouse", None).unwrap();
    client.get(format!("{base}/ping")).send().await.unwrap();
    let request = server.join().unwrap();
    assert!(request.starts_with("get /ping http/1.1"), "{request}");
    assert!(
        request.contains("\r\nhost: db.invalid:8123\r\n"),
        "{request}"
    );
}

#[tokio::test]
async fn an_acceptance_while_the_command_starts_reaches_its_driver() {
    // Regression: the acceptance of a connection without TLS that came while the command
    // started was lost, so the connect failed and the user had to repeat it.
    let path = report("plain");
    let mut target = parse_uri("postgres://u@db.internal").unwrap();
    target.tls = Tls::Disabled;
    let connector = Arc::new(TunnelConnector::new(target, waiting(&path), open_plain));
    let connect = tokio::spawn({
        let connector = connector.clone();
        async move { connector.connect().await.map(|_| ()) }
    });
    // The command runs, and its port does not answer yet.
    while lines(&path).is_empty() {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    connector.allow_plain_tls();
    listen(path.clone());
    connect.await.unwrap().unwrap();
    connector.release().await;
    assert_stopped(&lines(&path)[0]);
}
