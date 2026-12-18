//! The input events, the execution events, and the steps of the main loop.

use std::time::{Duration, Instant};

use crossterm::event::{Event, KeyEventKind, MouseEventKind};

use super::tables::Screen;
use super::{App, IDLE_LIMIT, KEY_WAIT, RUN_FRAME, STATUS_TIME, WORK_SLICE};
use crate::compare_tab::CompareTab;
use crate::console::{Console, Focus};
use crate::diagram_tab::DiagramTab;
use crate::exec::{ConsoleId, ExecEvent, SinkEvent};
use crate::table::{TableFocus, TableTab};
use crate::ui::text;

impl App {
    pub fn on_event(&mut self, event: Event) {
        self.sync_command_history();
        if ends_status(&event) {
            self.clear_status();
        }
        self.keep_agent_focus();
        self.sync_ai();
        self.route_event(event);
        self.sync_ai();
        self.keep_agent_focus();
        self.sync_command_history();
        // The application keeps the message of the editor, so one clock serves both.
        if let Some(message) = self.console_mut().editor.take_status() {
            self.status = Some(message.to_owned());
        }
    }

    /// Keeps the focus of an agent tab without SQL on its results, because it shows no editor.
    pub(super) fn keep_agent_focus(&mut self) {
        let Some(console) = self.tabs.consoles.get(self.tabs.active) else {
            return;
        };
        if console.focus != Focus::Results && self.agent_tab_without_sql(console.id) {
            self.tabs.consoles[self.tabs.active].focus = Focus::Results;
        }
        self.see_agent_sql();
    }

    /// Returns true for an agent tab that holds no SQL for the user. It shows no editor.
    pub(super) fn agent_tab_without_sql(&self, console: ConsoleId) -> bool {
        self.agent.owns(console)
            && self
                .console_index(console)
                .is_some_and(|index| self.tabs.consoles[index].editor.is_blank())
    }

    /// Moves the clock of the screen. It returns true when a run or the age of an open
    /// transaction needs a new frame.
    pub(super) fn advance_clock(&mut self, now: Instant) -> bool {
        self.time.now = now;
        for console in &mut self.tabs.consoles {
            console.sample_progress(now);
        }
        for table in &mut self.tabs.tables {
            table.sample_progress(now);
        }
        let time = now.saturating_duration_since(self.time.started);
        let frame = usize::try_from(time.as_millis() / RUN_FRAME.as_millis()).unwrap_or(0);
        let changed = self.runs_something() && frame != self.time.run_frame;
        self.time.run_frame = frame;
        let minute = self
            .console()
            .transaction_age(now)
            .map(|age| age.as_secs() / 60);
        let aged = minute != self.time.transaction_minute;
        self.time.transaction_minute = minute;
        changed || aged
    }

    /// True when a run, an AI request, or an agent task shows a moving mark or a time.
    /// An agent task updates the time of its card, and the card appears after a delay.
    fn runs_something(&self) -> bool {
        self.ai.busy()
            || self.agent.active_tasks() != 0
            || self.tabs.consoles.iter().any(Console::is_busy)
            || self.tabs.tables.iter().any(TableTab::is_busy)
            || self.tabs.diagrams.iter().any(DiagramTab::is_busy)
            || self.tabs.compares.iter().any(CompareTab::is_busy)
            || self.tabs.transfers.iter().any(|tab| tab.is_busy())
    }

    pub(super) fn clear_status(&mut self) {
        self.status = None;
        self.view.notice.shown = None;
    }

    /// Starts the time of a new message, and removes a message at the end of its time.
    /// It returns true when a message goes.
    pub(super) fn expire_status(&mut self, now: Instant) -> bool {
        let Some(status) = &self.status else {
            self.view.notice.shown = None;
            return false;
        };
        match &self.view.notice.shown {
            Some((shown, since)) if shown == status => {
                let done = now.saturating_duration_since(*since) >= STATUS_TIME;
                if done {
                    self.clear_status();
                }
                done
            }
            _ => {
                self.view.notice.shown = Some((status.clone(), now));
                false
            }
        }
    }

    /// Returns true when a window blocks the screen and the background work. The
    /// connection form does not block them.
    pub(super) fn modal_is_open(&self) -> bool {
        self.ai.modal() || self.top_modal().is_some_and(|modal| modal.blocks)
    }

    pub(super) fn route_event(&mut self, event: Event) {
        // A background event can change the tab on screen before this input.
        self.note_visit();
        self.route_input(event);
        self.note_visit();
    }

