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

#[test]
fn a_score_finds_the_letters_of_a_word_in_order_and_ranks_the_better_match_first() {
    use sqln_core::filter_list::score;
    let words = words_of("usrem");
    assert!(
        score("user_email", &words).is_some(),
        "letters in order match"
    );
    assert_eq!(score("customers", &words), None);
    assert_eq!(
        score("u_x_x_x_x_x_x_x_x_x_x_s_r_e_m", &words),
        None,
        "letters spread over a long text are noise"
    );
    let words = words_of("orders");
    let mut texts = [
        "corders",
        "the orders",
        "orders_items",
        "orders",
        "customer_orders",
    ];
    texts.sort_by_key(|text| score(text, &words));
    assert_eq!(
        texts,
        [
            "orders",
            "orders_items",
            "the orders",
            "customer_orders",
            "corders"
        ],
        "the whole text, a whole first part, a whole part, then any place"
    );
    assert!(score("ação", &words_of("ação")).is_some());
}

#[test]
fn a_ranked_list_shows_the_best_match_first_and_keeps_the_order_of_equal_scores() {
    use sqln_core::filter_list::FilterList;
    let names = ["user_email", "users", "email_users", "user", "users_2"];
    let mut list = FilterList::ranked(names.map(str::to_owned).to_vec(), Clone::clone);
    let all: Vec<&String> = list.shown().collect();
    assert_eq!(all, names, "an empty filter keeps the order");
    list.paste("user");
    let rows: Vec<&String> = list.shown().collect();
    assert_eq!(
        rows,
        ["user", "user_email", "users", "users_2", "email_users"]
    );
    list.move_by(1);
    list.extend(vec!["user".to_owned(), "a_usr".to_owned()], Clone::clone);
    let rows: Vec<&String> = list.shown().collect();
    assert_eq!(
        rows,
        [
            "user",
            "user",
            "user_email",
            "users",
            "users_2",
            "email_users"
        ],
        "a new row goes after the rows with the same score"
    );
    assert_eq!(list.row(list.cursor()), Some(&"user_email".to_owned()));
}
