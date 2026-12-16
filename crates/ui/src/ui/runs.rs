//! The window of the recorded statement runs.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use super::kit::list::{ListPlace, ListWindow, draw_list_window};
use super::kit::style::{self, ListRow};
use super::text;
use super::theme::Theme;
use crate::runs::{RunRow, RunsWindow, StatementRow};

const WIDTH: u16 = 100;

fn row_style(selected: bool, theme: &Theme) -> ratatui::style::Style {
    style::list_row_style(
        if selected {
            ListRow::Selected
        } else {
            ListRow::Normal
        },
        theme,
    )
}

fn draw_statement(
    frame: &mut Frame,
    area: Rect,
    row: &StatementRow,
    selected: bool,
    theme: &Theme,
) {
    frame
        .buffer_mut()
        .set_style(area, row_style(selected, theme));
    let line = Line::from(vec![
        Span::raw(" "),
        Span::raw(row.line.as_str()),
        Span::raw(format!(
            "  [{} runs · last {} ms · best {} ms]",
            row.runs, row.last, row.best
        )),
    ]);
    frame.render_widget(Paragraph::new(line), area);
}

fn draw_run(frame: &mut Frame, area: Rect, row: &RunRow, selected: bool, theme: &Theme) {
    frame
        .buffer_mut()
        .set_style(area, row_style(selected, theme));
    let line = Line::from(vec![
        Span::raw(" "),
        Span::raw(format!("{:<9} ", row.age)),
        Span::raw(format!("{:>8} ms ", row.ms)),
        Span::raw(format!("{:<8} ", row.delta)),
        Span::raw(row.note.as_str()),
    ]);
    frame.render_widget(Paragraph::new(line), area);
}

pub fn draw_runs(frame: &mut Frame, window: &RunsWindow, theme: &Theme) -> ListPlace {
    let list_window = ListWindow {
        title: text::TITLE_STATEMENT_RUNS,
        empty: text::NO_RUNS_MATCH,
        width: WIDTH,
    };
    if let Some(list) = &window.runs {
        return draw_list_window(
            frame,
            &list_window,
            list,
            theme,
            |frame, area, row, selected| {
                draw_run(frame, area, row, selected, theme);
            },
        );
    }
    draw_list_window(
        frame,
        &list_window,
        &window.statements,
        theme,
        |frame, area, row, selected| {
            draw_statement(frame, area, row, selected, theme);
        },
    )
}
