//! The dialog, the picker, and the text overlays of the console view.

use super::*;

/// Draws a question. It returns the columns of each option and the row of the options.
pub fn draw_dialog(
    frame: &mut Frame,
    title: &str,
    body: &str,
    options: &[&str],
    focus: usize,
    theme: &Theme,
) -> (Vec<(u16, u16, usize)>, u16) {
    let area = frame.area();
    let width = fitted(area.width, MODAL_FREE_COLUMNS, 20, SHORT_MODAL_WIDTH_LIMIT);
    let inner_width = usize::from(width.saturating_sub(2)).max(1);
    let body_rows: usize = body
        .lines()
        .map(|line| line.width().div_ceil(inner_width).max(1))
        .sum();
    let box_area = centered(
        area,
        width,
        u16::try_from(body_rows).unwrap_or(10).saturating_add(4),
    );
    let inner = open_modal(frame, box_area, title, theme);

    let [message, buttons] =
        Layout::vertical([Constraint::Min(0), Constraint::Length(1)]).areas(inner);
    frame.render_widget(
        Paragraph::new(printable_lines(body)).wrap(Wrap { trim: false }),
        message,
    );

    let items: Vec<(usize, String, ButtonState)> = options
        .iter()
        .enumerate()
        .map(|(index, label)| {
            let state = if index == focus {
                ButtonState::Focused
            } else {
                ButtonState::Idle
            };
            (index, theme.button(label), state)
        })
        .collect();
    let targets = buttons::draw(frame, buttons, RowOptions::DIALOG, &items, theme)
        .into_iter()
        .map(|(index, rect)| (rect.x, rect.right(), index))
        .collect();
    (targets, buttons.y)
}

/// Draws the list that selects a schema or a database. It returns its area and the
/// index of its first row.
pub fn draw_picker(
    frame: &mut Frame,
    title: &str,
    items: &[&str],
    cursor: usize,
    loading: bool,
    theme: &Theme,
) -> (Rect, usize) {
    let screen = frame.area();
    let limit = list_rows(screen.height, PICKER_CHROME_ROWS, PICKER_ROWS);
    let rows = u16::try_from(items.len()).unwrap_or(limit).min(limit);
    let box_area = centered(
        screen,
        short_modal_width(screen.width, PICKER_WIDTH),
        rows + PICKER_CHROME_ROWS,
    );
    let inner = open_modal(frame, box_area, title, theme);
    let rows = inner.height.saturating_sub(1);
    let view = viewport(cursor, items.len(), rows);
    let rows_area = Rect {
        height: rows,
        ..inner
    };
    draw_rows(
        frame,
        rows_area,
        items.iter(),
        view,
        |frame, area, item, selected| {
            let style = style::list_row_style(
                if selected {
                    ListRow::Selected
                } else {
                    ListRow::Normal
                },
                theme,
            );
            frame.render_widget(Paragraph::new(Line::styled(printable(item), style)), area);
        },
    );
    if loading {
        let line = Line::styled(text::SCHEMA_LOADING, theme.hint);
        frame.render_widget(
            Paragraph::new(line),
            Rect {
                y: inner.y + u16::try_from(view.rows).unwrap_or(0),
                height: 1,
                ..inner
            },
        );
    }
    (inner, view.first)
}

/// Keeps the line breaks of a text and replaces the other control characters.
pub(super) fn printable_lines(text: &str) -> Text<'static> {
    Text::from(
        text.split('\n')
            .map(|line| Line::raw(printable(line)))
            .collect::<Vec<_>>(),
    )
}

/// Returns the box of a long-text overlay inside `area`.
pub fn overlay_area(area: Rect) -> Rect {
    centered(
        area,
        area.width
            .saturating_sub(MODAL_FREE_COLUMNS)
            .min(MODAL_WIDTH_LIMIT),
        area.height.saturating_sub(MODAL_FREE_ROWS),
    )
}

/// Returns the text area after the border and the optional search field.
pub fn overlay_text_area(area: Rect, search: bool) -> Rect {
    let mut inner = overlay_area(area).inner(ratatui::layout::Margin::new(1, 1));
    if search && inner.height > 0 {
        inner.y += 1;
        inner.height -= 1;
    }
    inner
}

