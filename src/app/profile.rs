//! The profile of the statements: the time of each run and the steps of each plan, kept
//! to tell the user that a statement became slower or that its plan changed.

use std::collections::HashMap;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use super::App;
use super::effects::Effect;
use crate::exec::{StatementKey, StatementStatus};
use crate::message::MessageLevel;
use crate::plan::PlanNode;
use crate::sql::{Dialect, fingerprint, is_secret};
use crate::store::history::STATEMENT_LIMIT;
use crate::store::profile::{self, Entry, Last, Step};
use crate::ui::text;

/// The run is slower when it takes this many times the last run, and at least
/// `SLOWER_MILLIS` more.
const SLOWER_TIMES: u64 = 3;
const SLOWER_TIMES_OVER: u64 = 2;
const SLOWER_MILLIS: u64 = 50;

/// The entries that wait for their write, and the last run of each statement.
#[derive(Default)]
pub(super) struct ProfileLog {
    pending: Vec<u8>,
    /// Read from the file when the first statement ends.
    last: Option<HashMap<(String, String), Last>>,
    /// True after a failed write, so the warning shows once.
    failed: bool,
}

/// How a run compares with the last one of the same statement.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Change {
    Slower { before: u64, now: u64 },
    Faster { before: u64, now: u64 },
    Same,
}

/// Compares a run with the last one: slower or faster means 1.5 times and 50 ms apart.
/// `before` or more, and at least `SLOWER_MILLIS` apart.
pub(super) fn compare_times(before: u64, now: u64) -> Change {
    // The products of `u64` values overflow, so the comparison runs on `u128`.
    let (before, now) = (u128::from(before), u128::from(now));
    let slower = now.saturating_sub(before) >= SLOWER_MILLIS.into()
        && now * u128::from(SLOWER_TIMES_OVER) >= before * u128::from(SLOWER_TIMES);
    let faster = before.saturating_sub(now) >= SLOWER_MILLIS.into()
        && before * u128::from(SLOWER_TIMES_OVER) >= now * u128::from(SLOWER_TIMES);
    let (before, now) = (before as u64, now as u64);
    match (slower, faster) {
        (true, _) => Change::Slower { before, now },
        (_, true) => Change::Faster { before, now },
        _ => Change::Same,
    }
}

/// Returns the first step that differs between two plans, as the new step.
pub(super) fn plan_change(before: &[Step], now: &[Step]) -> Option<String> {
    let place = before
        .iter()
        .zip(now)
        .position(|(old, new)| old != new)
        .or_else(|| (before.len() != now.len()).then(|| before.len().min(now.len())))?;
    let step = |steps: &[Step]| {
        steps.get(place).map_or_else(
            || "nothing".to_owned(),
            |step| match &step.object {
                Some(object) => format!("{} on {object}", step.name),
                None => step.name.clone(),
            },
        )
    };
    Some(format!("{} -> {}", step(before), step(now)))
}

fn steps_of(nodes: &[PlanNode]) -> Vec<Step> {
    nodes
        .iter()
        .map(|node| Step {
            depth: node.depth,
            name: node.name.clone(),
            object: node.object.clone(),
        })
        .collect()
}

impl ProfileLog {
    /// Writes the waiting lines. A failed write never stops a run.
    pub(super) fn write<E: std::fmt::Display>(
        &mut self,
        append: impl FnOnce(&[u8]) -> Result<(), E>,
    ) -> Option<Effect> {
        if self.pending.is_empty() {
            return None;
        }
        let lines = std::mem::take(&mut self.pending);
        let error = append(&lines).err()?;
        (!std::mem::replace(&mut self.failed, true))
            .then(|| Effect::Status(text::profile_failed(&error.to_string())))
    }
}

