//! The chart view of a console result: the switch between the grid and the chart, and
//! the list that chooses the chart columns.

use super::{App, Picker, PickerKind};
use crate::chart::{ChartKind, ChartSpec};
use crate::console::ResultTab;
use crate::input::Action;
use crate::ui::text;

/// A step of the list of the chart columns. The columns of the result must stay the same
/// between steps.
pub(super) struct Choice {
    columns: Vec<String>,
    step: Step,
}

enum Step {
    Kind,
    X(ChartKind),
    /// The kind, the X column, and the chosen value columns.
    Values(ChartKind, Option<usize>, Vec<usize>),
    /// The chart without its series, and the chosen series columns.
    Series(ChartSpec, Vec<usize>),
}

const KINDS: [ChartKind; 3] = [ChartKind::Line, ChartKind::Volume, ChartKind::Bar];

impl App {
    /// True when a range result of PromQL or LogQL opens as a chart. Without a store, the
    /// default applies.
    pub(super) fn chart_auto_open(&self) -> bool {
        self.config
            .persist
            .as_ref()
            .map_or(crate::store::config::DEFAULT_CHART_AUTO_OPEN, |persist| {
                persist.chart_auto_open
            })
    }

    /// The console result that the chart commands use.
    fn chart_result(&self) -> Option<&ResultTab> {
        if !self.console_on_screen() || self.console().showing_messages() {
            return None;
        }
        let console = self.console();
        console
            .results
            .get(console.active)
            .filter(|result| !result.plan && !result.diff && !result.table.columns.is_empty())
    }

    /// A click on the chart of the active result: a legend item selects its series, a bar
    /// or a column of the plot moves the cursor. Returns false without a chart on screen.
    pub(super) fn on_chart_press(&mut self, position: ratatui::layout::Position) -> bool {
        let area = self.view.layout.console.results;
        let Some(chart) = self
            .chart_result_mut()
            .and_then(|result| result.chart.as_mut())
        else {
            return false;
        };
        match crate::ui::chart::chart_hit(area, chart, position) {
            Some(crate::ui::chart::ChartHit::Series(index)) => chart.click_series(index),
            Some(crate::ui::chart::ChartHit::Bar(index)) => chart.click_bar(index),
            Some(crate::ui::chart::ChartHit::Point(x)) => chart.click_point(x),
            None => {}
        }
        true
    }

    /// The wheel over the chart moves its cursor one point: down and right go forward.
    /// Returns false without a chart on screen.
    pub(super) fn on_chart_wheel(&mut self, forward: bool) -> bool {
        let vim = self.vim();
        let Some(result) = self
            .chart_result_mut()
            .filter(|result| result.chart.is_some())
        else {
            return false;
        };
        let action = if forward {
            Action::GridRight
        } else {
            Action::GridLeft
        };
        result.on_action(action, false, vim);
        true
    }

    fn chart_result_mut(&mut self) -> Option<&mut ResultTab> {
        self.chart_result()?;
        let console = self.console_mut();
        console.results.get_mut(console.active)
    }

    pub(super) fn chart_available(&self, action: Action) -> bool {
        match action {
            Action::GridView => self.chart_result().is_some(),
            Action::ChartColumns => self
                .chart_result()
                .is_some_and(|result| result.edits.is_empty()),
            Action::ChartServerCount => self.server_count().is_some(),
            _ => false,
        }
    }

    /// The metric query that counts on the server the lines of the Loki log result on
    /// screen. It needs the chart of the count of lines; the label of its series groups
    /// the count.
    fn server_count(&self) -> Option<String> {
        let result = self.chart_result()?;
        let spec = result.chart.as_ref()?.spec.as_ref().ok()?;
        if spec.kind != ChartKind::Volume {
            return None;
        }
        let connection = self.console().connection?;
        let language = self.dialect_of(connection)?.language();
        if language != crate::sql::dialect::Language::Loki {
            return None;
        }
        let by = spec
            .series
            .first()
            .and_then(|column| result.table.columns.get(*column));
        sqln_lang::loki::volume_statement(&result.source.sql, by.map(String::as_str)).ok()
    }

