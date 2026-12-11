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
