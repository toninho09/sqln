//! The live tail of a log selector over the websocket of Loki. A local socket server
//! answers the build information and the labels, then upgrades the tail request.
#![allow(clippy::unwrap_used, clippy::expect_used)] // Test code: a panic is a failure.

use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use sqln_core::text;
use sqln_http::loki::LokiConnector;
use sqln_session::connector::target::parse_uri;
use sqln_session::connector::{Connector, ErrorKind};
use sqln_testkit::stop::refuse_stopped;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, ReadBuf};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;
use tokio_tungstenite::tungstenite::{
    Message, protocol::CloseFrame, protocol::frame::coding::CloseCode,
};

use super::{cells, fake, new_sink, open, received, sink_with_limit};

const BUILD_INFO: &str = r#"{"version":"3.5.1","revision":"abc"}"#;
const LABELS: &str = r#"{"status":"success","data":["host","job"]}"#;

/// What the socket server sends after the upgrade.
#[derive(Clone)]
enum Step {
    /// A text frame with log lines.
    Text(&'static str),
    /// A wait before the next step.
    Wait(Duration),
    /// A close frame.
    Close(Option<CloseFrame>),
    /// A wait for the close frame of the client.
    Hang,
}

/// The requests that the server saw, with one line for each request and each close.
#[derive(Default)]
struct Log {
    lines: Vec<String>,
}

struct Server {
    port: u16,
    log: Arc<Mutex<Log>>,
    task: JoinHandle<()>,
}

impl Drop for Server {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// Starts a server that answers the build information and the labels, and that upgrades
/// the tail request. `steps` run after the upgrade.
async fn server(steps: Vec<Step>) -> Server {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let log = Arc::new(Mutex::new(Log::default()));
    let task = tokio::spawn(serve(listener, steps, log.clone()));
    Server { port, log, task }
}

async fn serve(listener: TcpListener, steps: Vec<Step>, log: Arc<Mutex<Log>>) {
    loop {
        let Ok((stream, _)) = listener.accept().await else {
            return;
        };
        tokio::spawn(connection(stream, steps.clone(), log.clone()));
    }
}

async fn connection(mut stream: TcpStream, steps: Vec<Step>, log: Arc<Mutex<Log>>) {
    // Read the head of the request, one line at a time, up to its blank line.
    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    loop {
        let Ok(n) = stream.read_exact(&mut byte).await else {
            return;
        };
        if n == 0 {
            return;
        }
        head.push(byte[0]);
        if head.ends_with(b"\r\n\r\n") {
            break;
        }
    }
    let text = String::from_utf8_lossy(&head).into_owned();
    let request = text.lines().next().unwrap_or_default().to_owned();
    log.lock().unwrap().lines.push(request.clone());
    let path = request.split_whitespace().nth(1).unwrap_or_default();
    let answer: Option<&str> = match path.split('?').next().unwrap_or_default() {
        "/loki/api/v1/status/buildinfo" => Some(BUILD_INFO),
        "/loki/api/v1/labels" => Some(LABELS),
        path if path.starts_with("/loki/api/v1/tail") => None,
        _ => return,
    };
    if let Some(answer) = answer {
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}",
            answer.len()
        );
        let _ = stream.write_all(response.as_bytes()).await;
        return;
    }
    // The handshake reads the head again from `HeadFirst`, then the socket.
    let head_first = HeadFirst {
        head: head.clone(),
        read: 0,
        inner: stream,
    };
    let mut socket = tokio_tungstenite::accept_async(head_first).await.unwrap();
    log.lock().unwrap().lines.push("handshake done".to_owned());
    for step in steps {
        match step {
            Step::Text(text) => socket.send(Message::Text(text.into())).await.unwrap(),
            Step::Wait(duration) => tokio::time::sleep(duration).await,
            Step::Close(frame) => {
                socket.close(frame).await.unwrap();
                // The client answers with its close frame, or ends the socket.
                while let Some(Ok(_)) = socket.next().await {}
                log.lock().unwrap().lines.push("server closed".to_owned());
            }
            Step::Hang => {
                // Wait for the close frame of the client.
                loop {
                    match socket.next().await {
                        Some(Ok(Message::Close(_))) | None | Some(Err(_)) => break,
                        Some(Ok(_)) => {}
                    }
                }
                log.lock().unwrap().lines.push("client closed".to_owned());
                return;
            }
        }
    }
}

/// A stream that gives the saved head of the request first.
struct HeadFirst {
    head: Vec<u8>,
    read: usize,
    inner: TcpStream,
}