    fn route_input(&mut self, event: Event) {
        // The AI prompts are under the question dialog and the password.
        if !self.top_modal().is_some_and(|modal| modal.over_ai) {
            if let Event::Paste(text) = &event
                && self.ai_paste(text)
            {
                return;
            }
            if let Event::Mouse(mouse) = &event
                && self.on_ai_mouse(*mouse)
            {
                return;
            }
        }
        match event {
            Event::Key(key) if key.kind != KeyEventKind::Release => self.on_key(key),
            Event::Paste(text) => match self.top_modal() {
                Some(modal) if modal.blocks || !self.modal_is_open() => {
                    self.on_modal_paste(modal, &text);
                }
                None if !self.modal_is_open() => self.on_paste(&text),
                _ => {}
            },
            Event::Mouse(mouse) => match self.top_modal() {
                Some(modal) if modal.blocks || !self.modal_is_open() => {
                    self.on_modal_mouse(modal, mouse);
                }
                None if !self.modal_is_open() => self.on_mouse(mouse),
                _ => {}
            },
            _ => {}
        }
    }

    pub(super) fn on_paste(&mut self, text: &str) {
        if self.workspace.navigator_focused {
            if self.workspace.navigator.filter_is_editing() {
                self.workspace
                    .navigator
                    .paste_in_filter(text, &self.workspace.connections);
            }
            return;
        }
        // A diagram has a text field only while it searches. The home screen has none.
        if let Some(tab) = self.diagram_mut() {
            if tab.is_searching() {
                tab.search_paste(text);
            }
            return;
        }
        if self.home() {
            return;
        }
        if let Some(tab) = self.compare_mut() {
            tab.result.paste_in_search(text);
            return;
        }
        if self.table().is_some() {
            let handled = self.table_mut().is_some_and(|tab| {
                if tab.focus == TableFocus::Grid {
                    tab.result.paste_in_search(text)
                } else {
                    tab.paste_in_field(text);
                    true
                }
            });
            if !handled
                && self
                    .table()
                    .is_some_and(|tab| tab.focus == TableFocus::Grid)
            {
                self.paste_grid(text);
            }
            return;
        }
        let console = self.console_mut();
        if console.focus == Focus::Parameters {
            console.parameters.paste(text);
            return;
        }
        if console.paste_in_range(text) || console.paste_in_search(text) {
            return;
        }
        if self.agent_tab_without_sql(self.console().id) {
            self.status = Some(text::AGENT_NO_EDITOR.into());
            return;
        }
        if self.review_paste() {
            return;
        }
        let console = self.console_mut();
        console.focus = Focus::Editor;
        console.editor.on_paste(text);
    }

    /// Returns true when the next step must not wait for a key.
    /// Returns true once after a long run ends. The main loop rings the bell, so a
    /// test reads the request and writes nothing to the terminal.
    pub fn take_bell(&mut self) -> bool {
        std::mem::take(&mut self.view.notice.bell)
    }

    pub fn has_work(&self) -> bool {
        let search = match (self.compare(), self.table()) {
            (Some(tab), _) => tab.result.search_has_work(),
            (None, Some(tab)) => tab.result.search_has_work(),
            (None, None) => self.console().search_has_work() || self.console().chart_has_work(),
        };
        search
            || self
                .modals
                .overlay
                .as_ref()
                .is_some_and(|overlay| overlay.contents.search_has_work())
            || self.exports_have_work()
            || self.background.analysis.is_some()
    }

