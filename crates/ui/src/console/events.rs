//! The execution events of a console: rows, columns, statement ends, and the end of a run.

use super::*;

impl Console {
    pub(super) fn is_current(&self, execution: ExecutionId) -> bool {
        self.execution == Some(execution)
    }

    pub(super) fn set_mark_state(&mut self, index: usize, state: MarkState) {
        if !self.keep_marks {
            self.editor.set_mark_state(index, state);
        }
    }

    pub fn on_event(&mut self, event: ExecEvent, budget: &Budget) -> Option<Signal> {
        match event {
            ExecEvent::Queued { .. } => {}
            ExecEvent::Started { execution, .. }
                if self.is_current(execution) && self.phase == Phase::Waiting =>
            {
                self.phase = Phase::Running;
            }
            ExecEvent::StatementStarted { key } if self.is_current(key.execution) => {
                self.message_key = Some(key);
                self.transaction_before = self.transaction;
                self.set_mark_state(key.index, MarkState::Running);
            }
            ExecEvent::Sink(SinkEvent::Columns {
                key,
                columns,
                types,
                live,
                progress,
                chart,
                masked,
            }) if self.is_current(key.execution) => {
                self.on_columns(key, columns, live, progress.map(ReadMeter::new), budget);
                let auto = self.chart_auto_open;
                let wanted = self.chart_number;
                let mut forced = false;
                let kept = self.filling.and_then(|place| self.take_kept_chart(place));
                if let Some(result) = self.filling_mut() {
                    result.column_types = types;
                    result.masked = masked;
                    forced = wanted == Some(result.number);
                    let opens = chart.as_ref().is_some_and(ChartHint::opens_chart);
                    result.chart_hint = chart;
                    // A new run of the same statement keeps the formats of the columns
                    // that stay, and the chart choices and the column layout when the
                    // columns are the same.
                    let kept = kept.and_then(|mut kept| {
                        result.refresh_print = kept.print.take();
                        kept.formats.keep_columns(&result.table.columns);
                        result.formats = std::mem::take(&mut kept.formats);
                        result.table.layout =
                            kept.layout.kept_for(&kept.columns, &result.table.columns);
                        (kept.columns == result.table.columns).then_some(kept)
                    });
                    let shown = match kept {
                        Some(kept) if !forced => {
                            result.chart_spec = kept.spec;
                            result.chart_hidden = kept.hidden;
                            kept.shown
                        }
                        _ => (auto || forced) && opens,
                    };
                    if shown {
                        result.toggle_chart();
                    }
                }
                // The count of the server opens as a chart once.
                if forced {
                    self.chart_number = None;
                }
            }
            ExecEvent::Sink(SinkEvent::Rows { key, rows, bytes }) => {
                self.on_rows(key, rows, bytes, budget)
            }
            ExecEvent::Sink(SinkEvent::ResultDone { key, rows, limit })
                if self.is_current(key.execution) =>
            {
                self.reading = false;
                if let Some(result) = self.filling_mut() {
                    let progress = result.progress.take().map(|meter| meter.snapshot());
                    result.read = progress;
                    result.summary = match (result.live, progress) {
                        (Some(_), None) => {
                            text::live_rows_done(result.table.rows.len(), result.dropped)
                        }
                        (Some(_), Some(progress)) => format!(
                            "{} {}",
                            text::live_rows_done(result.table.rows.len(), result.dropped),
                            // A continuous read always ends with a stop, so it gives no
                            // reason.
                            text::kafka_read_end(&ProgressSnapshot {
                                end: ReadEnd::None,
                                ..progress
                            })
                        ),
                        (None, None) => read_summary(rows, limit),
                        (None, Some(progress)) => {
                            let rows = match limit {
                                ReadLimit::None => text::rows_read_sentence(rows),
                                _ => read_summary(rows, limit),
                            };
                            format!("{rows} {}", text::kafka_read_end(&progress))
                        }
                    };
                    if result.masked > 0 {
                        result.summary = format!(
                            "{}{}{}",
                            result.summary,
                            text::SUMMARY_GAP,
                            text::hidden_columns(result.masked)
                        );
                    }
                    if let Some(bar) = &result.range {
                        let window = bar.summary();
                        if !window.is_empty() {
                            result.summary =
                                format!("{}{}{window}", result.summary, text::SUMMARY_GAP);
                        }
                    }
                    result.limit = limit;
                    if let Some(print) = result.refresh_print.take() {
                        result.refresh_marks = print.marks(&result.table);
                    }
                    // The list can hold room for twice its rows, and no more rows arrive.
                    result.table.rows.shrink_to_fit();
                }
                self.show_plan(limit, budget);
            }
            ExecEvent::Sink(SinkEvent::Notice { key, level, text })
                if self.is_current(key.execution) =>
            {
                self.message_key = Some(key);
                let message = text::statement_error(key.index, &text);
                self.push_message(level, message);
            }
            ExecEvent::LimitAdded { key, rows } if self.is_current(key.execution) => {
                self.message_key = Some(key);
                let message = text::statement_error(key.index, &text::limit_added(rows));
                self.push_message(MessageLevel::Info, message);
            }
            ExecEvent::ScanAdded { key, scan } if self.is_current(key.execution) => {
                self.message_key = Some(key);
                let message = text::statement_error(key.index, &text::scan_added(scan));
                self.push_message(MessageLevel::Info, message);
            }
            ExecEvent::StatementFinished {
                key,
                status,
                end,
                error_offset,
                fix,
                elapsed: _,
            } if self.is_current(key.execution) => {
                self.message_key = Some(key);
                self.on_statement_finished(key.index, status, end, budget);
                // The hint is the next line of the error, in the same entry of Messages.
                if let Some(fix) = fix {
                    self.push_message(MessageLevel::Info, fix.hint());
                }
                if let Some(offset) = error_offset
                    && !self.keep_marks
                {
                    let prefix = self.explain.map_or(0, |explain| explain.prefix_len());
                    self.editor
                        .set_error_offset(key.index, offset.saturating_sub(prefix));
                }
            }
            ExecEvent::ConfirmClose { execution, .. } if self.is_current(execution) => {
                return Some(Signal::ConfirmClose);
            }
            ExecEvent::ExecutionFinished {
                execution,
                end,
                message,
                fix,
                ..
            } if self.is_current(execution) => {
                self.message_key = None;
                let message = message.map(|message| Failure::new(message, fix).two_lines());
                return Some(self.on_execution_finished(end, message, budget));
            }
            ExecEvent::TransactionChanged { state, .. } => {
                self.set_transaction(state);
                return Some(Signal::TransactionChanged);
            }
            ExecEvent::RowLimitPassed { rows, limit, .. } => {
                return Some(Signal::RowLimitPassed { rows, limit });
            }
            ExecEvent::TransactionFailed { message, state, .. } => {
                self.set_transaction(state);
                self.message_key = None;
                self.push_message(MessageLevel::Error, text::transaction_failed(&message));
                self.active = self.results.len();
                return Some(Signal::TransactionFailed(message));
            }
            _ => {}
        }
        None
    }

