//! The exports in progress, and the owner of the temporary file of each export.

use super::{ExportRun, Work};
use crate::exec::ConsoleId;

/// Who decides the end of the temporary file of an export.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Owner {
    /// The tab: the rows go to the file. A close of the tab, or the end of the
    /// application, removes the file.
    Tab,
    /// The question about the file: only its answer keeps or removes the file. A close
    /// of the tab keeps it, and a quit waits for the answer.
    Question,
}

impl ExportRun {
    fn owner(&self) -> Owner {
        match self.work {
            Work::Asking => Owner::Question,
            Work::Reading(_) | Work::Writing { .. } => Owner::Tab,
        }
    }
}

/// The exports in progress, with at most one for each tab.
#[derive(Default)]
pub(in crate::app) struct Exports(Vec<ExportRun>);

impl Exports {
    /// Adds an export that writes the rows of its tab.
    pub(super) fn start(&mut self, run: ExportRun) {
        debug_assert!(run.owner() == Owner::Tab);
        self.0.push(run);
    }

    /// Gives the file to the question about it.
    pub(super) fn ask(&mut self, mut run: ExportRun) {
        run.work = Work::Asking;
        self.0.push(run);
    }

    /// Takes the export of the tab whose question the user answered.
    pub(super) fn take_answered(&mut self, id: ConsoleId) -> Option<ExportRun> {
        let index = self.position(|run| run.console == id && run.owner() == Owner::Question)?;
        Some(self.0.remove(index))
    }

    /// Returns the export that writes the rows of this tab now.
    pub(super) fn running(&self, id: ConsoleId) -> Option<&ExportRun> {
        self.0
            .iter()
            .find(|run| run.console == id && run.owner() == Owner::Tab)
    }

    /// Returns true when an export uses the results of this tab.
    pub(super) fn uses(&self, id: ConsoleId) -> bool {
        self.0.iter().any(|run| run.console == id)
    }

    /// Returns true while a question waits for its answer.
    pub(in crate::app) fn asks(&self) -> bool {
        self.0.iter().any(|run| run.owner() == Owner::Question)
    }

    /// Returns true when an export has rows of the grid to write.
    pub(super) fn has_writes(&self) -> bool {
        self.0
            .iter()
            .any(|run| matches!(run.work, Work::Writing { .. }))
    }

    pub(super) fn len(&self) -> usize {
        self.0.len()
    }

    pub(super) fn position(&self, matches: impl Fn(&ExportRun) -> bool) -> Option<usize> {
        self.0.iter().position(matches)
    }

    pub(super) fn run_mut(&mut self, index: usize) -> &mut ExportRun {
        &mut self.0[index]
    }

    pub(super) fn remove(&mut self, index: usize) -> ExportRun {
        self.0.remove(index)
    }

    /// A tab closes: the files that it owns go away. A file of a question stays.
    pub(in crate::app) fn end_tab(&mut self, id: ConsoleId) {
        self.0.retain(|run| {
            let ends = run.console == id && run.owner() == Owner::Tab;
            if ends {
                run.writer.discard();
            }
            !ends
        });
    }

    /// The application ends. The files of the tabs go away. A file of a question gets a
    /// free name beside its destination, because no one can answer after a signal or a
    /// closed terminal.
    pub(in crate::app) fn end_all(&mut self) {
        for run in self.0.drain(..) {
            match run.owner() {
                Owner::Tab => run.writer.discard(),
                Owner::Question => keep_unanswered(&run),
            }
        }
    }
}

/// Gives the file of an unanswered question the first free name of `<file>.partial`,
/// `<file>.partial-2`, and so on. It replaces no file.
fn keep_unanswered(run: &ExportRun) {
    let Some(name) = run.destination.file_name() else {
        return;
    };
    for number in 1..=99 {
        let mut free = name.to_owned();
        free.push(if number == 1 {
            ".partial".to_owned()
        } else {
            format!(".partial-{number}")
        });
        match run
            .writer
            .promote_new(&run.destination.with_file_name(free))
        {
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            _ => return,
        }
    }
}
