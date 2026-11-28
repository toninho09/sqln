//! The MongoDB shell subset: splitting, reading, commands, and the read rules.

use sqln_core::catalog::RelationRef;
use sqln_sql::sql::mongodb::{
    self, Action, DateValue, Output, Target, Value, check_document, collection_count,
    collection_page, parse, parse_command, parse_value,
};
use sqln_sql::sql::{Dialect, changes_state, is_continuous, is_secret, split};

fn texts(sql: &str) -> Vec<&str> {
    split(sql, Dialect::Mongodb)
        .iter()
        .map(|statement| statement.text(sql))
        .collect()
}

fn keys(value: &Value) -> Vec<&str> {
    value
        .as_document()
        .unwrap()
        .iter()
        .map(|(key, _)| key.as_str())
        .collect()
}

#[test]
fn a_statement_continues_on_lines_that_start_with_a_dot() {
    let sql = "db.a.find({\n  x: 1\n})\n  .sort({x: -1})\n  .limit(2)\ndb.b.find()";
    assert_eq!(
        texts(sql),
        [
            "db.a.find({\n  x: 1\n})\n  .sort({x: -1})\n  .limit(2)",
            "db.b.find()"
        ]
    );
}

#[test]
fn a_semicolon_ends_a_statement_and_comments_do_not_count() {
    let sql = "db.a.find(); db.b.find() // end\n/* note */\nshow dbs";
    let statements = split(sql, Dialect::Mongodb);
    assert_eq!(texts(sql), ["db.a.find()", "db.b.find()", "show dbs"]);
    assert!(statements[0].terminated);
}

#[test]
fn a_regular_expression_with_a_slash_in_a_class_stays_one_value() {
    let sql = "db.a.find({p: /a[/]b/i})\ndb.b.find()";
    assert_eq!(texts(sql), ["db.a.find({p: /a[/]b/i})", "db.b.find()"]);
}

#[test]
fn the_reader_keeps_the_order_of_fields_and_reads_the_shell_values() {
    let command = parse_command(
        "db.orders.find({b: 1, a: 'x', id: ObjectId(\"6553F1A2B4C5D6E7F8091A2B\"), \
         at: ISODate('2026-01-02'), n: NumberLong('9007199254740993'), big: 3000000000, \
         d: NumberDecimal(\"1.50\"), r: /^an/i, u: undefined, t: Timestamp(1, 2), \
         list: [1, 2.5, -3,], neg: -Infinity,})",
    )
    .unwrap();
    assert_eq!(command.name(), "find");
    let filter = mongodb::field(&command.body, "filter").unwrap();
    assert_eq!(
        keys(filter),
        [
            "b", "a", "id", "at", "n", "big", "d", "r", "u", "t", "list", "neg"
        ]
    );
    let get = |name| mongodb::field(filter.as_document().unwrap(), name).unwrap();
    assert_eq!(get("b"), &Value::Int32(1));
    assert_eq!(
        get("id"),
        &Value::ObjectId(Some("6553f1a2b4c5d6e7f8091a2b".to_owned()))
    );
    assert_eq!(
        get("at"),
        &Value::Date(DateValue::Text("2026-01-02".to_owned()))
    );
    assert_eq!(get("n"), &Value::Int64(9_007_199_254_740_993));
    assert_eq!(get("big"), &Value::Double(3_000_000_000.0));
    assert_eq!(get("d"), &Value::Decimal("1.50".to_owned()));
    assert_eq!(
        get("r"),
        &Value::Regex {
            pattern: "^an".to_owned(),
            flags: "i".to_owned()
        }
    );
    assert_eq!(get("u"), &Value::Null);
    assert_eq!(
        get("t"),
        &Value::Timestamp {
            time: 1,
            increment: 2
        }
    );
    assert_eq!(
        get("list"),
        &Value::Array(vec![Value::Int32(1), Value::Double(2.5), Value::Int32(-3)])
    );
    assert_eq!(get("neg"), &Value::Double(f64::NEG_INFINITY));
}

#[test]
fn the_reader_accepts_the_extended_json_of_the_grid() {
    let value = parse_value(
        r#"{"_id": {"$oid": "6553f1a2b4c5d6e7f8091a2b"}, "at": {"$date": "2026-01-02T03:04:05Z"},
           "n": {"$numberLong": "5"}, "d": {"$numberDecimal": "1.5"},
           "b": {"$binary": {"base64": "AQI=", "subType": "00"}}, "op": {"$gt": 1}}"#,
    )
    .unwrap();
    let document = value.as_document().unwrap();
    assert!(matches!(&document[0].1, Value::ObjectId(Some(_))));
    assert!(matches!(&document[1].1, Value::Date(DateValue::Text(_))));
    assert_eq!(document[2].1, Value::Int64(5));
    assert_eq!(document[3].1, Value::Decimal("1.5".to_owned()));
    assert_eq!(
        document[4].1,
        Value::Binary {
            subtype: 0,
            base64: "AQI=".to_owned()
        }
    );
    assert_eq!(
        document[5].1,
        Value::Document(vec![("$gt".to_owned(), Value::Int32(1))])
    );
}

