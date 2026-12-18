//! `sqln watch`: runs one read repeatedly and reacts when its result meets a
//! condition. The session is read-only and no result is stored: a round keeps only
//! the row count, the first row, and a hash of the rows.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{self, Write};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use super::{
    Access, Drain, Error, Executor, SIGNAL_CHECK, Sinks, auth, dialect_of, drain, explain,
    report_failure, resolve, split,
};
use crate::exec::RunOptions;
use crate::grid::{Row, Value, printable};
use crate::sql::{self, Dialect};
use crate::store::audit::Source as AuditSource;

/// The failures in a row that end the command.
const MAX_FAILURES: u32 = 3;
/// The longest text that a first-row value gives to `--exec`.
const VALUE_LIMIT: usize = 4096;

/// The options of `sqln watch`.
pub struct Watch {
    pub access: Access,
    pub sql: String,
    pub interval: Duration,
    pub when: Condition,
    /// The command that runs when the condition goes from false to true.
    pub exec: Option<String>,
    pub exit_on_match: bool,
    /// Authorizes the download of a DuckDB extension and a connection without TLS to a
    /// remote server without TLS.
    pub yes: bool,
}

/// A comparison of a number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Gt,
    Ge,
    Lt,
    Le,
    Eq,
    Ne,
}

impl Op {
    fn holds(self, left: f64, right: f64) -> bool {
        match self {
            Self::Gt => left > right,
            Self::Ge => left >= right,
            Self::Lt => left < right,
            Self::Le => left <= right,
            Self::Eq => left == right,
            Self::Ne => left != right,
        }
    }
}

/// What the result must show for `--exec` to run.
#[derive(Clone, Debug, PartialEq)]
pub enum Condition {
    /// `rows>0`.
    Rows,
    /// `rows=0`.
    NoRows,
    /// `changed`: the rows differ from the previous round.
    Changed,
    /// `<column> <op> <number>`, on the first row.
    Compare { column: String, op: Op, number: f64 },
}

pub const WHEN_USAGE: &str =
    "--when needs rows>0, rows=0, changed, or <column> <op> <number> with >, >=, <, <=, =, or !=.";

impl Condition {
    pub fn parse(text: &str) -> Result<Self, String> {
        let compact: String = text
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect::<String>()
            .to_ascii_lowercase();
        match compact.as_str() {
            "rows>0" => return Ok(Self::Rows),
            "rows=0" => return Ok(Self::NoRows),
            "changed" => return Ok(Self::Changed),
            _ => {}
        }
        let at = text.find(['<', '>', '=', '!']).ok_or(WHEN_USAGE)?;
        let (column, rest) = text.split_at(at);
        let (op, number) = if let Some(number) = rest.strip_prefix(">=") {
            (Op::Ge, number)
        } else if let Some(number) = rest.strip_prefix("<=") {
            (Op::Le, number)
        } else if let Some(number) = rest.strip_prefix("!=") {
            (Op::Ne, number)
        } else if let Some(number) = rest.strip_prefix('>') {
            (Op::Gt, number)
        } else if let Some(number) = rest.strip_prefix('<') {
            (Op::Lt, number)
        } else if let Some(number) = rest.strip_prefix('=') {
            (Op::Eq, number)
        } else {
            return Err(WHEN_USAGE.to_owned());
        };
        let column = column.trim();
        let number: f64 = number
            .trim()
            .parse()
            .ok()
            .filter(|number: &f64| number.is_finite())
            .ok_or(WHEN_USAGE)?;
        if column.is_empty() {
            return Err(WHEN_USAGE.to_owned());
        }
        Ok(Self::Compare {
            column: column.to_owned(),
            op,
            number,
        })
    }

    /// Tells whether the round meets the condition. `previous` is the last round that
    /// ran.
    fn matches(&self, round: &Round, previous: Option<&Round>) -> Result<bool, String> {
        match self {
            Self::Rows => Ok(round.rows > 0),
            Self::NoRows => Ok(round.rows == 0),
            Self::Changed => Ok(previous
                .is_some_and(|before| (before.rows, before.hash) != (round.rows, round.hash))),
            Self::Compare { column, op, number } => {
                let Some(first) = &round.first else {
                    return Ok(false);
                };
                let index = round
                    .columns
                    .iter()
                    .position(|name| name == column)
                    .or_else(|| {
                        round
                            .columns
                            .iter()
                            .position(|name| name.eq_ignore_ascii_case(column))
                    })
                    .ok_or_else(|| format!("The result has no column {}.", printable(column)))?;
                let Some(text) = first.get(index).and_then(Option::as_ref) else {
                    return Ok(false);
                };
                let value: f64 = text
                    .trim()
                    .parse()
                    .ok()
                    .filter(|number: &f64| number.is_finite())
                    .ok_or_else(|| {
                        format!(
                            "The value of column {} in the first row is not a number.",
                            printable(column)
                        )
                    })?;
                Ok(op.holds(value, *number))
            }
        }
    }
}