impl AsyncRead for HeadFirst {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        if self.read < self.head.len() {
            let end = (self.read + buf.remaining()).min(self.head.len());
            let bytes = &self.head[self.read..end];
            buf.put_slice(bytes);
            self.read = end;
            return Poll::Ready(Ok(()));
        }
        Pin::new(&mut self.inner).poll_read(cx, buf)
    }
}

impl AsyncWrite for HeadFirst {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        Pin::new(&mut self.inner).poll_write(cx, buf)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.inner).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}

/// Waits until the log of the server holds a line.
async fn waits(server: &Server, line: &str) {
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        if server.log.lock().unwrap().lines.iter().any(|l| l == line) {
            return;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "the server did not log {line:?}: {:?}",
            server.log.lock().unwrap().lines
        );
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

fn connector(server: &Server) -> LokiConnector {
    let uri = format!("loki://127.0.0.1:{}", server.port);
    LokiConnector::new(parse_uri(&uri).unwrap())
}

const BACKLOG: &str = r#"{"streams":[{"stream":{"job":"api","host":"a"},"values":[["1700000000000000000","line one"]]},{"stream":{"job":"web"},"values":[["1700000001000000000","line two"]]}],"dropped_entries":[]}"#;
const NEW_LINES: &str = r#"{"streams":[{"stream":{"job":"api","host":"b","extracted":"a, \"b\""},"values":[["1700000002000000000","line three"],["1700000003000000000","line four"]]}],"dropped_entries":[{"timestamp":"1700000001500000000","labels":{"job":"api"}}]}"#;

#[tokio::test]
async fn a_tail_pushes_the_backlog_then_the_new_lines_until_the_server_closes() {
    let server = server(vec![
        Step::Text(BACKLOG),
        Step::Wait(Duration::from_millis(20)),
        Step::Text(NEW_LINES),
        Step::Close(None),
    ])
    .await;
    let mut session = connector(&server).connect().await.unwrap();
    let (mut sink, mut inbox) = new_sink(100);
    sink.live();
    let end = session
        .run(r#"{job="api"} |= "line" LIMIT 50 TAIL"#, sink)
        .await
        .unwrap();
    assert_eq!(end.changed, None);
    let (columns, rows, notices) = received(&mut inbox);
    assert_eq!(columns, ["time", "line", "labels"]);
    let expected = [
        ("2023-11-14T22:13:20Z", "line one", r#"host="a", job="api""#),
        ("2023-11-14T22:13:21Z", "line two", r#"job="web""#),
        (
            "2023-11-14T22:13:22Z",
            "line three",
            r#"extracted="a, \"b\"", host="b", job="api""#,
        ),
        (
            "2023-11-14T22:13:23Z",
            "line four",
            r#"extracted="a, \"b\"", host="b", job="api""#,
        ),
    ];
    assert_eq!(rows.len(), expected.len());
    for (row, (time, line, labels)) in rows.iter().zip(expected) {
        assert_eq!(
            cells(row),
            [time, line, labels].map(|value| Some(value.to_owned()))
        );
    }
    assert_eq!(notices, [text::LOKI_TAIL_DROPPED, text::LOKI_TAIL_ENDED]);
    // The client reads labels only from the live frames.
    let lines = server.log.lock().unwrap().lines.clone();
    assert!(
        !lines
            .iter()
            .any(|line| line.contains("/loki/api/v1/labels")),
        "{lines:?}"
    );
    let tail = lines
        .iter()
        .find(|line| line.contains("/loki/api/v1/tail"))
        .unwrap();
    assert!(
        tail.contains("%7D%20%7C%3D%20%22line%22&limit=50"),
        "{tail}"
    );
    // The client answers the close frame of the server.
    waits(&server, "server closed").await;
}

#[tokio::test]
async fn an_abnormal_close_reports_the_server_error() {
    let server = server(vec![
        Step::Text(BACKLOG),
        Step::Close(Some(CloseFrame {
            code: CloseCode::Error,
            reason: "cannot read from ingesters".into(),
        })),
    ])
    .await;
    let mut session = connector(&server).connect().await.unwrap();
    let (mut sink, mut inbox) = new_sink(100);
    sink.live();
    let error = session.run(r#"{job="api"} TAIL"#, sink).await.unwrap_err();
    assert_eq!(error.kind, ErrorKind::Other);
    assert_eq!(
        error.message,
        "The server stopped the live query with WebSocket error 1011: cannot read from ingesters"
    );
    let (_, rows, notices) = received(&mut inbox);
    assert_eq!(rows.len(), 2);
    assert!(notices.is_empty());
    waits(&server, "server closed").await;
}

#[tokio::test]
async fn a_stop_closes_the_socket_of_the_tail() {
    stop_closes_tail(false).await;
}

#[tokio::test]
async fn the_session_canceller_closes_the_socket_of_the_tail() {
    stop_closes_tail(true).await;
}

async fn stop_closes_tail(use_canceller: bool) {
    let server = server(vec![Step::Text(BACKLOG), Step::Hang]).await;
    let mut session = connector(&server).connect().await.unwrap();
    let (mut sink, mut inbox) = new_sink(100);
    sink.live();
    let stop = sink.stop_token();
    let canceller = session.canceller();
    let run = tokio::spawn(async move {
        let result = session.run(r#"{job="api"} TAIL"#, sink).await;
        (session, result)
    });
    // The backlog arrives, then the server sends nothing.
    let mut backlog = Vec::new();
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        backlog.extend(received(&mut inbox).1);
        if backlog.len() == 2 {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "the backlog did not arrive: {:?}",
            server.log.lock().unwrap().lines
        );
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    if use_canceller {
        canceller.cancel().await.unwrap();
    } else {
        stop.cancel();
    }
    let (mut session, result) = tokio::time::timeout(Duration::from_secs(5), run)
        .await
        .expect("the tail stops")
        .unwrap();
    assert!(result.is_ok(), "{}", result.unwrap_err().message);
    // The server saw the close frame of the client.
    waits(&server, "client closed").await;
    // The session is ready for the next statement.
    let (columns, rows) = super::run(&mut session, "GET /loki/api/v1/labels").await;
    assert_eq!(columns, ["value"]);
    assert_eq!(rows.len(), 2);
}

#[tokio::test]
async fn a_frame_over_the_memory_limit_fails_with_its_reason() {
    let big = format!(
        r#"{{"streams":[{{"stream":{{"job":"api"}},"values":[["1700000000000000000","{}"]]}}]}}"#,
        "x".repeat(4096)
    );
    let server = server(vec![
        Step::Text(Box::leak(big.into_boxed_str())),
        Step::Hang,
    ])
    .await;
    let mut session = connector(&server).connect().await.unwrap();
    let (mut sink, mut inbox) = sink_with_limit(100, 2048);
    sink.live();
    let error = session.run(r#"{job="api"} TAIL"#, sink).await.unwrap_err();
    assert_eq!(error.kind, ErrorKind::Resource);
    assert_eq!(error.message, text::LOKI_TOO_LARGE);
    assert!(received(&mut inbox).1.is_empty());
}

#[tokio::test]
async fn repeated_stream_labels_cannot_expand_rows_over_the_memory_limit() {
    let lines = [r#"["1700000000000000000","line"]"#; 24].join(",");
    let frame = format!(
        r#"{{"streams":[{{"stream":{{"job":"{}"}},"values":[{lines}]}}]}}"#,
        "x".repeat(2048)
    );
    let server = server(vec![
        Step::Text(Box::leak(frame.into_boxed_str())),
        Step::Close(None),
    ])
    .await;
    let mut session = connector(&server).connect().await.unwrap();
    let limit = 32 * 1024;
    let (mut sink, mut inbox) = sink_with_limit(100, limit);
    sink.live();
    let error = session.run(r#"{job="api"} TAIL"#, sink).await.unwrap_err();
    assert_eq!(error.kind, ErrorKind::Resource);
    assert_eq!(error.message, text::LOKI_TOO_LARGE);
    let rows = received(&mut inbox).1;
    assert!(!rows.is_empty());
    assert!(rows.iter().map(sqln_core::grid::row_cost).sum::<usize>() <= limit);
}

#[tokio::test]
async fn a_refused_tail_gives_its_status_and_reason() {
    for (status, body, kind, reason) in [
        (
            401,
            r#"{"status":"error","error":"no auth"}"#,
            ErrorKind::Auth,
            "no auth",
        ),
        (
            400,
            "parse error: unexpected IDENTIFIER\n",
            ErrorKind::Syntax,
            "parse error: unexpected IDENTIFIER",
        ),
    ] {
        let server = fake(move |method, path, _| {
            assert_eq!(method, "GET");
            assert!(path.starts_with("/loki/api/v1/tail?query="), "{path}");
            (status, body.as_bytes().to_vec())
        });
        let mut session = open(&server).await;
        let (mut sink, _inbox) = new_sink(10);
        sink.live();
        let error = session.run(r#"{job="api"} TAIL"#, sink).await.unwrap_err();
        assert_eq!(error.kind, kind);
        assert_eq!(error.message, reason);
    }
}

#[tokio::test]
async fn a_stop_before_the_start_sends_no_request() {
    let server = server(vec![]).await;
    let session = connector(&server).connect().await.unwrap();
    let mut session = session;
    refuse_stopped(session.as_mut(), r#"{job="api"} TAIL"#, &[]).await;
    assert_eq!(server.log.lock().unwrap().lines.len(), 1);
}
