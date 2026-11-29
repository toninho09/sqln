//! The contract of a stop that comes before the start of a statement. Each driver has a
//! test with these helpers. The test also checks that the database got nothing.

use std::sync::Arc;

use sqln_core::grid::Budget;
use sqln_core::sink::{ResultSink, SinkEvent, StatementKey};
use sqln_core::text::STOPPED_BEFORE_SEND;
use sqln_session::connector::{ErrorKind, Session};
use sqln_sql::sql::parameters::Parameter;
use tokio::sync::mpsc::{Receiver, channel};

fn sink() -> (ResultSink, Receiver<SinkEvent>) {
    let (events, inbox) = channel(64);
    let key = StatementKey {
        console: 1,
        execution: 1,
        index: 0,
    };
    let budget = Arc::new(Budget::new(1 << 20));
    (ResultSink::new(key, events, budget, 10), inbox)
}

/// Runs a statement whose stop came first, and checks that the driver refuses it. With
/// parameters, it uses the path of the bindings.
pub async fn refuse_stopped(session: &mut dyn Session, sql: &str, parameters: &[Parameter]) {
    let (sink, _inbox) = sink();
    sink.stop_token().cancel();
    let result = if parameters.is_empty() {
        session.run(sql, sink).await
    } else {
        session.run_parameters(sql, parameters, sink).await
    };
    let error = result.expect_err(sql);
    assert_eq!(error.kind, ErrorKind::Canceled, "{sql}: {}", error.message);
    assert_eq!(error.message, STOPPED_BEFORE_SEND, "{sql}");
}

/// Runs a statement and returns the first cell of its result.
pub async fn first_cell(session: &mut dyn Session, sql: &str) -> Option<String> {
    let (sink, mut inbox) = sink();
    if let Err(error) = session.run(sql, sink).await {
        panic!("{sql}: {}", error.message);
    }
    while let Ok(event) = inbox.try_recv() {
        if let SinkEvent::Rows { rows, .. } = event {
            return rows.first()?.text(0);
        }
    }
    None
}
