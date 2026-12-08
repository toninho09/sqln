//! The views of a console: the result tabs, the search, the range bar, the chart, and the grid keys.

use super::*;

impl Console {
    /// Returns true when the search of the active result has rows to read.
    pub fn search_has_work(&self) -> bool {
        self.results
            .get(self.active)
            .is_some_and(ResultTab::search_has_work)
    }

    /// Returns true when the chart of the active result has rows to read.
    pub fn chart_has_work(&self) -> bool {
        self.results
            .get(self.active)
            .is_some_and(ResultTab::chart_has_work)
    }

    /// Reads the rows of the chart of the active result until the deadline.
    pub fn continue_chart(&mut self, budget: &Arc<Budget>, deadline: Instant) {
        if let Some(result) = self.results.get_mut(self.active) {
            result.continue_chart(budget, deadline);
        }
    }

    /// Continues the search of the active result until the deadline.
    pub fn continue_search(&mut self, deadline: Instant) {
        if let Some(result) = self.results.get_mut(self.active) {
            result.continue_search(deadline);
        }
    }

    /// Writes pasted text in the search bar. It returns false without a bar.
    pub fn paste_in_search(&mut self, text: &str) -> bool {
        let focused = self.focus == Focus::Results;
        focused
            && self
                .results
                .get_mut(self.active)
                .is_some_and(|result| result.paste_in_search(text))
    }

    pub fn search_is_open(&self) -> bool {
        self.results
            .get(self.active)
            .is_some_and(|result| result.search.is_some())
    }

    /// Returns true when the active result shows its range bar.
    pub fn range_bar_shown(&self) -> bool {
        !self.showing_messages()
            && self
                .results
                .get(self.active)
                .is_some_and(|result| result.range.is_some())
    }

    /// Returns true when a field of the range bar of the active result has the focus.
    pub fn range_focused(&self) -> bool {
        self.focus == Focus::Results
            && self.range_bar_shown()
            && self
                .results
                .get(self.active)
                .is_some_and(ResultTab::range_focused)
    }

    /// Returns the range bar of a statement that made a result. Only a PromQL or a LogQL
    /// expression has one: the texts come from its clause, and an instant query starts
    /// with empty fields. A request has no bar, and a live query has none.
    pub(super) fn range_bar(&self, sql: &str) -> Option<RangeBar> {
        use sqln_rest_lang::elasticsearch::Statement;
        let dialect = self.editor.dialect();
        let (range, step, limit) = match dialect {
            crate::sql::Dialect::Prometheus => {
                let Statement::Sql(_) = sqln_rest_lang::prometheus::parse_statement(sql).ok()?
                else {
                    return None;
                };
                let (range, step) =
                    sqln_rest_lang::prometheus::clause_text(sql).unwrap_or_default();
                (range, step, None)
            }
            crate::sql::Dialect::Loki => {
                let Statement::Sql(_) = sqln_rest_lang::loki::parse_statement(sql).ok()? else {
                    return None;
                };
                if sqln_rest_lang::loki::is_continuous(sql) {
                    return None;
                }
                let (range, step, limit) =
                    sqln_rest_lang::loki::clause_text(sql).unwrap_or_default();
                (range, step, Some(limit))
            }
            _ => return None,
        };
        Some(RangeBar {
            range,
            step,
            limit,
            focus: RangeFocus::None,
            dialect,
        })
    }

    /// Applies a key to the range bar of the active result. `Some` holds the statement
    /// of a new read, or the reason that refuses it.
    pub fn on_range_key(&mut self, key: KeyEvent) -> Option<Result<String, String>> {
        self.results
            .get_mut(self.active)
            .and_then(|result| result.on_range_key(key))
    }

    /// Writes pasted text in the focused field of the range bar. It returns false
    /// without a focused field.
    pub fn paste_in_range(&mut self, text: &str) -> bool {
        self.range_focused()
            && self
                .results
                .get_mut(self.active)
                .is_some_and(|result| result.paste_in_range(text))
    }

    /// Applies an action of the grid region. `extend` moves the end of the selection.
    pub fn on_results_action(&mut self, action: Action, extend: bool) -> GridAction {
        match action {
            Action::GridPreviousResult => self.switch_tab(false),
            Action::GridNextResult => self.switch_tab(true),
            Action::GridFocusFilter | Action::GridFocusOrder if self.range_bar_shown() => {
                let step = action == Action::GridFocusOrder;
                if let Some(result) = self.results.get_mut(self.active) {
                    result.focus_range(step);
                }
            }
            _ if self.showing_messages() => self.on_messages_action(action),
            _ => return self.on_grid_action(action, extend),
        }
        GridAction::None
    }

    pub fn scroll_messages(&mut self, rows: isize) {
        self.messages.scroll_by(&mut self.messages_scroll, rows);
    }

    pub(super) fn on_messages_action(&mut self, action: Action) {
        match action {
            Action::GridUp => self.scroll_messages(-1),
            Action::GridDown => self.scroll_messages(1),
            _ => {}
        }
    }

    /// Applies a key to the search bar of the active result.
    pub fn on_search_key(&mut self, key: KeyEvent) {
        if let Some(result) = self.results.get_mut(self.active) {
            result.on_search_key(key);
        }
    }

    pub(super) fn on_grid_action(&mut self, action: Action, extend: bool) -> GridAction {
        let vim = self.editor.keyboard() == KeyboardMode::Vim;
        match self.results.get_mut(self.active) {
            Some(result) => result.on_action(action, extend, vim),
            None => GridAction::None,
        }
    }
}
