//! The text of the column window of a table: one line for each column, with its type,
//! its key marks, and its comment.

use crate::catalog::{Columns, Relation};
use crate::grid::printable;
use crate::result::{ROW_GAP, ROW_NAME_WIDTH, RowWindow};
use crate::ui::kit::measure::fit;
use crate::ui::text;

/// The separator of the parts of a line.
const PART_GAP: &str = " · ";

/// Returns the column window of a relation whose columns are in the catalog, and the
/// line of `column`, from 0. `name` is the title name, such as `public.orders`.
pub fn column_window(
    name: &str,
    relation: &Relation,
    column: Option<&str>,
) -> Option<(RowWindow, usize)> {
    let Columns::Loaded(columns) = &relation.columns else {
        return None;
    };
    let names: Vec<(String, usize)> = columns
        .iter()
        .map(|name| fit(&printable(name), ROW_NAME_WIDTH))
        .collect();
    let width = names.iter().map(|(_, used)| *used).max().unwrap_or(0);
    let lines: Vec<String> = columns
        .iter()
        .zip(&names)
        .enumerate()
        .map(|(index, (column, (shown, used)))| {
            let mut parts = Vec::new();
            let note = relation.notes.get(index);
            if let Some(note) = note.filter(|note| !note.detail.is_empty()) {
                parts.push(printable(&note.detail));
            }
            if note.is_some_and(|note| note.primary) {
                parts.push(text::PEEK_MARK_KEY.to_owned());
            }
            for key in &relation.foreign_keys {
                if let Some(place) = key.columns.iter().position(|name| name == column) {
                    let target = format!(
                        "{}.{}({})",
                        key.target.schema,
                        key.target.relation,
                        key.target_columns.get(place).map_or("", String::as_str)
                    );
                    parts.push(text::peek_key(&printable(&target)));
                }
            }
            let comment = note.and_then(|note| note.comment.lines().next());
            if let Some(comment) = comment.filter(|comment| !comment.is_empty()) {
                parts.push(printable(comment));
            }
            if parts.is_empty() {
                return shown.clone();
            }
            let free = width - used;
            format!("{shown}{:free$}{ROW_GAP}{}", "", parts.join(PART_GAP))
        })
        .collect();
    let line = column
        .and_then(|column| {
            columns
                .iter()
                .position(|name| name.eq_ignore_ascii_case(column))
        })
        .unwrap_or(0);
    let window = RowWindow {
        title: text::peek_title(&printable(name)),
        footer: text::row_footer(lines.len()),
        text: lines.join("\n"),
        indent: width + ROW_GAP.len(),
    };
    Some((window, line))
}
