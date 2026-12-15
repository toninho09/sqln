//! The window of the recorded statement runs.

use std::collections::HashMap;
use std::time::{Duration, UNIX_EPOCH};

use crossterm::event::KeyEvent;

use super::App;
use super::profile::{Change, compare_times, plan_change};
use super::scripts::age;
use crate::grid::printable_start;
use crate::runs::{RunRow, RunsRequest, RunsWindow, StatementRow};
use crate::store::profile::{self, Entry, Step};
use crate::ui::text;

const LINE_WIDTH: usize = 1024;
const RUN_LIMIT: usize = 5000;

fn line_of(text: &str) -> String {
    let words = text.split_whitespace().collect::<Vec<_>>().join(" ");
    printable_start(&words, LINE_WIDTH)
}

impl App {
    pub(super) fn open_statement_runs(&mut self) {
        let connection = self.active_connection();
        if !self.console_on_screen() {
            return;
        }
        if let Some(reason) = self.history_refusal(connection) {
            self.status = Some(reason.to_owned());
            return;
        }
        let Some(id) = connection
            .and_then(|item| item.key())
            .map(|key| key.id.clone())
        else {
            return;
        };
        let Some(persist) = &self.config.persist else {
            return;
        };
        let entries = profile::load_runs(&persist.store.global, &id, RUN_LIMIT);
        if entries.is_empty() {
            self.status = Some(text::NO_RUNS.to_owned());
            return;
        }
        let mut groups: HashMap<String, Vec<Entry>> = HashMap::new();
        for entry in entries {
            groups
                .entry(entry.fingerprint.clone())
                .or_default()
                .push(entry);
        }
        let mut statements: Vec<(u64, StatementRow)> = groups
            .into_iter()
            .map(|(fingerprint, runs)| {
                let last = runs.last().map_or(0, |entry| entry.at);
                let newest = runs.last().map_or(0, |entry| entry.ms);
                let best = runs.iter().map(|entry| entry.ms).min().unwrap_or(0);
                (
                    last,
                    StatementRow {
                        key: fingerprint,
                        line: runs
                            .last()
                            .map_or_else(String::new, |entry| line_of(&entry.text)),
                        runs: runs.len(),
                        last: newest,
                        best,
                    },
                )
            })
            .collect();
        statements.sort_by_key(|entry| std::cmp::Reverse(entry.0));
        let rows = statements.into_iter().map(|(_, row)| row).collect();
        self.console_mut().editor.close_suggestions();
        self.modals.runs = Some(RunsWindow::new(rows));
    }

    pub(super) fn on_runs_key(&mut self, key: KeyEvent) {
        let request = {
            let Some(window) = &mut self.modals.runs else {
                return;
            };
            window.on_key(key)
        };
        self.on_runs_request(request);
    }

    pub(super) fn on_runs_request(&mut self, request: RunsRequest) {
        match request {
            RunsRequest::None | RunsRequest::Back => {}
            RunsRequest::Cancel => self.modals.runs = None,
            RunsRequest::Choose(index) => {
                let Some(window) = &self.modals.runs else {
                    return;
                };
                if window.runs.is_some() {
                    return;
                }
                let Some(row) = window.statements.row(index).cloned() else {
                    return;
                };
                let Some(id) = self
                    .active_connection()
                    .and_then(|item| item.key())
                    .map(|key| key.id.clone())
                else {
                    return;
                };
                let Some(persist) = &self.config.persist else {
                    return;
                };
                let entries = profile::load_runs(&persist.store.global, &id, RUN_LIMIT);
                let rows = run_rows(
                    &entries
                        .into_iter()
                        .filter(|entry| entry.fingerprint == row.key)
                        .collect::<Vec<_>>(),
                );
                if let Some(window) = &mut self.modals.runs {
                    window.show_runs(rows);
                }
            }
        }
    }
}

fn run_rows(entries: &[Entry]) -> Vec<RunRow> {
    let mut rows = Vec::with_capacity(entries.len());
    let mut previous_ms: Option<u64> = None;
    let mut previous_plan: Option<Vec<Step>> = None;
    for entry in entries {
        let delta = match previous_ms.map(|before| compare_times(before, entry.ms)) {
            Some(Change::Slower { .. }) => "slower".to_owned(),
            Some(Change::Faster { .. }) => "faster".to_owned(),
            _ => String::new(),
        };
        let note = if let Some(plan) = &entry.plan {
            let note = previous_plan
                .as_ref()
                .and_then(|before| plan_change(before, plan))
                .unwrap_or_default();
            previous_plan = Some(plan.clone());
            note
        } else {
            String::new()
        };
        previous_ms = Some(entry.ms);
        let time = UNIX_EPOCH + Duration::from_secs(entry.at);
        rows.push(RunRow {
            age: age(Some(time)),
            ms: entry.ms,
            delta,
            note,
        });
    }
    rows.reverse();
    rows
}
