//! The chart view of a result tab: the chosen columns, the build that reads the rows,
//! the cursor, and the hidden series.

use sqln_core::cycle::step;
use std::sync::Arc;
use std::time::Instant;

use crate::chart::{
    ChartBuild, ChartData, ChartHint, ChartSpec, NumberFormat, full_value, time_text,
};
use crate::grid::{Budget, ResultTable};
use crate::input::Action;

/// What a key did in the chart view.
#[derive(Debug, PartialEq)]
pub enum ChartAction {
    None,
    Copy(String),
}

/// The chart of a result tab.
#[derive(Debug)]
pub struct ChartView {
    /// The columns of the chart, or the reason that the result has no chart.
    pub spec: Result<ChartSpec, &'static str>,
    build: Option<ChartBuild>,
    /// The point of the selected series under the cursor. `None` shows no cursor.
    pub cursor: Option<usize>,
    /// The selected series, which the cursor follows.
    pub selected: usize,
    /// The series that the chart does not draw, by place in the data.
    pub hidden: Vec<bool>,
    /// The names of the series to hide when the build finishes. An earlier run of the
    /// same statement gives them, and a change of the hidden series clears them.
    hide_names: Vec<String>,
}

impl ChartView {
    /// Opens the chart of a table with the columns that the hint or the data suggest.
    pub fn new(table: &ResultTable, hint: Option<&ChartHint>) -> Self {
        Self::with_spec(table, ChartSpec::detect(table, hint))
    }

    /// Opens the chart of a table with chosen columns.
    pub fn with_spec(table: &ResultTable, spec: Result<ChartSpec, &'static str>) -> Self {
        let spec = spec.and_then(|spec| spec.check(table).map(|()| spec));
        let build = spec
            .as_ref()
            .ok()
            .map(|spec| ChartBuild::new(spec.clone(), table));
        Self {
            spec,
            build,
            cursor: None,
            selected: 0,
            hidden: Vec::new(),
            hide_names: Vec::new(),
        }
    }

    /// Hides the series with these names when the build finishes. A series with another
    /// name stays on the chart.
    pub fn hide_by_name(&mut self, names: Vec<String>) {
        self.hide_names = names;
    }

    /// The names of the hidden series. While the build reads, the names that it will hide.
    pub fn hidden_names(&self) -> Vec<String> {
        if self.data().is_some_and(|data| data.is_ok()) {
            self.series_names()
                .into_iter()
                .zip(&self.hidden)
                .filter(|(_, hidden)| **hidden)
                .map(|(name, _)| name)
                .collect()
        } else {
            self.hide_names.clone()
        }
    }

    /// The names of the series that the legend can hide: the series of the bars or of
    /// the lines.
    fn series_names(&self) -> Vec<String> {
        match self.data() {
            Some(Ok(data)) if !data.bars.is_empty() => data.bar_series.clone(),
            Some(Ok(data)) => data
                .series
                .iter()
                .map(|series| series.name.clone())
                .collect(),
            _ => Vec::new(),
        }
    }

    /// The finished data, the reason that the chart failed, or `None` while it reads.
    pub fn data(&self) -> Option<Result<&ChartData, &str>> {
        match (&self.spec, &self.build) {
            (Err(reason), _) => Some(Err(reason)),
            (Ok(_), Some(build)) => build.result(),
            (Ok(_), None) => None,
        }
    }

    /// True when the build has rows to read, or the rows changed since it read them.
    pub fn has_work(&self, table: &ResultTable) -> bool {
        self.build
            .as_ref()
            .is_some_and(|build| build.has_work() || build.is_stale(table))
    }

    /// Reads rows until the deadline. A change of the rows starts the build again, and
    /// the cursor and the hidden series stay when the series stay.
    pub fn step(&mut self, table: &ResultTable, budget: &Arc<Budget>, deadline: Instant) {
        let Some(build) = &mut self.build else {
            return;
        };
        if build.is_stale(table) && !build.has_work() {
            *build = ChartBuild::new(build.spec.clone(), table);
        }
        if build.step(table, budget, deadline) {
            let count = self.series_count();
            self.hidden.resize(count, false);
            if !self.hide_names.is_empty() {
                self.hidden = self
                    .series_names()
                    .iter()
                    .map(|name| self.hide_names.contains(name))
                    .collect();
            }
            self.selected = self.selected.min(count.saturating_sub(1));
            let points = self.selected_points();
            self.cursor = self
                .cursor
                .map(|cursor| cursor.min(points.saturating_sub(1)));
        }
    }