/// The collector of the rows of one round. It keeps a bounded part of the result.
#[derive(Default)]
pub(super) struct Collector {
    columns: Vec<String>,
    rows: u64,
    /// The first row, with `None` for NULL.
    first: Option<Vec<Option<String>>>,
    hasher: DefaultHasher,
}

impl Collector {
    pub(super) fn start_set(&mut self, columns: &[String]) {
        if self.columns.is_empty() {
            self.columns = columns.to_vec();
        }
    }

    pub(super) fn rows(&mut self, rows: &[Row]) {
        for row in rows {
            if self.first.is_none() {
                self.first = Some(
                    row.cells()
                        .map(|value| match value {
                            Value::Null => None,
                            other => Some(other.display().chars().take(VALUE_LIMIT).collect()),
                        })
                        .collect(),
                );
            }
            for value in row.cells() {
                match value {
                    Value::Null => self.hasher.write_u8(0),
                    Value::Text(text) => {
                        self.hasher.write_u8(1);
                        text.hash(&mut self.hasher);
                    }
                    Value::Number(text) => {
                        self.hasher.write_u8(2);
                        text.hash(&mut self.hasher);
                    }
                    Value::Binary(_) => {
                        self.hasher.write_u8(3);
                        value.display().hash(&mut self.hasher);
                    }
                }
            }
            self.hasher.write_u8(0xff);
            self.rows += 1;
        }
    }

    fn finish(self) -> Round {
        Round {
            columns: self.columns,
            rows: self.rows,
            first: self.first,
            hash: self.hasher.finish(),
        }
    }
}

/// What one run of the statement showed.
struct Round {
    columns: Vec<String>,
    rows: u64,
    first: Option<Vec<Option<String>>>,
    hash: u64,
}

impl Round {
    /// The first value of the first row, for `--exec`.
    fn value(&self) -> String {
        self.first
            .as_ref()
            .and_then(|row| row.first())
            .and_then(Option::as_ref)
            .cloned()
            .unwrap_or_default()
    }
}

/// Runs the statement every interval until a signal, a match with `--exit-on-match`,
/// or three failures in a row.
pub fn watch(request: Watch) -> Result<(), Error> {
    let (mut definition, stored, _) = resolve(&request.access)?;
    let dialect = dialect_of(&definition);
    let statement = single(&request.sql, dialect)?;
    auth::authenticate(&mut definition, stored.as_ref(), &request.access)?;
    let _copy = super::url::prepare(
        &mut definition,
        stored.as_ref(),
        &request.access,
        request.yes,
    )?;
    let mut executor = Executor::new()?;
    executor.audit(&request.access.store, AuditSource::Watch);
    let connection = executor.add(&definition, true);
    if request.yes {
        executor.manager.allow_plain_tls(connection);
    }
    crate::log::event("watch started");
    let result = repeat(
        &mut executor,
        connection,
        &definition.name,
        &request,
        statement,
    );
    executor.manager.remove_connection(connection);
    executor.shutdown();
    result
}

/// Checks that the text holds one statement and that it only reads.
fn single(sql: &str, dialect: Dialect) -> Result<String, Error> {
    let mut statements = split(sql, dialect)?;
    if statements.len() != 1 {
        return Err(Error::usage(format!(
            "sqln watch runs one statement, and --execute holds {}.",
            statements.len()
        )));
    }
    let statement = statements.remove(0);
    if sql::is_continuous(&statement, dialect) {
        return Err(Error::usage(
            "sqln watch needs a statement that ends on its own. Continuous commands cannot repeat.",
        ));
    }
    if !sql::is_known_read(&statement, dialect) {
        return Err(Error::usage(
            "sqln watch only reads. Use --execute to run a statement that changes data.",
        ));
    }
    Ok(statement)
}

