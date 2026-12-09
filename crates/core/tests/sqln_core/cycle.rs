use sqln_core::cycle::{clamp_step, dialog_stops, next_choice, next_optional, step};

#[test]
fn a_step_goes_around_at_both_ends() {
    assert_eq!(step(0, 3, true), 1);
    assert_eq!(step(2, 3, true), 0);
    assert_eq!(step(0, 3, false), 2);
    assert_eq!(step(1, 3, false), 0);
}

#[test]
fn a_step_in_an_empty_list_gives_the_first_place() {
    assert_eq!(step(0, 0, true), 0);
    assert_eq!(step(4, 0, false), 0);
}

#[test]
fn a_choice_outside_the_list_counts_as_the_first() {
    assert_eq!(next_choice(&['a', 'b', 'c'], 'z', true), 'b');
    assert_eq!(next_choice(&['a', 'b', 'c'], 'a', false), 'c');
}

#[test]
fn an_optional_choice_starts_with_no_value() {
    assert_eq!(next_optional(&[1, 2], None, true), Some(1));
    assert_eq!(next_optional(&[1, 2], Some(2), true), None);
    assert_eq!(next_optional(&[1, 2], None, false), Some(2));
}

#[test]
fn a_clamped_step_stops_at_both_ends() {
    assert_eq!(clamp_step(0, 3, true), 1);
    assert_eq!(clamp_step(2, 3, true), 2);
    assert_eq!(clamp_step(1, 3, false), 0);
    assert_eq!(clamp_step(0, 3, false), 0);
    assert_eq!(clamp_step(0, 0, true), 0);
}

#[test]
fn the_stops_of_a_dialog_end_with_its_buttons() {
    assert_eq!(
        dialog_stops(['s'], ['a', 'b'], ['o', 'c']),
        ['s', 'a', 'b', 'o', 'c']
    );
    assert_eq!(dialog_stops(['s'], [], ['o', 'c']), ['s', 'o', 'c']);
}