    /// Runs the count of lines on the server. The answer opens as a chart in a new
    /// result tab, after the tabs of the console.
    fn run_server_count(&mut self) {
        let Some(statement) = self.server_count() else {
            return;
        };
        let console = self.console();
        let ordinal = console
            .results
            .iter()
            .map(|result| result.number)
            .max()
            .unwrap_or(0);
        let index = self.tabs.active;
        if self.run_expression(index, statement, ordinal) {
            self.console_mut().chart_number = Some(ordinal + 1);
        }
    }

    pub(super) fn chart_shown(&self) -> bool {
        self.chart_result()
            .is_some_and(|result| result.chart.is_some())
    }

    pub(super) fn open_chart_save(&mut self) {
        let Some(result) = self.chart_result() else {
            return;
        };
        let Some(chart) = result.chart.as_ref() else {
            return;
        };
        match chart.data() {
            None => {
                self.status = Some(text::CHART_READING.to_owned());
                return;
            }
            Some(Err(reason)) => {
                self.status = Some((*reason).to_owned());
                return;
            }
            Some(Ok(data)) if data.is_empty() => {
                self.status = Some(text::CHART_EMPTY.to_owned());
                return;
            }
            Some(Ok(_)) => {}
        }
        let name: String = self
            .console()
            .name
            .chars()
            .map(|c| {
                if matches!(c, '/' | '\\' | ':') || c.is_control() {
                    '-'
                } else {
                    c
                }
            })
            .collect();
        let id = self.console().id;
        self.modals.diagram_save = Some(super::modal::DiagramSave::chart(
            id,
            &format!("{name}-chart.svg"),
        ));
    }

    pub(super) fn chart_svg(
        &self,
        id: crate::exec::ConsoleId,
        scale: u32,
    ) -> Result<String, String> {
        let console = self
            .tabs
            .consoles
            .iter()
            .find(|console| console.id == id)
            .ok_or_else(|| text::CHART_UNAVAILABLE.to_owned())?;
        let result = console
            .results
            .get(console.active)
            .ok_or_else(|| text::CHART_UNAVAILABLE.to_owned())?;
        let chart = result
            .chart
            .as_ref()
            .ok_or_else(|| text::CHART_UNAVAILABLE.to_owned())?;
        let data = match chart.data() {
            Some(Ok(data)) => data,
            Some(Err(reason)) => return Err((*reason).to_owned()),
            None => return Err(text::CHART_READING.to_owned()),
        };
        crate::chart::svg::to_svg(data, &chart.hidden, scale).map_err(str::to_owned)
    }

    pub(super) fn perform_chart(&mut self, action: Action) {
        if !self.chart_available(action) {
            let reason = match action {
                Action::ChartServerCount => text::CHART_COUNT_UNAVAILABLE,
                _ => text::CHART_UNAVAILABLE,
            };
            self.status = Some(reason.into());
            return;
        }
        match action {
            Action::GridView => {
                if let Some(result) = self.chart_result_mut() {
                    result.toggle_chart();
                }
            }
            Action::ChartColumns => self.chart_picker(Step::Kind, 0),
            Action::ChartServerCount => self.run_server_count(),
            _ => {}
        }
    }