    /// The count of the series that the legend can hide: the series of the bars or of the
    /// lines.
    fn series_count(&self) -> usize {
        match self.data() {
            Some(Ok(data)) if !data.bars.is_empty() => data.bar_series.len(),
            Some(Ok(data)) => data.series.len(),
            _ => 0,
        }
    }

    /// The count of the hidden series.
    pub fn hidden_count(&self) -> usize {
        self.hidden.iter().filter(|hidden| **hidden).count()
    }

    /// The places of the bars of the series that the chart shows. The cursor of the bars
    /// counts in this list.
    pub fn shown_bars(&self) -> Vec<usize> {
        match self.data() {
            Some(Ok(data)) => data.shown_bars(&self.hidden),
            _ => Vec::new(),
        }
    }

    fn selected_points(&self) -> usize {
        match self.data() {
            Some(Ok(data)) if !data.bars.is_empty() => self.shown_bars().len(),
            Some(Ok(data)) => data
                .series
                .get(self.selected)
                .map_or(0, |series| series.points.len()),
            _ => 0,
        }
    }

    /// True when the data has bars instead of lines.
    fn bars(&self) -> bool {
        matches!(self.data(), Some(Ok(data)) if !data.bars.is_empty())
    }

    /// True when the data has bars of more than one series.
    fn grouped(&self) -> bool {
        matches!(self.data(), Some(Ok(data)) if data.bar_series.len() > 1)
    }

    /// Handles a key of the grid region. Moves the cursor, selects a series, hides it,
    /// or copies the text under the cursor. Up and Down select a series of lines or of
    /// grouped bars; the cursor of the bars stays on its bar.
    pub fn on_action(&mut self, action: Action) -> ChartAction {
        let points = self.selected_points();
        let count = self.series_count();
        if points == 0 && count == 0 {
            return ChartAction::None;
        }
        let last = points.saturating_sub(1);
        // The first move shows the cursor on the first point, or on the last for a move left.
        let move_by = |cursor: Option<usize>, by: isize| match cursor {
            Some(at) => Some(at.saturating_add_signed(by).min(last)),
            None if by < 0 => Some(last),
            None => Some(0),
        };
        match action {
            Action::GridLeft => self.cursor = move_by(self.cursor, -1),
            Action::GridRight => self.cursor = move_by(self.cursor, 1),
            Action::GridPageUp if self.bars() => self.cursor = move_by(self.cursor, -10),
            Action::GridPageDown if self.bars() => self.cursor = move_by(self.cursor, 10),
            Action::GridFirstColumn => self.cursor = Some(0),
            Action::GridLastColumn => self.cursor = Some(last),
            Action::GridUp | Action::GridPageUp if !self.bars() => {
                self.select(step(self.selected, count, false))
            }
            Action::GridDown | Action::GridPageDown if !self.bars() => {
                self.select(step(self.selected, count, true))
            }
            Action::GridUp if self.grouped() => {
                self.selected = step(self.selected, count, false);
            }
            Action::GridDown if self.grouped() => self.selected = step(self.selected, count, true),
            Action::GridOpenValue | Action::GridToggleSelection
                if !self.bars() || self.grouped() =>
            {
                self.toggle_hidden(self.selected);
            }
            Action::GridClearSelection => self.cursor = None,
            Action::GridCopy => {
                return self
                    .cursor_text()
                    .map_or(ChartAction::None, ChartAction::Copy);
            }
            _ => {}
        }
        ChartAction::None
    }

    /// A click on the name of a series in the legend selects a series of lines, and
    /// selects and hides or shows a series of bars.
    pub fn click_series(&mut self, index: usize) {
        if index >= self.series_count() {
            return;
        }
        if self.bars() {
            self.selected = index;
            self.toggle_hidden(index);
        } else {
            self.select(index);
        }
    }

    /// Shows all the hidden series. The cursor of the bars stays on its bar.
    pub fn show_all(&mut self) {
        let bar = self
            .cursor
            .and_then(|cursor| self.shown_bars().get(cursor).copied());
        self.hidden.fill(false);
        self.hide_names.clear();
        if self.bars() {
            self.cursor = bar;
        }
    }

