//! The row that a foreign key of a table row reaches, shown in the row window: key `P`.

use super::definition::Purpose;
use super::{App, Overlay, OverlayOpen};
use crate::catalog::RelationKind;
use crate::definition::Target;
use crate::exec::ConnectionId;
use crate::grid::Row;
use crate::result::ResultTab;
use crate::table::Follow;
use crate::table_sql::page_sql;
use crate::ui::text;
use crate::ui::wrap::WrappedText;

/// The key of a read of a referenced row. `Enter` in the window opens its table.
pub(super) struct PeekRead {
    connection: ConnectionId,
    follow: Follow,
}

impl App {
    /// Reads at most two rows of the target of a key in a temporary task of the pool.
    /// The second row only tells that the key reaches more than one row.
    pub(super) fn start_fk_peek(&mut self, connection: ConnectionId, follow: Follow) {
        let Some(dialect) = self.dialect_of(connection) else {
            return;
        };
        let sql = match page_sql(dialect, &follow.target, &follow.filter, "", 1, 0) {
            Ok(sql) => sql,
            Err(reason) => {
                self.status = Some(reason);
                return;
            }
        };
        let target = Target::relation(&follow.target, RelationKind::Table);
        let read = PeekRead { connection, follow };
        self.start_catalog_read(connection, target, vec![sql], Purpose::Peek(read));
    }

    /// Shows the first row of the read in the row window.
    pub(super) fn end_fk_peek(&mut self, peek: PeekRead, columns: Vec<String>, rows: Vec<Row>) {
        let more = rows.len() > 1;
        let Some(first) = rows.into_iter().next() else {
            self.status = Some(text::FK_PEEK_NONE.to_owned());
            return;
        };
        let mut result = ResultTab::new(0, columns);
        result.table.append(vec![first], 0);
        let Some(window) = result.row_window(0) else {
            return;
        };
        let footer = if more {
            text::fk_peek_more(result.table.columns.len())
        } else {
            window.footer
        };
        self.modals.overlay = Some(Overlay {
            _analysis_memory: None,
            _ai_memory: None,
            title: text::fk_peek_title(&peek.follow.label),
            contents: WrappedText::with_indent(window.text, window.indent),
            footer,
            scroll: 0,
            dragging: false,
            other: None,
            showing_json: false,
            row: None,
            edit: None,
            open: Some(OverlayOpen::Follow(peek.connection, peek.follow)),
        });
    }
}
