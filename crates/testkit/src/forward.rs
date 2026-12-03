//! A stand-in for `ssh -L` in the tests of a command before a connection.

use std::io;
use std::net::{Shutdown, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

/// The most time that a test needs its forwarded port.
const LIMIT: Duration = Duration::from_secs(60);

/// Returns a command before a connection that writes its local port to a file, and then
/// waits. A thread of the test forwards each such port to `server` on this computer.
pub fn forwarding_command(server: u16) -> String {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let report: PathBuf = std::env::temp_dir().join(format!(
        "sqln-forward-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::SeqCst)
    ));
    let _ = std::fs::remove_file(&report);
    let command = format!(
        "echo $SQLN_LOCAL_PORT >> '{}'; exec sleep 60",
        report.display()
    );
    std::thread::spawn(move || watch(&report, server));
    command
}

fn watch(report: &Path, server: u16) {
    let mut seen = 0;
    let end = Instant::now() + LIMIT;
    while Instant::now() < end {
        let text = std::fs::read_to_string(report).unwrap_or_default();
        let lines = text
            .split_inclusive('\n')
            .filter(|line| line.ends_with('\n'));
        for line in lines.skip(seen) {
            seen += 1;
            let port: u16 = line.trim().parse().unwrap();
            let listener = TcpListener::bind(("127.0.0.1", port)).unwrap();
            std::thread::spawn(move || accept(&listener, server));
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let _ = std::fs::remove_file(report);
}

fn accept(listener: &TcpListener, server: u16) {
    for client in listener.incoming().flatten() {
        let Ok(upstream) = TcpStream::connect(("127.0.0.1", server)) else {
            continue;
        };
        copy(&client, &upstream);
        copy(&upstream, &client);
    }
}

fn copy(from: &TcpStream, to: &TcpStream) {
    let mut from = from.try_clone().unwrap();
    let mut to = to.try_clone().unwrap();
    std::thread::spawn(move || {
        let _ = io::copy(&mut from, &mut to);
        let _ = to.shutdown(Shutdown::Write);
    });
}
