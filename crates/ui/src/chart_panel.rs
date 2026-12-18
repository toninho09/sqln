//! The panel at the right of a chart that chooses its columns. Each change redraws the
//! chart under it; `Enter` keeps the change and `Esc` restores the chart from before.

use crate::chart::{Aggregate, BarOrder, Bucket, ChartKind, ChartSpec, ColumnKind, column_kinds};
use crate::chart_view::ChartView;
use crate::grid::ResultTable;

/// A row of the panel that takes the focus.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelRow {
    Kind,
    X,
    Values,
    Series,
    Aggregate,
    Bucket,
    Order,
    Apply,
    Cancel,
}

/// A key of the panel, after the keymap of the keyboard mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelKey {
    Up,
    Down,
    /// The previous choice, or the previous column of a list of columns.
    Left,
    /// The next choice, or the next column of a list of columns.
    Right,
    /// Marks or clears the column under the pointer of a list of columns.
    Mark,
    Apply,
    Cancel,
}

/// What a key did to the panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelStep {
    /// The focus or a pointer moved.
    Moved,
    /// The chart of the panel changed.
    Changed,
    Apply,
    Cancel,
}

/// The state of the panel: the chart that it changes and the chart from before.
pub struct ChartPanel {
    /// The type of each column of the result.
    pub kinds: Vec<ColumnKind>,
    /// The chart that the panel shows.
    pub draft: ChartSpec,
    pub focus: PanelRow,
    /// The column under the pointer of the Values row.
    pub value_column: usize,
    /// The column under the pointer of the Series row.
    pub series_column: usize,
    /// Why the draft does not make a chart.
    pub reason: Option<&'static str>,
    /// The chart on screen before the first preview, and the chosen columns before the
    /// panel opened. The outer `None` tells that no preview replaced the chart yet.
    before: Option<Option<ChartView>>,
    before_spec: Option<ChartSpec>,
}

impl ChartPanel {
    pub fn new(table: &ResultTable, draft: ChartSpec, before_spec: Option<ChartSpec>) -> Self {
        let value_column = draft.ys.first().copied().unwrap_or(0);
        let series_column = draft.series.first().copied().unwrap_or(0);
        Self {
            kinds: column_kinds(table),
            draft,
            focus: PanelRow::Kind,
            value_column,
            series_column,
            reason: None,
            before: None,
            before_spec,
        }
    }

    /// Keeps the chart on screen before the first preview replaces it.
    pub fn keep_before(&mut self, chart: Option<ChartView>) {
        self.before.get_or_insert(chart);
    }

    /// The chart and the chosen columns from before the panel opened. `current` is the
    /// chart on screen, and it stays when no preview replaced it.
    pub fn into_before(self, current: Option<ChartView>) -> (Option<ChartView>, Option<ChartSpec>) {
        (self.before.unwrap_or(current), self.before_spec)
    }

    /// The rows that the draft uses, from the top.
    pub fn rows(&self) -> Vec<PanelRow> {
        let kind = self.draft.kind;
        let mut rows = vec![PanelRow::Kind, PanelRow::X];
        if kind != ChartKind::Volume {
            rows.push(PanelRow::Values);
        }
        rows.push(PanelRow::Series);
        if kind != ChartKind::Volume {
            rows.push(PanelRow::Aggregate);
        }
        if self.draft.uses_bucket(&self.kinds) {
            rows.push(PanelRow::Bucket);
        }
        if kind == ChartKind::Bar {
            rows.push(PanelRow::Order);
        }
        rows.extend([PanelRow::Apply, PanelRow::Cancel]);
        rows
    }