#[test]
fn texts_read_the_escapes_of_javascript() {
    let value = parse_value(r#"{a: 'it\'s', b: "line\nnext", c: "é\x41", d: "😀"}"#).unwrap();
    let document = value.as_document().unwrap();
    assert_eq!(document[0].1, Value::String("it's".to_owned()));
    assert_eq!(document[1].1, Value::String("line\nnext".to_owned()));
    assert_eq!(document[2].1, Value::String("éA".to_owned()));
    assert_eq!(document[3].1, Value::String("😀".to_owned()));
}

#[test]
fn a_find_chain_builds_one_command_with_the_name_first() {
    let command = parse_command(
        "db.users.find({a: 1}, {name: 1}).sort({b: -1, a: 1}).skip(5).limit(10).pretty()",
    )
    .unwrap();
    assert_eq!(command.target, Target::Current);
    assert_eq!(command.output, Output::Cursor);
    let names: Vec<_> = command.body.iter().map(|(key, _)| key.as_str()).collect();
    assert_eq!(
        names,
        ["find", "filter", "projection", "sort", "skip", "limit"]
    );
    let sort = mongodb::field(&command.body, "sort").unwrap();
    assert_eq!(keys(sort), ["b", "a"]);
}

#[test]
fn collection_names_can_have_dots_and_other_databases() {
    let shell = parse("db.system.profile.find()").unwrap();
    assert!(
        matches!(shell.action, Action::Collection { ref name, .. } if name == "system.profile")
    );
    let command =
        parse_command("db.getSiblingDB('logs').getCollection('my-events').drop()").unwrap();
    assert_eq!(command.target, Target::Named("logs".to_owned()));
    assert_eq!(
        command.body,
        vec![("drop".to_owned(), Value::String("my-events".to_owned()))]
    );
    let command = parse_command("db['a b'].countDocuments()").unwrap();
    assert_eq!(command.output, Output::CursorCount);
}

#[test]
fn writes_build_the_commands_of_the_server() {
    let command = parse_command("db.u.updateMany({a: 1}, {$set: {b: 2}}, {upsert: true})").unwrap();
    assert_eq!(command.name(), "update");
    assert_eq!(command.output, Output::Write);
    let Value::Array(updates) = mongodb::field(&command.body, "updates").unwrap() else {
        panic!("updates is a list");
    };
    assert_eq!(keys(&updates[0]), ["q", "u", "multi", "upsert"]);
    assert_eq!(
        parse_command("db.u.deleteOne({a: 1})").unwrap().name(),
        "delete"
    );
    assert_eq!(
        parse_command("db.u.insertMany([{a: 1}, {a: 2}])")
            .unwrap()
            .name(),
        "insert"
    );
    let index = parse_command("db.u.createIndex({a: 1, b: -1})").unwrap();
    let Value::Array(indexes) = mongodb::field(&index.body, "indexes").unwrap() else {
        panic!("indexes is a list");
    };
    assert_eq!(
        mongodb::field(indexes[0].as_document().unwrap(), "name"),
        Some(&Value::String("a_1_b_-1".to_owned()))
    );
}

#[test]
fn show_and_admin_commands_use_the_admin_database_where_needed() {
    let command = parse_command("show dbs").unwrap();
    assert_eq!(command.target, Target::Admin);
    assert_eq!(command.output, Output::DatabaseNames);
    assert_eq!(
        parse_command("show collections").unwrap().output,
        Output::Names
    );
    let command = parse_command("db.adminCommand({currentOp: 1})").unwrap();
    assert_eq!(command.target, Target::Admin);
    let command = parse_command("db.runCommand({aggregate: 'a', pipeline: []})").unwrap();
    assert_eq!(command.output, Output::Cursor);
    assert!(mongodb::field(&command.body, "cursor").is_some());
}

#[test]
fn unsupported_text_gives_a_reason_and_a_position() {
    let error = parse_command("db.users.find({a: })").unwrap_err();
    assert_eq!(error.message, "Write a value.");
    assert_eq!(error.offset, 18);
    let error = parse_command("db.users.mapReduce()").unwrap_err();
    assert!(error.message.contains("find"), "{}", error.message);
    assert_eq!(
        parse_command("use other").unwrap_err().message,
        "Use the database selector of the console."
    );
    assert!(parse_command("var x = 1").is_err());
    assert!(parse_command("db.a.find() db.b.find()").is_err());
    assert!(parse_command("db.a.find({a: ObjectId('xyz')})").is_err());
    assert!(parse_command("db.a.insertOne({a: 1}).sort({a: 1})").is_err());
}

#[test]
fn only_reads_pass_the_read_rule() {
    for read in [
        "db.a.find()",
        "db.a.findOne({x: 1})",
        "db.a.aggregate([{$match: {}}])",
        "db.a.countDocuments()",
        "db.a.distinct('x')",
        "db.a.getIndexes()",
        "show dbs",
        "db.getCollectionNames()",
        "db.runCommand({collStats: 'a'})",
    ] {
        assert!(!changes_state(read, Dialect::Mongodb), "{read}");
    }
    for write in [
        "db.a.insertOne({})",
        "db.a.aggregate([{$out: 'b'}])",
        "db.a.aggregate([{$match: {}}, {$merge: {into: 'b'}}])",
        "db.a.drop()",
        "db.runCommand({drop: 'a'})",
        "db.a.find(",
        "use b",
    ] {
        assert!(changes_state(write, Dialect::Mongodb), "{write}");
    }
}

#[test]
fn watch_and_change_streams_cannot_run() {
    for sql in [
        "db.a.watch()",
        "db.a.aggregate([{$changeStream: {}}])",
        "db.runCommand({aggregate: 'a', pipeline: [{$changeStream: {}}]})",
        "db.adminCommand({aggregate: 1, pipeline: [{$changeStream: {allChangesForCluster: true}}]})",
        "db.a.aggregate([], {pipeline: [{$changeStream: {}}]})",
    ] {
        let error = parse_command(sql).unwrap_err();
        assert!(error.message.contains("does not end"), "{error:?}");
        assert!(!is_continuous(sql, Dialect::Mongodb), "{sql}");
    }
}

#[test]
fn count_documents_preserves_supported_options() {
    let command = parse_command(
        "db.a.countDocuments({tag: 'a'}, {limit: 4, maxTimeMS: 50, skip: 3, \
         hint: {tag: 1}, collation: {locale: 'en', strength: 2}})",
    )
    .unwrap();
    assert_eq!(command.name(), "aggregate");
    assert_eq!(command.output, Output::CursorCount);
    assert!(mongodb::is_read(&command));
    let option = |key| mongodb::field(&command.body, key).unwrap();
    assert_eq!(option("maxTimeMS"), &Value::Int32(50));
    assert_eq!(keys(option("hint")), ["tag"]);
    assert_eq!(keys(option("collation")), ["locale", "strength"]);
    let Value::Array(stages) = option("pipeline") else {
        panic!("the pipeline is an array");
    };
    assert_eq!(
        stages.iter().map(keys).collect::<Vec<_>>(),
        [
            vec!["$match"],
            vec!["$skip"],
            vec!["$limit"],
            vec!["$group"],
        ]
    );
    let error = parse_command("db.a.countDocuments({}, {unknown: true})").unwrap_err();
    assert!(error.message.contains("unknown"), "{error:?}");
}

#[test]
fn password_fields_keep_a_statement_out_of_the_history() {
    assert!(is_secret(
        "db.runCommand({createUser: 'a', pwd: 'b', roles: []})",
        Dialect::Mongodb
    ));
    assert!(is_secret(
        "db.runCommand({\"updateUser\": \"a\"})",
        Dialect::Mongodb
    ));
    assert!(!is_secret("db.users.find({name: 'pw'})", Dialect::Mongodb));
}

#[test]
fn collection_tab_texts_keep_each_field_on_its_own_lines() {
    let relation = RelationRef {
        schema: "shop".to_owned(),
        relation: "orders".to_owned(),
    };
    let page = collection_page(&relation, "{a: 1} // note", "{b: -1}", 50, 51).unwrap();
    assert_eq!(
        page,
        "db.getSiblingDB(\"shop\").getCollection(\"orders\").find(\n{a: 1} // note\n)\n.sort(\n{b: -1}\n)\n.skip(50).limit(51)"
    );
    let command = parse_command(&page).unwrap();
    assert_eq!(command.target, Target::Named("shop".to_owned()));
    assert_eq!(split(&page, Dialect::Mongodb).len(), 1);
    let count = collection_count(&relation, "").unwrap();
    assert_eq!(parse_command(&count).unwrap().output, Output::CursorCount);
    assert!(check_document("[1]").is_err());
    assert!(collection_page(&relation, "{a: ", "", 0, 1).is_err());
}

#[test]
fn each_guide_example_parses() {
    let examples: Vec<&str> = mongodb::GUIDE
        .split("```javascript\n")
        .skip(1)
        .map(|part| part.split("```").next().unwrap())
        .collect();
    assert!(examples.len() >= 5);
    for example in examples {
        let statements = split(example, Dialect::Mongodb);
        assert_eq!(statements.len(), 1, "{example}");
        parse_command(statements[0].text(example)).unwrap();
    }
}

proptest::proptest! {
    /// The reader returns an error for bad text, and never panics.
    #[test]
    fn the_reader_never_panics(text in "[db.(){}\\[\\]:,;'\"/*$a-zA-Z0-9 \\\\\n+-]{0,80}") {
        let _ = parse_command(&text);
        let _ = parse_value(&text);
        let _ = is_secret(&text, Dialect::Mongodb);
    }
}
