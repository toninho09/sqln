use sqln_core::cycle::{next_choice, next_optional, step};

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