impl App {
    /// Notes the time of a statement that ended, and returns the note for the user when
    /// the statement became slower than its last run or when its plan changed. The
    /// caller shows the note after the console shows the end of the statement, so that
    /// the note stays under the result of that statement.
    pub(super) fn note_profile(
        &mut self,
        key: &StatementKey,
        status: &StatementStatus,
        elapsed: Duration,
    ) -> Option<(MessageLevel, String)> {
        if *status != StatementStatus::Success {
            return None;
        }
        let console = self
            .tabs
            .consoles
            .iter()
            .find(|item| item.id == key.console)?;
        let connection = console.connection.and_then(|id| self.connection(id));
        let sql = console.statement_at(key)?;
        if !self.history_is_open_to(connection) {
            return None;
        }
        let connection = connection?;
        let id = connection.key().map(|key| key.id.clone())?;
        let dialect: Dialect = connection.dialect;
        // A command line holds its values as bare words, which the fingerprint keeps.
        if dialect.is_command_line() || sql.len() > STATEMENT_LIMIT || is_secret(sql, dialect) {
            return None;
        }
        let print = fingerprint(sql, dialect);
        let explained = console.explain.is_some();
        let steps = explained
            .then(|| console.plan_nodes_at(key).map(steps_of))
            .flatten();
        if explained && steps.is_none() {
            return None;
        }
        let ms = u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX);
        let at = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |time| time.as_secs());
        let Some(persist) = &mut self.config.persist else {
            return None;
        };
        let log = &mut persist.profile;
        let last = log
            .last
            .get_or_insert_with(|| profile::load_last(&persist.store.global));
        let slot = last.entry((id.clone(), print.hash.clone())).or_default();
        let entry = Entry {
            at,
            connection: id,
            fingerprint: print.hash,
            text: print.text,
            ms,
            plan: steps.clone(),
        };
        let note = match (&steps, &slot.plan, &slot.run) {
            (Some(now), Some(before), _) => before
                .plan
                .as_deref()
                .and_then(|before| plan_change(before, now))
                .map(|change| (MessageLevel::Warning, text::plan_changed(&change))),
            (None, _, Some(before)) => match compare_times(before.ms, ms) {
                Change::Slower { before, now } => {
                    Some((MessageLevel::Warning, text::slower_than_last(before, now)))
                }
                Change::Faster { before, now } => {
                    Some((MessageLevel::Info, text::faster_than_last(before, now)))
                }
                Change::Same => None,
            },
            _ => None,
        };
        profile::push_line(&mut log.pending, &entry);
        if entry.plan.is_some() {
            slot.plan = Some(entry);
        } else {
            slot.run = Some(entry);
        }
        note
    }

    /// Writes the entries of this frame.
    pub(super) fn flush_profile(&mut self) {
        let Some(persist) = &mut self.config.persist else {
            return;
        };
        let effect = persist
            .profile
            .write(|lines| profile::append(&persist.store.global, lines));
        self.apply(effect);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(name: &str, object: Option<&str>) -> Step {
        Step {
            depth: 0,
            name: name.to_owned(),
            object: object.map(str::to_owned),
        }
    }

    #[test]
    fn a_run_is_slower_when_it_is_one_and_a_half_times_and_fifty_milliseconds_more() {
        assert_eq!(
            compare_times(100, 250),
            Change::Slower {
                before: 100,
                now: 250
            }
        );
        assert_eq!(
            compare_times(100, 140),
            Change::Same,
            "less than 50 ms more"
        );
        assert_eq!(
            compare_times(1000, 1200),
            Change::Same,
            "less than 1.5 times"
        );
        assert_eq!(
            compare_times(300, 100),
            Change::Faster {
                before: 300,
                now: 100
            }
        );
        assert_eq!(compare_times(0, 0), Change::Same);
    }

    #[test]
    fn a_changed_plan_names_the_first_step_that_differs() {
        let before = [step("Limit", None), step("Index Scan", Some("users"))];
        let now = [step("Limit", None), step("Seq Scan", Some("users"))];
        assert_eq!(
            plan_change(&before, &now).as_deref(),
            Some("Index Scan on users -> Seq Scan on users")
        );
        assert_eq!(plan_change(&before, &before), None);
        assert_eq!(
            plan_change(&before[..1], &before).as_deref(),
            Some("nothing -> Index Scan on users")
        );
    }
}