    fn chart_picker(&mut self, step: Step, cursor: usize) {
        let Some(result) = self.chart_result() else {
            return;
        };
        let columns = result.table.columns.clone();
        let current = result.chart_columns().unwrap_or_default();
        let names = || columns.iter().map(|name| crate::grid::printable(name));
        let checks = |chosen: &[usize]| {
            let mut items = vec![text::CHART_PICK_DONE.to_owned()];
            items.extend(names().enumerate().map(|(index, name)| {
                let mark = if chosen.contains(&index) { "x" } else { " " };
                format!("[{mark}] {}: {name}", index + 1)
            }));
            items
        };
        let (title, items, cursor) = match &step {
            Step::Kind => {
                let start = KINDS
                    .iter()
                    .position(|kind| *kind == current.kind)
                    .unwrap_or(0);
                let items = KINDS.iter().map(|kind| text::chart_kind(*kind).to_owned());
                (text::CHART_PICK_KIND, items.collect(), cursor.max(start))
            }
            Step::X(kind) => {
                let mut items: Vec<String> = names().collect();
                let mut start = current.x.unwrap_or(0);
                if *kind == ChartKind::Bar {
                    items.insert(0, text::CHART_PICK_ROWS.to_owned());
                    start = current.x.map_or(0, |x| x + 1);
                }
                (text::CHART_PICK_X, items, start)
            }
            Step::Values(_, _, chosen) => (text::CHART_PICK_VALUES, checks(chosen), cursor),
            Step::Series(_, chosen) => (text::CHART_PICK_SERIES, checks(chosen), cursor),
        };
        self.modals.picker = Some(Picker {
            kind: PickerKind::Chart(Choice { columns, step }),
            title: title.to_owned(),
            cursor: cursor.min(items.len().saturating_sub(1)),
            items,
            loading: false,
        });
    }

    pub(super) fn choose_chart(&mut self, choice: Choice, cursor: usize) {
        let Some(result) = self.chart_result() else {
            self.status = Some(text::CHART_UNAVAILABLE.into());
            return;
        };
        if result.table.columns != choice.columns {
            self.status = Some(text::CHART_STALE.into());
            return;
        }
        let current = result.chart_columns().unwrap_or_default();
        match choice.step {
            Step::Kind => {
                let kind = KINDS.get(cursor).copied().unwrap_or_default();
                self.chart_picker(Step::X(kind), 0);
            }
            Step::X(kind) => {
                let x = match kind {
                    ChartKind::Bar => cursor.checked_sub(1),
                    _ => Some(cursor),
                };
                if kind == ChartKind::Volume {
                    let spec = ChartSpec {
                        kind,
                        x,
                        ys: Vec::new(),
                        series: Vec::new(),
                    };
                    let series = current.series.clone();
                    self.chart_picker(Step::Series(spec, series), 0);
                    return;
                }
                let ys = current
                    .ys
                    .iter()
                    .copied()
                    .filter(|y| Some(*y) != x)
                    .collect();
                self.chart_picker(Step::Values(kind, x, ys), 0);
            }
            Step::Values(kind, x, chosen) if cursor > 0 => {
                let chosen = toggle(chosen, cursor - 1);
                self.chart_picker(Step::Values(kind, x, chosen), cursor);
            }
            Step::Values(kind, x, chosen) => {
                if chosen.is_empty() {
                    self.status = Some(text::CHART_PICK_NO_VALUE.into());
                    self.chart_picker(Step::Values(kind, x, chosen), 0);
                    return;
                }
                let spec = ChartSpec {
                    kind,
                    x,
                    ys: chosen,
                    series: Vec::new(),
                };
                let series = current
                    .series
                    .iter()
                    .copied()
                    .filter(|column| Some(*column) != x && !spec.ys.contains(column))
                    .collect();
                self.chart_picker(Step::Series(spec, series), 0);
            }
            Step::Series(spec, chosen) if cursor > 0 => {
                let chosen = toggle(chosen, cursor - 1);
                self.chart_picker(Step::Series(spec, chosen), cursor);
            }
            Step::Series(mut spec, chosen) => {
                spec.series = chosen;
                if let Some(result) = self.chart_result_mut() {
                    result.show_chart(spec);
                }
            }
        }
    }
}

/// Adds a column to the chosen ones, or removes it.
fn toggle(mut chosen: Vec<usize>, column: usize) -> Vec<usize> {
    if let Some(place) = chosen.iter().position(|&at| at == column) {
        chosen.remove(place);
    } else {
        chosen.push(column);
    }
    chosen
}