    /// Checks the draft against the result. The error explains why it makes no chart.
    pub fn check(&self, table: &ResultTable) -> Result<(), &'static str> {
        self.draft
            .check(table)
            .and_then(|()| self.draft.check_kinds(&self.kinds))
    }

    /// Applies a key. The caller previews or applies the draft.
    pub fn on_key(&mut self, key: PanelKey) -> PanelStep {
        let rows = self.rows();
        let place = rows.iter().position(|row| *row == self.focus).unwrap_or(0);
        match key {
            PanelKey::Up => {
                self.focus = rows[place.saturating_sub(1)];
                PanelStep::Moved
            }
            PanelKey::Down => {
                self.focus = rows[(place + 1).min(rows.len() - 1)];
                PanelStep::Moved
            }
            PanelKey::Left => self.change(false),
            PanelKey::Right => self.change(true),
            PanelKey::Mark => self.mark(),
            PanelKey::Apply if self.focus == PanelRow::Cancel => PanelStep::Cancel,
            PanelKey::Apply => PanelStep::Apply,
            PanelKey::Cancel => PanelStep::Cancel,
        }
    }

    /// A click on a row: the focus goes to it, then a list of columns marks the column
    /// under its pointer, a choice takes its next value, and a button acts.
    pub fn on_click(&mut self, row: PanelRow) -> PanelStep {
        self.focus = row;
        match row {
            PanelRow::Values | PanelRow::Series => self.mark(),
            PanelRow::Apply => PanelStep::Apply,
            PanelRow::Cancel => PanelStep::Cancel,
            _ => self.change(true),
        }
    }

    fn change(&mut self, forward: bool) -> PanelStep {
        let count = self.kinds.len();
        match self.focus {
            PanelRow::Kind => {
                let kind = next(&ChartKind::ALL, self.draft.kind, forward);
                self.draft = self.draft.with_kind(kind, &self.kinds);
            }
            PanelRow::X => {
                let mut choices: Vec<Option<usize>> = (0..count).map(Some).collect();
                if self.draft.kind == ChartKind::Bar {
                    choices.insert(0, None);
                }
                self.draft.x = next(&choices, self.draft.x, forward);
            }
            PanelRow::Values => {
                self.value_column = step(self.value_column, count, forward);
                return PanelStep::Moved;
            }
            PanelRow::Series => {
                self.series_column = step(self.series_column, count, forward);
                return PanelStep::Moved;
            }
            PanelRow::Aggregate => {
                self.draft.aggregate = next(&Aggregate::ALL, self.draft.aggregate, forward);
            }
            PanelRow::Bucket => {
                self.draft.bucket = next(&Bucket::ALL, self.draft.bucket, forward);
            }
            PanelRow::Order => {
                self.draft.order = next(&BarOrder::ALL, self.draft.order, forward);
            }
            PanelRow::Apply => {
                self.focus = PanelRow::Cancel;
                return PanelStep::Moved;
            }
            PanelRow::Cancel => {
                self.focus = PanelRow::Apply;
                return PanelStep::Moved;
            }
        }
        PanelStep::Changed
    }

    fn mark(&mut self) -> PanelStep {
        let (list, column) = match self.focus {
            PanelRow::Values => (&mut self.draft.ys, self.value_column),
            PanelRow::Series => (&mut self.draft.series, self.series_column),
            _ => return PanelStep::Moved,
        };
        if column >= self.kinds.len() {
            return PanelStep::Moved;
        }
        match list.iter().position(|&at| at == column) {
            Some(place) => {
                list.remove(place);
            }
            None => list.push(column),
        }
        PanelStep::Changed
    }
}

/// The value after `current` in `choices`, or before it, in a loop.
fn next<T: Copy + PartialEq>(choices: &[T], current: T, forward: bool) -> T {
    let place = choices.iter().position(|choice| *choice == current);
    let count = choices.len();
    let index = match (place, forward) {
        (None, _) => 0,
        (Some(place), true) => (place + 1) % count,
        (Some(place), false) => (place + count - 1) % count,
    };
    choices[index]
}

/// The column after `column`, or before it, in a loop of `count` columns.
fn step(column: usize, count: usize, forward: bool) -> usize {
    if count == 0 {
        return 0;
    }
    if forward {
        (column + 1) % count
    } else {
        (column + count - 1) % count
    }
}