fn repeat(
    executor: &mut Executor,
    connection: crate::exec::ConnectionId,
    name: &str,
    request: &Watch,
    statement: String,
) -> Result<(), Error> {
    // The mode of the server can change the split of the text.
    let statement = match executor.server_dialect(connection)? {
        Some(server) => single(&request.sql, server)?,
        None => statement,
    };
    let console = executor.console(connection)?;
    let mut sinks = Sinks::new(None, &executor.signals.stopped, &executor.stream_stopped)?;
    let mut previous: Option<Round> = None;
    let mut matched_before = false;
    let mut failures = 0;
    loop {
        if executor.signals.stopped.load(Ordering::Relaxed) {
            return Ok(());
        }
        sinks.collector = Some(Collector::default());
        let execution = executor.manager.run(
            console,
            vec![statement.clone()],
            RunOptions {
                stream: true,
                ..RunOptions::default()
            },
        );
        let mut context = Drain {
            manager: &executor.manager,
            events: &mut executor.events,
            console,
            stopped: &executor.signals.stopped,
        };
        let summary = drain(&mut context, execution, false, false, None, &mut sinks)?;
        if summary.signal {
            return Ok(());
        }
        let round = if summary.failed() {
            let failure = explain(&summary, 1, false);
            Err((failure.message.clone(), failure.hint()))
        } else {
            let round = sinks.collector.take().unwrap_or_default().finish();
            match request.when.matches(&round, previous.as_ref()) {
                Ok(matched) => Ok((round, matched)),
                Err(reason) => Err((reason, None)),
            }
        };
        match round {
            Err((reason, hint)) => {
                failures += 1;
                report_failure(
                    &format!("The check failed ({failures} of {MAX_FAILURES}): {reason}"),
                    hint.as_deref(),
                );
                if failures >= MAX_FAILURES {
                    return Err(Error::failed(format!(
                        "The check failed {MAX_FAILURES} times in a row. Last failure: {reason}"
                    )));
                }
            }
            Ok((round, matched)) => {
                failures = 0;
                writeln!(
                    io::stdout(),
                    "{}\t{}\t{}",
                    now(),
                    round.rows,
                    if matched { "match" } else { "no match" }
                )?;
                if matched && !matched_before {
                    if let Some(command) = &request.exec
                        && !run_command(command, name, &round, &executor.signals.stopped)
                    {
                        return Ok(());
                    }
                    if request.exit_on_match {
                        return Ok(());
                    }
                }
                matched_before = matched;
                previous = Some(round);
            }
        }
        executor.warn_audit();
        if !sleep(executor, request.interval) {
            return Ok(());
        }
    }
}

/// The time of a line, in UTC.
fn now() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |elapsed| elapsed.as_secs_f64());
    sql::window::rfc3339(seconds.floor())
}

/// Waits for the interval and returns false when a signal came.
fn sleep(executor: &Executor, interval: Duration) -> bool {
    sleep_until(&executor.signals.stopped, interval)
}

fn sleep_until(stopped: &AtomicBool, interval: Duration) -> bool {
    let deadline = Instant::now().checked_add(interval);
    loop {
        if stopped.load(Ordering::Relaxed) {
            return false;
        }
        let step = match deadline {
            Some(deadline) => {
                let left = deadline.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    return true;
                }
                left.min(SIGNAL_CHECK)
            }
            None => SIGNAL_CHECK,
        };
        std::thread::sleep(step);
    }
}

/// Sends the standard output of `--exec` to standard error so it never mixes with
/// the watch lines on standard output.
fn stderr_stdio() -> Stdio {
    #[cfg(unix)]
    {
        use std::os::fd::AsFd;
        io::stderr()
            .as_fd()
            .try_clone_to_owned()
            .map_or_else(|_| Stdio::null(), Stdio::from)
    }
    #[cfg(windows)]
    {
        use std::os::windows::io::AsHandle;
        io::stderr()
            .as_handle()
            .try_clone_to_owned()
            .map_or_else(|_| Stdio::null(), Stdio::from)
    }
    #[cfg(not(any(unix, windows)))]
    {
        Stdio::null()
    }
}

