// The words of a filter and their match.

use sqln_core::filter_list::{holds_words, words_of};

#[test]
fn a_word_matches_a_text_in_any_case_and_each_word_must_match() {
    let words = words_of("Order ITEM");
    assert_eq!(words, ["order", "item"]);
    assert!(holds_words(&["ORDER_ITEMS"], &words));
    assert!(holds_words(&["orders", "Item"], &words));
    assert!(!holds_words(&["orders"], &words));
    assert!(holds_words(&["Ação"], &words_of("AÇÃO")));
    assert!(holds_words(&["any"], &words_of("")));
}

#[test]
fn extending_a_list_keeps_the_filter_and_the_cursor() {
    use sqln_core::filter_list::FilterList;
    let mut list = FilterList::new(vec!["alpha".to_owned(), "beta".to_owned()], Clone::clone);
    list.move_by(1);
    list.extend(vec!["gamma".to_owned(), "alpine".to_owned()], Clone::clone);
    assert_eq!(list.shown().count(), 4);
    assert_eq!(list.cursor(), 1, "the cursor stays on its row");
    list.paste("al");
    let rows: Vec<&String> = list.shown().collect();
    assert_eq!(rows, ["alpha", "alpine"]);
    list.extend(vec!["algae".to_owned(), "other".to_owned()], Clone::clone);
    let rows: Vec<&String> = list.shown().collect();
    assert_eq!(
        rows,
        ["alpha", "alpine", "algae"],
        "a new row obeys the filter"
    );
    list.move_by(1);
    list.extend(vec!["brine".to_owned(), "almond".to_owned()], Clone::clone);
    assert_eq!(list.row(list.cursor()), Some(&"alpine".to_owned()));
    assert_eq!(
        list.shown().count(),
        4,
        "brine stays out and almond follows algae"
    );
}
