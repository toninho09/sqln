//! The file of a `COPY ... FROM STDIN`. The statement reads its rows from a file that the
//! user chooses before the run, because the connection is the channel of the data.

use std::path::PathBuf;

use super::App;
use super::run_sql::RunTarget;
use crate::browser::FileBrowser;
use crate::dialect::{Engine, features};
use crate::editor::RunPlan;
use crate::exec::ConsoleId;
use crate::sql::{CopyDirection, copy_stdio};
use crate::ui::text;

/// The state of the choice of the file.
#[derive(Default)]
pub(super) struct CopyFile {
    /// The run that waits for the file browser.
    choosing: Option<(ConsoleId, RunTarget)>,
    /// The file of the next run of a console. A run takes it once.
    chosen: Option<(ConsoleId, PathBuf)>,
}

impl CopyFile {
    /// Forgets the file of an earlier answer, so a new run asks again.
    pub(super) fn forget(&mut self) {
        self.chosen = None;
    }

    /// Takes the file that the console chose for this run.
    pub(super) fn take(&mut self, console: ConsoleId) -> Option<PathBuf> {
        match self.chosen.take() {
            Some((owner, path)) if owner == console => Some(path),
            _ => None,
        }
    }

    pub(super) fn cancel(&mut self) {
        self.choosing = None;
    }

    pub(super) fn is_choosing(&self) -> bool {
        self.choosing.is_some()
    }
}

impl App {
    /// Returns true when the run stops here: the plan has a `COPY ... FROM STDIN` that
    /// waits for the file, that the script cannot hold with other statements, or that the
    /// connection cannot run. The run calls it after its other checks, so a refusal never
    /// asks for a file.
    pub(super) fn copy_waits_for_file(
        &mut self,
        index: usize,
        plan: &RunPlan,
        target: RunTarget,
    ) -> bool {
        if !matches!(target, RunTarget::Statements(_)) {
            return false;
        }
        let console = &self.tabs.consoles[index];
        let dialect = console.editor.dialect();
        if features(dialect).engine() != Engine::Postgres {
            return false;
        }
        let copies = plan
            .statements
            .iter()
            .filter(|sql| {
                copy_stdio(sql, dialect).is_some_and(|copy| copy.direction == CopyDirection::In)
            })
            .count();
        if copies == 0 {
            return false;
        }
        // The session would refuse the rows, so the file stays unasked.
        if console
            .connection
            .is_some_and(|connection| self.is_read_only(connection))
        {
            self.status = Some(text::COPY_FILE_READ_ONLY.to_owned());
            return true;
        }
        if plan.statements.len() > 1 {
            self.status = Some(text::COPY_WITH_OTHERS.to_owned());
            return true;
        }
        let id = console.id;
        if self
            .pending
            .copy_file
            .chosen
            .as_ref()
            .is_some_and(|(owner, _)| *owner == id)
        {
            return false;
        }
        self.pending.copy_file.choosing = Some((id, target));
        self.modals.browser = Some(FileBrowser::new("", false, std::env::home_dir()));
        self.status = Some(text::COPY_FILE_TITLE.to_owned());
        true
    }

    /// The file browser chose the file: the run goes on.
    pub(super) fn copy_file_chosen(&mut self, path: PathBuf) {
        let Some((console, target)) = self.pending.copy_file.choosing.take() else {
            return;
        };
        let Some(index) = self.tabs.console_index(console) else {
            return;
        };
        self.pending.copy_file.chosen = Some((console, path));
        // The questions of the run came before the file, so the run goes on without them.
        self.run_confirmed(index, target);
    }
}