/// Ends a running `--exec` child and, on Unix, its process group.
fn stop_child(child: &mut Child) {
    #[cfg(unix)]
    {
        let pgid = i32::try_from(child.id())
            .ok()
            .and_then(rustix::process::Pid::from_raw);
        if let Some(pgid) = pgid {
            let _ = rustix::process::kill_process_group(pgid, rustix::process::Signal::TERM);
        }
        let deadline = Instant::now() + Duration::from_millis(200);
        while Instant::now() < deadline {
            // An error of `try_wait` does not prove the end: go on to the KILL.
            match child.try_wait() {
                Ok(Some(_)) => return,
                Ok(None) => {}
                Err(_) => break,
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        if let Some(pgid) = pgid {
            let _ = rustix::process::kill_process_group(pgid, rustix::process::Signal::KILL);
        }
    }
    let _ = child.kill();
    let _ = child.wait();
}

/// Runs the command of `--exec`. The values go by the environment and never into the
/// text of the command. Its standard output goes to standard error, and a stop signal
/// ends it. Returns false when a stop signal came. A failure of the command is
/// reported and does not stop the watch.
fn run_command(command: &str, connection: &str, round: &Round, stopped: &AtomicBool) -> bool {
    if stopped.load(Ordering::Relaxed) {
        return false;
    }
    #[cfg(unix)]
    let mut process = {
        use std::os::unix::process::CommandExt;
        let mut process = Command::new("sh");
        process.args(["-c", command]).process_group(0);
        process
    };
    #[cfg(not(unix))]
    let mut process = {
        let mut process = Command::new("cmd");
        process.args(["/C", command]);
        process
    };
    let clean = |text: &str| text.replace('\0', "");
    process
        .env("SQLN_WATCH_CONNECTION", clean(connection))
        .env("SQLN_WATCH_ROWS", round.rows.to_string())
        .env("SQLN_WATCH_VALUE", clean(&round.value()))
        .stdin(Stdio::null())
        .stdout(stderr_stdio());
    let mut child = match process.spawn() {
        Ok(child) => child,
        Err(error) => {
            super::report_error(&format!("The --exec command did not start: {error}."));
            return !stopped.load(Ordering::Relaxed);
        }
    };
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                if stopped.load(Ordering::Relaxed) {
                    return false;
                }
                if !status.success() {
                    super::report_error(&format!("The --exec command ended with {status}."));
                }
                return true;
            }
            Ok(None) => {
                if stopped.load(Ordering::Relaxed) {
                    stop_child(&mut child);
                    return false;
                }
                std::thread::sleep(SIGNAL_CHECK);
            }
            Err(error) => {
                super::report_error(&format!("The --exec command did not finish: {error}."));
                return !stopped.load(Ordering::Relaxed);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round(rows: u64, columns: &[&str], first: &[Option<&str>], hash: u64) -> Round {
        Round {
            columns: columns.iter().map(|name| (*name).to_owned()).collect(),
            rows,
            first: (rows > 0).then(|| first.iter().map(|cell| cell.map(str::to_owned)).collect()),
            hash,
        }
    }

    #[test]
    fn the_fixed_conditions_ignore_case_and_spaces() {
        assert_eq!(Condition::parse("rows>0"), Ok(Condition::Rows));
        assert_eq!(Condition::parse(" ROWS = 0 "), Ok(Condition::NoRows));
        assert_eq!(Condition::parse("Changed"), Ok(Condition::Changed));
    }

    #[test]
    fn a_comparison_names_a_column_an_operator_and_a_number() {
        for (text, op) in [
            ("lag > 5", Op::Gt),
            ("lag>=5", Op::Ge),
            ("lag<5", Op::Lt),
            ("lag <= 5", Op::Le),
            ("lag=5", Op::Eq),
            ("lag != 5", Op::Ne),
        ] {
            assert_eq!(
                Condition::parse(text),
                Ok(Condition::Compare {
                    column: "lag".into(),
                    op,
                    number: 5.0
                }),
                "{text}"
            );
        }
        assert_eq!(
            Condition::parse("queue depth > 2.5"),
            Ok(Condition::Compare {
                column: "queue depth".into(),
                op: Op::Gt,
                number: 2.5
            })
        );
    }

    #[test]
    fn a_wrong_condition_names_the_accepted_forms() {
        for text in [
            "",
            "rows",
            "lag",
            "> 5",
            "lag >",
            "lag > many",
            "lag ! 5",
            "lag > NaN",
        ] {
            assert_eq!(Condition::parse(text), Err(WHEN_USAGE.to_owned()), "{text}");
        }
    }

    #[test]
    fn the_rows_conditions_follow_the_row_count() {
        let some = round(2, &["n"], &[Some("1")], 1);
        let none = round(0, &["n"], &[], 0);
        assert_eq!(Condition::Rows.matches(&some, None), Ok(true));
        assert_eq!(Condition::Rows.matches(&none, None), Ok(false));
        assert_eq!(Condition::NoRows.matches(&none, None), Ok(true));
        assert_eq!(Condition::NoRows.matches(&some, None), Ok(false));
    }

    #[test]
    fn changed_needs_a_previous_round_with_other_rows() {
        let before = round(1, &["n"], &[Some("1")], 7);
        let same = round(1, &["n"], &[Some("1")], 7);
        let other = round(1, &["n"], &[Some("2")], 8);
        let more = round(2, &["n"], &[Some("1")], 7);
        assert_eq!(Condition::Changed.matches(&before, None), Ok(false));
        assert_eq!(Condition::Changed.matches(&same, Some(&before)), Ok(false));
        assert_eq!(Condition::Changed.matches(&other, Some(&before)), Ok(true));
        assert_eq!(Condition::Changed.matches(&more, Some(&before)), Ok(true));
    }

    #[test]
    fn a_comparison_reads_the_first_row() {
        let condition = Condition::parse("lag > 5").unwrap();
        let high = round(3, &["id", "lag"], &[Some("a"), Some("9")], 1);
        let low = round(3, &["id", "lag"], &[Some("a"), Some("2")], 1);
        let null = round(3, &["id", "lag"], &[Some("a"), None], 1);
        let empty = round(0, &["id", "lag"], &[], 0);
        assert_eq!(condition.matches(&high, None), Ok(true));
        assert_eq!(condition.matches(&low, None), Ok(false));
        assert_eq!(condition.matches(&null, None), Ok(false));
        assert_eq!(condition.matches(&empty, None), Ok(false));
    }

    #[test]
    fn a_comparison_refuses_a_missing_column_and_a_text_value() {
        let condition = Condition::parse("lag > 5").unwrap();
        let no_column = round(1, &["id"], &[Some("a")], 1);
        let text = round(1, &["lag"], &[Some("slow")], 1);
        let nan = round(1, &["lag"], &[Some("NaN")], 1);
        let inf = round(1, &["lag"], &[Some("inf")], 1);
        assert_eq!(
            condition.matches(&no_column, None),
            Err("The result has no column lag.".to_owned())
        );
        for invalid in [text, nan, inf] {
            assert_eq!(
                condition.matches(&invalid, None),
                Err("The value of column lag in the first row is not a number.".to_owned())
            );
        }
        let ne = Condition::parse("lag != 5").unwrap();
        assert!(
            ne.matches(&round(1, &["lag"], &[Some("NaN")], 1), None)
                .is_err()
        );
    }

    #[test]
    fn a_comparison_matches_columns_ignoring_ascii_case_with_exact_priority() {
        let condition = Condition::parse("N > 5").unwrap();
        let folded = round(1, &["n"], &[Some("9")], 1);
        assert_eq!(condition.matches(&folded, None), Ok(true));
        let both = round(1, &["n", "N"], &[Some("9"), Some("2")], 1);
        assert_eq!(condition.matches(&both, None), Ok(false));
    }

    #[test]
    fn single_refuses_transaction_session_and_continuous_statements() {
        for (sql, dialect) in [
            ("BEGIN", Dialect::Postgres),
            ("COMMIT", Dialect::Postgres),
            ("ROLLBACK", Dialect::Postgres),
            ("USE other", Dialect::MySql),
            ("SELECT 1", Dialect::Redis),
            ("SUBSCRIBE news", Dialect::Redis),
            ("TAIL orders", Dialect::Kafka),
        ] {
            assert!(single(sql, dialect).is_err(), "{dialect:?}: {sql}");
        }
        assert!(single("SELECT count(*) AS n FROM items", Dialect::Postgres).is_ok());
    }

    #[test]
    fn sleep_handles_intervals_that_overflow_instant() {
        let stopped = AtomicBool::new(true);
        assert!(!sleep_until(&stopped, Duration::from_secs(u64::MAX)));
    }
}