    /// Shows the rows of a plan as a tree. The text of the database stays after a read
    /// that stopped at a limit, a text that SQLN cannot read, or a full budget.
    pub(super) fn show_plan(&mut self, limit: ReadLimit, budget: &Budget) {
        let Some(explain) = self.explain else {
            return;
        };
        let Some(result) = self.filling_mut() else {
            return;
        };
        let view = plan_view(explain.dialect, &result.table).filter(|_| limit == ReadLimit::None);
        if !view.is_some_and(|view| result.show_plan(view, budget)) {
            self.push_message(MessageLevel::Warning, text::PLAN_UNREADABLE.to_owned());
        }
    }

    pub(super) fn on_rows(
        &mut self,
        key: StatementKey,
        rows: Vec<Row>,
        bytes: usize,
        budget: &Budget,
    ) {
        // An old execution has no grid, so its data leaves the budget.
        let current = self.execution == Some(key.execution);
        match self.filling_mut() {
            Some(result) if current => match result.live {
                Some(cap) => result.append_live(rows, cap, budget),
                None => result.table.append(rows, bytes),
            },
            // A live batch reserves its rows in the grid, not in the sink. A console
            // accepts one execution at a time, so this branch holds no live batch.
            _ => budget.release(bytes),
        }
    }

    /// Makes the tab of a new grid. The first grid of a statement replaces the tabs that
    /// an earlier run of the same statement number left.
    pub(super) fn on_columns(
        &mut self,
        key: StatementKey,
        columns: Vec<String>,
        live: Option<usize>,
        progress: Option<ReadMeter>,
        budget: &Budget,
    ) {
        self.reading = true;
        let number = self.ordinals.get(key.index).copied().unwrap_or(key.index) + 1;
        let explained = self.explain.is_some();
        let made = self.grids.get(key.index).copied().unwrap_or(0);
        if made == 0 {
            self.remove_group(number, explained, budget);
        }
        if let Some(count) = self.grids.get_mut(key.index) {
            *count += 1;
        }
        let mut result = ResultTab::new(number, columns);
        result.part = made + 1;
        result.explained = explained;
        result.statement = key.index;
        result.source = ResultSource {
            sql: self.statements.get(key.index).cloned().unwrap_or_default(),
            schema: self.ran_schema.clone(),
            parameters: self.ran_parameters.clone(),
            alone: self.statements.len() == 1,
        };
        if let Some(run) = self.sort_run.take_if(|run| run.sql == result.source.sql) {
            result.set_sort(run.sort);
            result.sort_base = Some(run.base);
        }
        result.live = live;
        result.progress = progress;
        result.range = self.range_bar(&result.source.sql);
        result.show_progress();
        let place = result.place();
        let first = self.last_made.is_none();
        let index = self.insert_result(result);
        // The first grid of a run comes on screen, as the grid of a new run did before.
        if first {
            self.active = index;
        }
        self.filling = Some(place);
        self.last_made = Some(place);
    }