/// Draws a long text. It returns the first row, because the end of the text limits it.
pub fn draw_overlay(
    frame: &mut Frame,
    title: &str,
    contents: &mut WrappedText,
    footer: &str,
    scroll: usize,
    theme: &Theme,
) -> usize {
    draw_overlay_styled(frame, title, contents, footer, scroll, theme, |_| {
        Style::new()
    })
}

/// Draws a long text. `style` takes the first characters of the line of each row.
pub fn draw_overlay_styled(
    frame: &mut Frame,
    title: &str,
    contents: &mut WrappedText,
    footer: &str,
    scroll: usize,
    theme: &Theme,
    style: impl Fn(&str) -> Style,
) -> usize {
    let area = frame.area();
    let box_area = overlay_area(area);
    frame.render_widget(Clear, box_area);
    let count = contents.selected_character_count();
    let footer = if count > 0 {
        format!("{} · {footer}", text::selected_characters(count))
    } else {
        footer.to_owned()
    };
    let block = float_block(printable(title).trim(), theme)
        .title_bottom(Line::from(printable(&footer)).alignment(Alignment::Right));
    let inner = overlay_text_area(area, contents.search().is_some());
    let border_inner = block.inner(box_area);
    frame.render_widget(block, box_area);
    if let Some(search) = contents.search() {
        use super::super::kit::input::{FieldMode, FieldText, line};
        let mut count = if search.input.text().is_empty() {
            String::new()
        } else {
            text::search_count(
                usize::from(!search.matches.is_empty()) + search.current,
                search.matches.len(),
                search.partial,
            )
        };
        if search.has_work() {
            count.push_str(" · searching");
        } else if search.partial {
            count.push_str(" · match limit");
        }
        let width = usize::from(border_inner.width)
            .saturating_sub(7 + unicode_width::UnicodeWidthStr::width(count.as_str()));
        let mut spans = vec![Span::raw("Find: ")];
        spans.extend(
            line(
                FieldText {
                    text: search.input.text(),
                    cursor: search.input.cursor(),
                    width,
                    focused: true,
                    mode: FieldMode::Text,
                },
                theme,
            )
            .spans,
        );
        spans.push(Span::styled(format!(" {count}"), theme.hint));
        frame.render_widget(
            Paragraph::new(Line::from(spans)),
            Rect {
                height: border_inner.height.min(1),
                ..border_inner
            },
        );
    }
    contents.set_width(usize::from(inner.width));
    let scroll = contents.last_row_at(scroll);
    let rows = (scroll..scroll + usize::from(inner.height))
        .map_while(|index| {
            let row = contents.row(index)?.to_owned();
            let selected = contents.row_selection(index);
            let indent = contents.row_indent(index);
            let row_style = style(&contents.line_head(index, 3));
            let json = contents.row_json_tokens(index);
            let matches = contents.row_search_ranges(index);
            let mut cuts = vec![0, row.len(), selected.start, selected.end];
            cuts.extend(
                json.iter()
                    .map(|(range, _)| range.start)
                    .chain(json.iter().map(|(range, _)| range.end)),
            );
            cuts.extend(
                matches
                    .iter()
                    .map(|(range, _)| range.start)
                    .chain(matches.iter().map(|(range, _)| range.end)),
            );
            cuts.sort_unstable();
            cuts.dedup();
            let mut spans = vec![Span::styled(format!("{:indent$}", ""), row_style)];
            for pair in cuts.windows(2) {
                let range = pair[0]..pair[1];
                let mut shown = row_style;
                if let Some((_, kind)) = json.iter().find(|(token, _)| token.contains(&range.start))
                {
                    shown = shown.patch(theme.json_token_style(*kind));
                }
                if let Some((_, current)) = matches
                    .iter()
                    .find(|(found, _)| found.contains(&range.start))
                {
                    shown = shown.patch(if *current {
                        theme.search_current
                    } else {
                        theme.search_match
                    });
                }
                if selected.contains(&range.start) {
                    shown = shown.patch(theme.selection);
                }
                spans.push(Span::styled(printable(&row[range]), shown));
            }
            Some(Line::from(spans))
        })
        .collect::<Vec<_>>();
    frame.render_widget(Paragraph::new(rows), inner);
    scroll
}