    /// Hides a shown series, or shows a hidden one. The cursor of the bars stays on a
    /// shown bar.
    fn toggle_hidden(&mut self, index: usize) {
        let Some(hidden) = self.hidden.get_mut(index) else {
            return;
        };
        *hidden = !*hidden;
        self.hide_names.clear();
        if self.bars() {
            let shown = self.selected_points();
            self.cursor = self
                .cursor
                .filter(|_| shown > 0)
                .map(|cursor| cursor.min(shown - 1));
        }
    }

    /// A click on a bar puts the cursor on it.
    pub fn click_bar(&mut self, index: usize) {
        if index < self.selected_points() && self.bars() {
            self.cursor = Some(index);
        }
    }

    /// A click on the plot puts the cursor on the point of the selected series nearest
    /// to the X under the pointer.
    pub fn click_point(&mut self, x: f64) {
        if let Some(Ok(data)) = self.data()
            && let Some(series) = data.series.get(self.selected)
        {
            self.cursor = series
                .nearest(x)
                .and_then(|point| series.points.iter().position(|at| *at == point));
        }
    }

    /// Selects another series and keeps the cursor near the same X.
    fn select(&mut self, index: usize) {
        let x = self.cursor_point().map(|(x, _)| x);
        self.selected = index;
        if let (Some(x), Some(Ok(data))) = (x, self.data()) {
            let series = &data.series[index];
            self.cursor = series
                .nearest(x)
                .and_then(|point| series.points.iter().position(|at| *at == point));
        }
    }

    /// The point under the cursor in the selected series, or the bar under it.
    pub fn cursor_point(&self) -> Option<(f64, f64)> {
        let cursor = self.cursor?;
        match self.data()? {
            Ok(data) if !data.bars.is_empty() => {
                self.cursor_bar(data).map(|bar| (cursor as f64, bar.value))
            }
            Ok(data) => data.series.get(self.selected)?.points.get(cursor).copied(),
            Err(_) => None,
        }
    }

    /// The bar under the cursor.
    fn cursor_bar<'a>(&self, data: &'a ChartData) -> Option<&'a crate::chart::Bar> {
        let shown = data.shown_bars(&self.hidden);
        data.bars.get(*shown.get(self.cursor?)?)
    }

    /// The text that the copy of the cursor gives: the series, the X, and the value,
    /// with numbers without a group separator.
    pub fn cursor_text(&self) -> Option<String> {
        self.cursor_parts(NumberFormat::Plain)
            .map(|(name, at, value)| join(&[&name, &at, &value]))
    }

    /// The series, the X, and the value under the cursor, with numbers in `format`.
    fn cursor_parts(&self, format: NumberFormat) -> Option<(String, String, String)> {
        let (x, value) = self.cursor_point()?;
        let Some(Ok(data)) = self.data() else {
            return None;
        };
        let value = full_value(value, format);
        if let Some(bar) = self.cursor_bar(data) {
            let series = data.bar_series.get(bar.series).cloned().unwrap_or_default();
            return Some((bar.label.clone(), series, value));
        }
        let name = data
            .series
            .get(self.selected)
            .map_or_else(String::new, |series| series.name.clone());
        Some((name, x_text(data, x, format), value))
    }

    /// The footer of the cursor: the X, then the value of each visible series at the
    /// point nearest to it. A bar shows its label, its series, and its value.
    pub fn cursor_line(&self, format: NumberFormat) -> Option<String> {
        let Some(Ok(data)) = self.data() else {
            return None;
        };
        if !data.bars.is_empty() {
            return self
                .cursor_parts(format)
                .map(|(label, series, value)| join(&[&label, &series, &value]));
        }
        let (x, _) = self.cursor_point()?;
        let mut parts = vec![x_text(data, x, format)];
        for (index, series) in data.series.iter().enumerate() {
            if self.hidden.get(index).copied().unwrap_or(false) {
                continue;
            }
            if let Some((_, value)) = series.nearest(x) {
                parts.push(format!("■{} {}", index + 1, full_value(value, format)));
            }
        }
        Some(parts.join("  "))
    }
}

/// The text of an X value: a time, or a full number.
fn x_text(data: &ChartData, x: f64, format: NumberFormat) -> String {
    if data.time {
        time_text(x)
    } else {
        full_value(x, format)
    }
}

/// The parts of a cursor text that are not empty, two spaces apart.
fn join(parts: &[&str]) -> String {
    parts
        .iter()
        .filter(|part| !part.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join("  ")
}
