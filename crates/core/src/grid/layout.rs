//! The order of the columns on the screen: hidden, moved, and frozen columns. The layout
//! changes only the view: the table keeps its columns in the order of the database.

/// The view order of the columns. A view position is an index in this order; a model
/// column is an index in the columns of the table.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ColumnLayout {
    /// The visible model columns in view order. `None` shows all the columns in the
    /// order of the table, so the common case costs nothing.
    order: Option<Vec<usize>>,
    /// The number of view positions at the left that stay when the grid scrolls.
    frozen: usize,
}

impl ColumnLayout {
    /// Returns true when the layout shows all the columns in the order of the table and
    /// freezes none.
    pub fn is_identity(&self) -> bool {
        self.order.is_none() && self.frozen == 0
    }

    /// Returns true when the view shows all the columns in the order of the table.
    pub fn is_plain_order(&self) -> bool {
        self.order.is_none()
    }

    /// Returns the number of visible columns of a table with `columns` columns.
    pub fn len(&self, columns: usize) -> usize {
        self.order.as_ref().map_or(columns, Vec::len)
    }

    /// Returns the number of hidden columns of a table with `columns` columns.
    pub fn hidden(&self, columns: usize) -> usize {
        columns.saturating_sub(self.len(columns))
    }

    /// Returns the number of frozen view positions.
    pub fn frozen(&self) -> usize {
        self.frozen
    }

    /// Returns the model column at a view position.
    pub fn model(&self, position: usize, columns: usize) -> Option<usize> {
        match &self.order {
            None => (position < columns).then_some(position),
            Some(order) => order.get(position).copied(),
        }
    }

    /// Returns the view position of a model column. A hidden column has none.
    pub fn position(&self, model: usize, columns: usize) -> Option<usize> {
        match &self.order {
            None => (model < columns).then_some(model),
            Some(order) => order.iter().position(|column| *column == model),
        }
    }

    /// Returns the visible model columns in view order.
    pub fn models(&self, columns: usize) -> Vec<usize> {
        self.order.clone().unwrap_or_else(|| (0..columns).collect())
    }

    fn order_mut(&mut self, columns: usize) -> &mut Vec<usize> {
        self.order.get_or_insert_with(|| (0..columns).collect())
    }

    /// Hides the column at a view position. The last visible column stays. It returns
    /// false when nothing changes.
    pub fn hide(&mut self, position: usize, columns: usize) -> bool {
        if position >= self.len(columns) || self.len(columns) <= 1 {
            return false;
        }
        self.order_mut(columns).remove(position);
        if position < self.frozen {
            self.frozen -= 1;
        }
        self.frozen = self.frozen.min(self.len(columns).saturating_sub(1));
        true
    }

    /// Shows all the columns again in the order of the table. The frozen count stays.
    pub fn show_all(&mut self) {
        self.order = None;
    }

    /// Moves the column at a view position one place to the left (`-1`) or to the right
    /// (`1`). It returns the new position, or `None` at an edge.
    pub fn move_by(&mut self, position: usize, step: isize, columns: usize) -> Option<usize> {
        let target = position.checked_add_signed(step)?;
        if position >= self.len(columns) || target >= self.len(columns) {
            return None;
        }
        self.order_mut(columns).swap(position, target);
        if self
            .order
            .as_ref()
            .is_some_and(|order| order.iter().copied().eq(0..columns))
        {
            self.order = None;
        }
        Some(target)
    }

    /// Freezes the columns up to a view position. The same position again stops the
    /// freeze. The last visible column does not freeze, so one column scrolls.
    pub fn toggle_freeze(&mut self, position: usize, columns: usize) -> bool {
        if self.frozen == position + 1 {
            self.frozen = 0;
            return true;
        }
        if position + 1 >= self.len(columns) {
            return false;
        }
        self.frozen = position + 1;
        true
    }

    /// Returns the layout for a new result of the same statement. The layout stays when
    /// the names of the columns are equal; other names start a new layout.
    pub fn kept_for(&self, old: &[String], new: &[String]) -> Self {
        if old == new {
            self.clone()
        } else {
            Self::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_maps_each_position_to_its_column() {
        let layout = ColumnLayout::default();
        assert!(layout.is_identity());
        assert_eq!(layout.model(2, 3), Some(2));
        assert_eq!(layout.model(3, 3), None);
        assert_eq!(layout.position(1, 3), Some(1));
    }

    #[test]
    fn hide_removes_a_position_and_keeps_the_last_column() {
        let mut layout = ColumnLayout::default();
        assert!(layout.hide(1, 3));
        assert_eq!(layout.models(3), vec![0, 2]);
        assert_eq!(layout.position(1, 3), None);
        assert_eq!(layout.hidden(3), 1);
        assert!(layout.hide(0, 3));
        assert!(!layout.hide(0, 3));
        assert_eq!(layout.models(3), vec![2]);
        layout.show_all();
        assert_eq!(layout.models(3), vec![0, 1, 2]);
    }

    #[test]
    fn move_swaps_neighbors_and_stops_at_the_edges() {
        let mut layout = ColumnLayout::default();
        assert_eq!(layout.move_by(0, -1, 3), None);
        assert_eq!(layout.move_by(0, 1, 3), Some(1));
        assert_eq!(layout.models(3), vec![1, 0, 2]);
        assert_eq!(layout.move_by(2, 1, 3), None);
        // The order of the table again is the plain order.
        assert_eq!(layout.move_by(1, -1, 3), Some(0));
        assert!(layout.is_plain_order());
    }

    #[test]
    fn freeze_toggles_and_keeps_one_column_to_scroll() {
        let mut layout = ColumnLayout::default();
        assert!(layout.toggle_freeze(0, 3));
        assert_eq!(layout.frozen(), 1);
        assert!(layout.toggle_freeze(0, 3));
        assert_eq!(layout.frozen(), 0);
        assert!(!layout.toggle_freeze(2, 3));
        assert!(layout.toggle_freeze(1, 3));
        // A hidden frozen column makes the frozen part shorter.
        assert!(layout.hide(0, 3));
        assert_eq!(layout.frozen(), 1);
    }

    #[test]
    fn a_new_result_keeps_the_layout_only_with_equal_names() {
        let mut layout = ColumnLayout::default();
        layout.hide(0, 2);
        let names = vec!["a".to_owned(), "b".to_owned()];
        assert_eq!(layout.kept_for(&names, &names), layout);
        let other = vec!["a".to_owned(), "c".to_owned()];
        assert!(layout.kept_for(&names, &other).is_identity());
    }
}
