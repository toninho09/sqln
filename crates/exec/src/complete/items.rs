//! The list of suggestions that the completions of the command languages share.

use std::ops::Range;

use super::{Completion, MAX_ITEMS, Suggestion, SuggestionKind};
use crate::catalog::RelationRef;

/// Suggestions that start with the typed word, without repeated ones.
pub(super) struct Items {
    typed: String,
    items: Vec<Suggestion>,
}

impl Items {
    pub(super) fn new(typed: &str) -> Self {
        Self {
            typed: typed.to_lowercase(),
            items: Vec::new(),
        }
    }

    pub(super) fn add(&mut self, label: &str, insert: String, kind: SuggestionKind) {
        self.push(label, insert, kind, None);
    }

    /// Adds a word as it is.
    pub(super) fn words(&mut self, words: &[&str]) {
        for word in words {
            self.add(word, (*word).to_owned(), SuggestionKind::Keyword);
        }
    }

    /// Adds calls, such as `find()`, with the cursor between the parentheses.
    pub(super) fn calls(&mut self, names: &[&str]) {
        for name in names {
            let insert = format!("{name}()");
            let cursor = insert.len() - 1;
            self.push(name, insert, SuggestionKind::Function, Some(cursor));
        }
    }

    /// The list stops at its limit, because the search of a repeated suggestion reads
    /// all of it.
    fn push(
        &mut self,
        label: &str,
        insert: String,
        kind: SuggestionKind,
        cursor_offset: Option<usize>,
    ) {
        if self.items.len() >= MAX_ITEMS
            || !label.to_lowercase().starts_with(&self.typed)
            || self
                .items
                .iter()
                .any(|item| item.label == label && item.insert == insert)
        {
            return;
        }
        self.items.push(Suggestion {
            label: label.to_owned(),
            insert,
            kind,
            detail: None,
            cursor_offset,
        });
    }

    pub(super) fn finish(self, replace: Range<usize>, missing: Vec<RelationRef>) -> Completion {
        Completion {
            items: self.items,
            replace,
            missing_columns: missing,
        }
    }
}