    pub(super) fn on_statement_finished(
        &mut self,
        index: usize,
        status: StatementStatus,
        end: Option<StatementEnd>,
        budget: &Budget,
    ) {
        self.reading = false;
        self.filling = None;
        // A statement that ran and gave no grid leaves no tab of an earlier run, because
        // that tab would no longer describe this statement.
        let ran = status != StatementStatus::NotExecuted;
        if ran && self.grids.get(index) == Some(&0) {
            let number = self.ordinals.get(index).copied().unwrap_or(index) + 1;
            self.remove_group(number, self.explain.is_some(), budget);
        }
        match status {
            StatementStatus::Success => self.on_statement_success(index, end.unwrap_or_default()),
            StatementStatus::Error(message) => {
                self.set_mark_state(index, MarkState::Error);
                self.push_statement_message(
                    MessageLevel::Error,
                    text::statement_error(index, &message),
                    CommandState::Failed,
                );
            }
            StatementStatus::NotExecuted => {
                self.set_mark_state(index, MarkState::NotExecuted);
                self.first_not_executed.get_or_insert(index);
            }
            StatementStatus::Stopped => {
                self.stop_reported = true;
                self.set_mark_state(index, MarkState::Stopped);
                self.push_statement_message(
                    MessageLevel::Info,
                    text::statement_stopped(index),
                    CommandState::Stopped,
                );
            }
            StatementStatus::Timeout => {
                self.set_mark_state(index, MarkState::Timeout);
                self.push_statement_message(
                    MessageLevel::Error,
                    text::statement_timeout(index),
                    CommandState::TimedOut,
                );
            }
            StatementStatus::Unknown => {
                self.set_mark_state(index, MarkState::Unknown);
                self.push_statement_message(
                    MessageLevel::Error,
                    text::statement_unknown(index),
                    CommandState::Unknown,
                );
            }
        }
        let word = first_word(self.statements.get(index).map_or("", String::as_str)).to_owned();
        let user_ended = ["COMMIT", "ROLLBACK", "END"]
            .iter()
            .any(|item| word.eq_ignore_ascii_case(item));
        let database_ended = self.transaction == TransactionState::None
            && self.transaction_before == TransactionState::Open;
        if database_ended && !user_ended {
            self.push_message(
                MessageLevel::Info,
                text::DATABASE_ENDED_TRANSACTION.to_owned(),
            );
        }
    }

