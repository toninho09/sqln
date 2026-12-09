//! Moves in a list that goes around at the ends, such as the focus of a dialog.

/// Returns the index after `index` (or before it, when not `forward`) in a list of
/// `count` items. It goes around at the ends. An empty list gives 0.
pub fn step(index: usize, count: usize, forward: bool) -> usize {
    match count {
        0 => 0,
        _ if forward => (index + 1) % count,
        _ => (index % count + count - 1) % count,
    }
}

/// Returns the value after `value` in a list of choices. A value outside the list
/// counts as the first. The list must not be empty.
pub fn next_choice<T: Clone + PartialEq>(order: &[T], value: T, forward: bool) -> T {
    let index = order.iter().position(|item| *item == value).unwrap_or(0);
    order[step(index, order.len(), forward)].clone()
}

/// Returns the value after `value` in a list that starts with no value.
pub fn next_optional<T: Clone + PartialEq>(
    values: &[T],
    value: Option<T>,
    forward: bool,
) -> Option<T> {
    let mut order: Vec<Option<T>> = vec![None];
    order.extend(values.iter().cloned().map(Some));
    next_choice(&order, value, forward)
}

/// Returns the index after `index` (or before it, when not `forward`) in a list of
/// `count` items. It stops at the ends. An empty list gives 0.
pub fn clamp_step(index: usize, count: usize, forward: bool) -> usize {
    if forward {
        (index + 1).min(count.saturating_sub(1))
    } else {
        index.saturating_sub(1)
    }
}

/// Returns the focus stops of a dialog: the `lead` stops, such as the sidebar, then the
/// fields, then the two buttons.
pub fn dialog_stops<F>(
    lead: impl IntoIterator<Item = F>,
    fields: impl IntoIterator<Item = F>,
    buttons: [F; 2],
) -> Vec<F> {
    lead.into_iter().chain(fields).chain(buttons).collect()
}
