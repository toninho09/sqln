//! The chart view of a result tab: the chosen columns, the build that reads the rows,
//! the cursor, and the hidden series.

use sqln_core::cycle::step;
use std::sync::Arc;
use std::time::Instant;

use crate::chart::{ChartBuild, ChartData, ChartHint, ChartSpec, time_text, value_label};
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
            self.selected = self.selected.min(count.saturating_sub(1));
            let points = self.selected_points();
            self.cursor = self
                .cursor
                .map(|cursor| cursor.min(points.saturating_sub(1)));
        }
    }

    fn series_count(&self) -> usize {
        match self.data() {
            Some(Ok(data)) if !data.bars.is_empty() => data.bars.len(),
            Some(Ok(data)) => data.series.len(),
            _ => 0,
        }
    }

    fn selected_points(&self) -> usize {
        match self.data() {
            Some(Ok(data)) if !data.bars.is_empty() => data.bars.len(),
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

    /// Handles a key of the grid region. Moves the cursor, selects a series, hides it,
    /// or copies the text under the cursor.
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
            Action::GridOpenValue | Action::GridToggleSelection if !self.bars() => {
                if let Some(hidden) = self.hidden.get_mut(self.selected) {
                    *hidden = !*hidden;
                }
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

    /// A click on the name of a series in the legend selects it.
    pub fn click_series(&mut self, index: usize) {
        if index < self.series_count() {
            self.select(index);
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
                data.bars.get(cursor).map(|bar| (cursor as f64, bar.value))
            }
            Ok(data) => data.series.get(self.selected)?.points.get(cursor).copied(),
            Err(_) => None,
        }
    }

    /// The text of the cursor: the series, the X, and the value.
    pub fn cursor_text(&self) -> Option<String> {
        let (x, value) = self.cursor_point()?;
        let Some(Ok(data)) = self.data() else {
            return None;
        };
        if let Some(bar) = data
            .bars
            .get(self.cursor?)
            .filter(|_| !data.bars.is_empty())
        {
            return Some(format!("{}  {}", bar.label, value_label(value)));
        }
        let name = data
            .series
            .get(self.selected)
            .map_or("", |series| series.name.as_str());
        let at = if data.time {
            time_text(x)
        } else {
            value_label(x)
        };
        Some(format!("{name}  {at}  {}", value_label(value)))
    }
}