    pub(super) fn on_statement_success(&mut self, index: usize, end: StatementEnd) {
        let state = if end.limit == ReadLimit::None {
            MarkState::Success
        } else {
            MarkState::Capped
        };
        self.set_mark_state(index, state);

        if end.has_columns {
            let summary = read_summary(end.rows, end.limit);
            self.push_statement_message(
                MessageLevel::Info,
                format!("Statement {}: {summary}", index + 1),
                CommandState::Completed,
            );
            return;
        }
        let mut message = match end.changed {
            Some(rows) => text::statement_changed(index, rows),
            None => text::statement_done(index),
        };
        if self.in_transaction() && end.changed.is_some() {
            message = format!("{message} {}", text::NOT_COMMITTED);
        }
        self.push_statement_message(MessageLevel::Info, message, CommandState::Completed);
    }

    pub(super) fn on_execution_finished(
        &mut self,
        end: ExecutionEnd,
        message: Option<String>,
        budget: &Budget,
    ) -> Signal {
        let _ = budget;
        // The run ended, so no more grid takes the order of a click on a header, and no
        // more tab takes the chart choices of an earlier run.
        self.sort_run = None;
        self.kept_charts.clear();
        let last = self.last_made.and_then(|place| self.index_of(place));
        if end == ExecutionEnd::Refused {
            // A refused execution started no statement. The console must not wait for
            // an end that already came, so its state returns to idle.
            if let Some(message) = message {
                self.push_message(MessageLevel::Error, message);
            }
            self.phase = Phase::Idle;
            self.execution = None;
            self.reading = false;
            self.run.wait();
            return Signal::ExecutionFinished {
                schema_changed: false,
            };
        }
        self.run.finish(end);
        // A stopped statement can report a success, so only the end of the execution
        // tells that the last result can miss rows.
        if let Some(result) = last.and_then(|index| self.results.get_mut(index)) {
            result.cut_short = end != ExecutionEnd::Completed;
        }
        if let Some(message) = message {
            self.push_message(MessageLevel::Error, message);
        }
        if end == ExecutionEnd::CanceledBeforeStart {
            self.push_message(MessageLevel::Info, text::CANCELED_BEFORE_START.to_owned());
        }
        // A stop can arrive between two statements, or a statement can end with success
        // after the stop request. **Messages** must still explain the end.
        // A stop is the normal end of a live result, so its grid stays on screen.
        let live_stopped = end == ExecutionEnd::Stopped
            && last
                .and_then(|index| self.results.get(index))
                .is_some_and(|result| result.live.is_some());
        if live_stopped {
            self.push_message(MessageLevel::Info, text::LIVE_STOPPED.to_owned());
        } else if end == ExecutionEnd::Stopped && !self.stop_reported {
            let message = self
                .first_not_executed
                .map_or_else(|| text::STOPPED_AFTER_LAST.to_owned(), text::stopped_before);
            self.push_message(MessageLevel::Info, message);
        }
        self.phase = Phase::Idle;
        self.execution = None;
        self.reading = false;
        self.filling = None;
        // A script that ends normally shows the last result of this run. Any other end,
        // or a run without a grid, shows **Messages**, because that tab explains the end.
        let shows_result = end == ExecutionEnd::Completed || live_stopped;
        self.active = match last {
            Some(index) if shows_result => index,
            _ => self.results.len(),
        };
        let schema_changed = self.statements.iter().any(|sql| {
            ["CREATE", "ALTER", "DROP"]
                .iter()
                .any(|word| first_word(sql).eq_ignore_ascii_case(word))
        });
        Signal::ExecutionFinished { schema_changed }
    }
}