    /// Returns the moment when the main loop must run again without a key or a wake.
    ///
    /// Events that arrive now can fill the bounded channel in less time, and a full channel
    /// stops the database, so flowing events and sliced work return `now`. Otherwise it is
    /// the first timer of the steps in `tick_at`. A timer that passed and still waits, such
    /// as an auto-refresh behind an open dialog, returns a short poll. Nothing waits longer
    /// than `IDLE_LIMIT`, so a missed wake only delays the screen.
    pub fn next_wakeup(&self, now: Instant) -> Instant {
        if self.runtime.events_flow || self.has_work() {
            return now;
        }
        let mut next = now + IDLE_LIMIT;
        let mut at = |moment: Instant| {
            let moment = if moment > now { moment } else { now + KEY_WAIT };
            next = next.min(moment);
        };
        if self.runs_something() {
            let frames = u32::try_from(self.time.run_frame.saturating_add(1)).unwrap_or(u32::MAX);
            at(self.time.started + RUN_FRAME.saturating_mul(frames));
        }
        if let Some(age) = self.console().transaction_age(now) {
            let minute = Duration::from_secs(60);
            let into = Duration::from_secs(age.as_secs() % 60)
                + Duration::from_nanos(u64::from(age.subsec_nanos()));
            at(now + (minute - into));
        }
        match (&self.status, &self.view.notice.shown) {
            (Some(status), Some((shown, since))) if shown == status => at(*since + STATUS_TIME),
            // The next step starts the time of a new message.
            (Some(_), _) => return now,
            _ => {}
        }
        if let Some(moment) = self.auto_refresh_due() {
            at(moment);
        }
        if self.console_on_screen() && self.runtime.manager.is_some() {
            let console = self.console();
            if let Some(moment) = console.editor.syntax_due() {
                at(moment);
            }
            let dialect = self.parameter_dialect();
            if let Some(moment) = console
                .parameters
                .scan_due(console.editor.revision(), dialect)
            {
                at(moment);
            }
        }
        for moment in self.file_moments(now) {
            at(moment);
        }
        if let Some(moment) = self.agent.next_task_card(now) {
            at(moment);
        }
        next
    }

    /// Reads waiting execution events and continues the row search.
    /// It returns true when the screen changed.
    pub fn drain_events(&mut self) -> bool {
        let ai_changed = self.poll_ai();
        let agent_changed = self.drain_agent();
        self.continue_agent_jobs();
        self.sync_command_history();
        let ticked = self.tick();
        let authorized = self.poll_auth();
        let probed = self.poll_probes()
            | self.poll_writes()
            | self.poll_installs()
            | self.poll_search()
            | self.poll_usages()
            | self.poll_cached_catalogs();
        let changed =
            self.has_work() || ticked || authorized || probed || agent_changed || ai_changed;
        if changed {
            let deadline = Instant::now() + WORK_SLICE;
            self.continue_overlay_search(Instant::now() + WORK_SLICE / 2);
            match self.tabs.screen {
                Screen::Compare(index) => {
                    self.tabs.compares[index].result.continue_search(deadline)
                }
                Screen::Transfer(index) => {
                    self.tabs.transfers[index].result.continue_search(deadline)
                }
                Screen::Table(index) => self.tabs.tables[index].result.continue_search(deadline),
                Screen::Console | Screen::Diagram(_) => {
                    let budget = self.runtime.budget.clone();
                    let console = self.console_mut();
                    console.continue_search(deadline);
                    console.continue_chart(&budget, deadline);
                }
            }
            self.continue_exports(deadline);
            self.continue_analysis(deadline);
        }
        // The number of frames must not grow with the events, because a frame has a cost.
        let deadline = Instant::now() + WORK_SLICE;
        self.runtime.events_flow = false;
        while let Some(event) = self
            .runtime
            .events
            .as_mut()
            .and_then(|events| events.try_recv().ok())
        {
            self.on_exec_event(event);
            self.runtime.events_flow = true;
            if Instant::now() >= deadline {
                break;
            }
        }
        self.poll_agent_jobs();
        self.flush_history();
        changed || self.runtime.events_flow
    }

    pub(super) fn on_exec_event(&mut self, event: ExecEvent) {
        self.note_agent_event(&event);
        match event {
            ExecEvent::AgentMetadata { job, result } => self.on_agent_metadata(&job, result),
            ExecEvent::CommandLog { target, event } => {
                if let Some(console) = self
                    .tabs
                    .consoles
                    .iter_mut()
                    .find(|console| console.messages.id == target)
                {
                    console.messages.on_event(event);
                }
            }
            ExecEvent::CatalogLoaded {
                connection,
                read,
                catalog,
            } => {
                self.on_catalog_loaded(connection, read, catalog);
            }
            ExecEvent::ColumnsLoaded {
                connection,
                relation,
                columns,
                notes,
                foreign_keys,
                referencing,
                comment,
            } => {
                let columns = columns.map(|columns| (columns, notes));
                let keys = (foreign_keys, referencing, comment);
                self.on_columns_loaded(connection, &relation, columns, keys);
            }
            ExecEvent::ConnectionTested { test, result } => self.on_connection_tested(test, result),
            ExecEvent::DialectRead { connection, result } => {
                self.on_dialect_read(connection, &result);
            }
            ExecEvent::Disconnected { connection, pool } => self.on_disconnected(connection, pool),
            ExecEvent::IdleClosed { connection } => self.on_idle_closed(connection),
            ExecEvent::PlainTlsOffered { connection, pool } => {
                self.on_plain_tls_offered(connection, pool);
            }
            ExecEvent::PasswordRefused { connection, pool } => {
                crate::log::event("password refused");
                self.on_password_refused(connection, pool);
            }
            ExecEvent::ExtensionMissing {
                connection,
                pool,
                extension,
                url,
                size,
            } => self.on_extension_missing(connection, pool, extension, url, size),
            ExecEvent::UrlCopyProgress {
                connection,
                pool,
                copy,
                bytes,
                total,
            } => self.on_url_copy_progress(connection, pool, copy, bytes, total),
            ExecEvent::UrlCopied {
                connection,
                pool,
                copy,
                result,
            } => {
                self.on_url_copied(connection, pool, copy, result);
            }
            event => {
                if let ExecEvent::ExecutionFinished { end, console, .. } = &event {
                    crate::log::event(&format!("execution finished: {end:?}"));
                    let connection = self.tabs.consoles.iter().find(|item| item.id == *console);
                    if let Some(connection) = connection.and_then(|item| item.connection) {
                        self.sync_dialect(connection);
                    }
                }
                self.on_console_event(event);
            }
        }
    }

