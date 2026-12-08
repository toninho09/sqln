//! Tests of an answer from a server that sends the tag header of errors. The HTTP helper
//! of the testkit cannot send a header, so this file has a server of its own.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};

use sqln_core::grid::Value;
use sqln_http::clickhouse::ClickHouseConnector;
use sqln_session::connector::target::parse_uri;
use sqln_session::connector::{Connector, ErrorKind, Session};

use super::{new_sink, received};

const TAG: &str = "rnywyenlaeqynhmu";

/// Starts a server on a free port. It answers the connection check with `1`, and each
/// other statement with `answer` in chunks of seven bytes, with the tag header.
fn tagged_server(answer: Vec<u8>) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for mut socket in listener.incoming().flatten() {
            if request_body(&mut socket) == b"SELECT 1" {
                let _ = socket.write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n1\n",
                );
                continue;
            }
            let head = format!(
                "HTTP/1.1 200 OK\r\nX-ClickHouse-Exception-Tag: {TAG}\r\n\
                 Transfer-Encoding: chunked\r\nConnection: close\r\n\r\n"
            );
            let _ = socket.write_all(head.as_bytes());
            for part in answer.chunks(7) {
                let _ = socket.write_all(format!("{:x}\r\n", part.len()).as_bytes());
                let _ = socket.write_all(part);
                let _ = socket.write_all(b"\r\n");
            }
            let _ = socket.write_all(b"0\r\n\r\n");
        }
    });
    port
}

/// Reads one request and returns its body, which holds the statement.
fn request_body(socket: &mut TcpStream) -> Vec<u8> {
    let mut request = Vec::new();
    let mut buffer = [0u8; 4096];
    loop {
        let count = match socket.read(&mut buffer) {
            Ok(count) if count > 0 => count,
            _ => return Vec::new(),
        };
        request.extend_from_slice(&buffer[..count]);
        let Some(end) = request.windows(4).position(|bytes| bytes == b"\r\n\r\n") else {
            continue;
        };
        let head = String::from_utf8_lossy(&request[..end]).to_lowercase();
        let size = head
            .lines()
            .find_map(|line| {
                line.strip_prefix("content-length:")
                    .and_then(|size| size.trim().parse::<usize>().ok())
            })
            .unwrap_or(0);
        if request.len() >= end + 4 + size {
            return request[end + 4..end + 4 + size].to_vec();
        }
    }
}

fn connector(port: u16) -> ClickHouseConnector {
    let target = parse_uri(&format!("clickhouse://sqln:spike@127.0.0.1:{port}/sales")).unwrap();
    ClickHouseConnector::new(target)
}

#[tokio::test]
async fn rows_that_repeat_the_mark_or_the_text_of_an_error_stay_rows() {
    let answer = b"value\nString\n__exception__\nCode: 62. DB::Exception: Syntax error: \
                   failed at position 8. (SYNTAX_ERROR) (version 25.11.1.1 (official build))\n";
    let port = tagged_server(answer.to_vec());
    let mut session: Box<dyn Session> = connector(port).connect().await.unwrap();
    let (sink, mut inbox) = new_sink(1000);
    let end = session.run("SELECT value FROM t", sink).await.unwrap();
    assert_eq!(end.rows, 2);
    let (_, _, rows) = received(&mut inbox);
    assert_eq!(rows[0].get(0), Some(Value::Text("__exception__")));
    assert!(matches!(
        rows[1].get(0),
        Some(Value::Text(text)) if text.starts_with("Code: 62.")
    ));
}

#[tokio::test]
async fn an_error_block_with_the_tag_ends_the_statement_after_its_rows() {
    let message = "Code: 241. DB::Exception: Memory limit exceeded. (MEMORY_LIMIT_EXCEEDED) \
                   (version 25.11.1.1 (official build))\n";
    // The block starts after a line with only a carriage return, and it ends with the
    // length and the tag of the message, then the mark again.
    let answer = format!(
        "n\nUInt64\n1\n2\n\r\n__exception__\r\n{TAG}\r\n{message}{} {TAG}\r\n__exception__\r\n",
        message.len()
    );
    let port = tagged_server(answer.into_bytes());
    let mut session: Box<dyn Session> = connector(port).connect().await.unwrap();
    let (sink, mut inbox) = new_sink(1000);
    let error = session.run("SELECT n", sink).await.unwrap_err();
    assert_eq!(error.kind, ErrorKind::Resource);
    assert!(error.message.starts_with("Code: 241."), "{}", error.message);
    assert!(!error.message.contains(TAG), "{}", error.message);
    assert!(
        !error.message.contains("__exception__"),
        "{}",
        error.message
    );
    // The rows before the block stay in the grid, and the carriage return is no row.
    assert_eq!(received(&mut inbox).2.len(), 2);
}
