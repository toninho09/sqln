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
