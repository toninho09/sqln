//! The place and the rows of the suggestion list.

use super::*;

#[test]
fn the_list_opens_below_the_cursor_at_the_start_of_the_word() {
    let mut f = Fixture::conventional("SELECT * FROM ");
    f.editor.set_cursor(Index2::new(0, 14));
    f.write("us");
    let buffer = draw(&mut f.editor, &Theme::ansi(), 60, 12);

    let (word_x, word_y) = find(&buffer, "us");
    let (label_x, label_y) = find(&buffer, "users");
    assert_eq!(label_y, word_y + 1, "{}", screen(&buffer));
    assert_eq!(
        label_x,
        word_x + 5,
        "the kind tag fills five columns\n{}",
        screen(&buffer)
    );
    assert!(line(&buffer, label_y).contains("tbl"));
    assert!(line(&buffer, label_y).contains("public"));
}

#[test]
fn a_list_that_waits_for_columns_shows_a_note_below_the_cursor() {
    for theme in [Theme::plain(), Theme::ansi()] {
        let mut f = Fixture::conventional("SELECT  FROM users u");
        f.catalog.schemas[0].relations[0].columns = Columns::NotLoaded;
        f.editor.set_cursor(Index2::new(0, 7));
        f.write("u.");
        let buffer = draw(&mut f.editor, &theme, 80, 24);
        let (_, word_y) = find(&buffer, "SELECT u.");
        let (_, note_y) = find(&buffer, "Reading the columns of users.");
        assert_eq!(note_y, word_y + 1, "{}", screen(&buffer));

        f.catalog.schemas[0].relations[0].columns = Columns::Loaded(vec!["id".to_owned()]);
        f.editor.refresh_suggestions(Some(&f.catalog));
        let buffer = draw(&mut f.editor, &theme, 80, 24);
        assert!(!screen(&buffer).contains("Reading the columns"));
        find(&buffer, "id");
    }
}

#[test]
fn a_kafka_list_that_waits_names_the_fields_of_the_topic() {
    let mut f = Fixture::with_dialect("", KeyboardMode::Conventional, sqln::sql::Dialect::Kafka);
    f.catalog = Catalog {
        schemas: vec![Schema {
            name: sqln::connector::kafka::TOPICS.to_owned(),
            relations: vec![Relation {
                name: "orders".to_owned(),
                ..Relation::default()
            }],
            ..Schema::default()
        }],
        current_schema: None,
    };
    f.write("CONSUME orders WHERE value.");
    let buffer = draw(&mut f.editor, &Theme::plain(), 80, 24);
    let (_, word_y) = find(&buffer, "CONSUME orders");
    let (_, note_y) = find(&buffer, "Reading the fields of orders.");
    assert_eq!(note_y, word_y + 1, "{}", screen(&buffer));
    assert!(!screen(&buffer).contains("Reading the columns"));
}

#[test]
fn the_list_opens_above_the_cursor_on_the_last_rows() {
    let text = "\n".repeat(11) + "SELECT * FROM ";
    let mut f = Fixture::conventional(&text);
    f.editor.set_cursor(Index2::new(11, 14));
    f.write("us");
    let buffer = draw(&mut f.editor, &Theme::ansi(), 60, 12);
    let (_, label_y) = find(&buffer, "users");
    assert!(label_y < 11, "{}", screen(&buffer));
}

#[test]
fn list_area_stays_in_the_bounds() {
    let bounds = Rect::new(10, 5, 40, 10);
    assert_eq!(
        list_area(Position::new(12, 7), bounds, 20, 4),
        Rect::new(12, 8, 20, 4)
    );
    assert_eq!(
        list_area(Position::new(45, 7), bounds, 20, 4),
        Rect::new(30, 8, 20, 4)
    );
    assert_eq!(
        list_area(Position::new(12, 13), bounds, 20, 4),
        Rect::new(12, 9, 20, 4)
    );
    let wide = list_area(Position::new(12, 7), bounds, 100, 4);
    assert_eq!((wide.x, wide.width), (10, 40));
    let tall = list_area(Position::new(12, 9), bounds, 20, 20);
    assert!(tall.y >= bounds.y && tall.bottom() <= bounds.bottom());
}

#[test]
fn the_selected_row_stays_visible_in_a_long_list() {
    let columns: Vec<String> = (0..30).map(|index| format!("column_{index:02}")).collect();
    let mut f = Fixture::conventional("SELECT  FROM wide");
    f.catalog = Catalog {
        schemas: vec![Schema {
            name: "public".to_owned(),
            relations: vec![Relation {
                name: "wide".to_owned(),
                kind: RelationKind::Table,
                columns: Columns::Loaded(columns),
                foreign_keys: Vec::new(),
                referencing: Vec::new(),
                notes: Vec::new(),
                comment: None,
            }],
            partial: false,
            objects: Vec::new(),
        }],
        current_schema: None,
    };
    f.editor.set_cursor(Index2::new(0, 7));
    f.write("column");
    for _ in 0..20 {
        f.press(key(KeyCode::Down));
    }
    let buffer = draw(&mut f.editor, &Theme::ansi(), 60, 14);
    find(&buffer, "column_20");
}