    pub(super) fn on_console_event(&mut self, mut event: ExecEvent) {
        if self.on_edit_event(&mut event)
            || self.on_export_event(&event)
            || self.on_import_event(&mut event)
            || self.on_definition_event(&mut event)
            || self.on_remote_event(&mut event)
        {
            return;
        }
        let Some(id) = event.console() else { return };
        let budget = self.runtime.budget.clone();
        if let Some(tab) = self.tabs.transfers.iter_mut().find(|tab| tab.owns(id)) {
            tab.on_event(event, &budget);
            return;
        }
        if let Some(tab) = self.tabs.compares.iter_mut().find(|tab| tab.owns(id)) {
            tab.on_event(event, &budget);
            self.continue_compare(id);
            return;
        }
        if let Some(tab) = self.tabs.diagrams.iter_mut().find(|tab| tab.id == id) {
            tab.on_event(event, &budget);
            return;
        }
        if let Some(index) = self.tabs.tables.iter().position(|tab| tab.id == id) {
            let finished = matches!(event, ExecEvent::ExecutionFinished { .. });
            if finished {
                let auto = self.tabs.tables[index].auto_execution;
                self.on_auto_execution_end(&event, id, auto);
            }
            self.tabs.tables[index].on_event(event, &budget);
            if finished
                && !self.tabs.tables[index].is_busy()
                && let Some(restore) = self.tabs.tables[index].edit_restore.take()
                && let Some(view) = restore.view_in(&self.tabs.tables[index].result.table)
            {
                self.tabs.tables[index].result.view = view;
            }
            self.finish_session_signal(index);
            self.continue_wanted_import();
            return;
        }
        let profile = if let ExecEvent::StatementFinished {
            key,
            status,
            elapsed,
            ..
        } = &event
            && self
                .console_index(id)
                .is_none_or(|index| self.tabs.consoles[index].auto_execution != Some(key.execution))
        {
            self.note_statement(key, status);
            self.note_profile(key, status, *elapsed)
        } else {
            None
        };
        if let Some(index) = self.console_index(id) {
            let auto = self.tabs.consoles[index].auto_execution;
            if matches!(event, ExecEvent::ExecutionFinished { .. }) {
                self.on_auto_execution_end(&event, id, auto);
            }
        }
        let chart_auto_open = self.chart_auto_open();
        match self.console_by_id(id) {
            Some(console) => {
                console.chart_auto_open = chart_auto_open;
                if let Some(signal) = console.on_event(event, &budget) {
                    self.on_signal(id, signal);
                }
            }
            // A closed console has no grid, so its data leaves the budget.
            None => {
                if let ExecEvent::Sink(SinkEvent::Rows { bytes, .. }) = event {
                    budget.release(bytes);
                }
            }
        }
        // The note comes after the result of its statement, which the console just added.
        if let Some((level, message)) = profile
            && let Some(console) = self.console_by_id(id)
        {
            console.note_profile(level, message);
        }
    }
}

/// Returns true for an action of the user. A move of the pointer and the wheel are not
/// actions, because they only let the user look at the screen.
fn ends_status(event: &Event) -> bool {
    match event {
        Event::Key(key) => key.kind != KeyEventKind::Release,
        Event::Mouse(mouse) => matches!(mouse.kind, MouseEventKind::Down(_)),
        Event::Paste(_) => true,
        _ => false,
    }
}
