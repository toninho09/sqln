//! The MongoDB shell subset: splitting, reading, commands, and the read rules.

use sqln_core::catalog::RelationRef;
use sqln_mongodb_lang::{
    self as mongodb, Action, DateValue, Output, Target, Value, check_document, collection_count,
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
    sqln_mongodb_lang::install();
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
    sqln_mongodb_lang::install();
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
    fn the_reader_never_panics(text in "[db.(){}\\[\\]:,;'\"/*$a-zA-Z0-9é中 \\\\\n+-]{0,80}") {
        let _ = parse_command(&text);
        let _ = parse_value(&text);
        let _ = is_secret(&text, Dialect::Mongodb);
    }
}

#[test]
fn a_repeated_field_name_cannot_hide_a_write() {
    for sql in [
        "db.runCommand({aggregate: 'a', pipeline: [], pipeline: [{$out: 'b'}], cursor: {}})",
        "db.runCommand({explain: {find: 'a'}, explain: {aggregate: 'a', pipeline: [{$out: 'b'}]}})",
        "db.a.find({x: 1, 'x': 2})",
    ] {
        let error = parse_command(sql).unwrap_err();
        assert_eq!(error.message, "Write each field name once.", "{sql}");
        assert!(changes_state(sql, Dialect::Mongodb), "{sql}");
    }
    assert!(parse_command("db.a.find({x: {n: 1}, y: {n: 1}})").is_ok());
}

#[test]
fn an_update_needs_operators_and_a_replacement_refuses_them() {
    for sql in [
        "db.users.updateOne({_id: 1}, {active: false})",
        "db.users.updateOne({_id: 1}, {})",
        "db.users.updateMany({}, {active: false})",
    ] {
        let error = parse_command(sql).unwrap_err();
        assert!(
            error.message.contains("needs $ operators"),
            "{sql}: {error:?}"
        );
    }
    let error = parse_command("db.users.replaceOne({_id: 1}, {$set: {a: 1}})").unwrap_err();
    assert!(error.message.contains("without $ operators"), "{error:?}");
    for sql in [
        "db.users.updateOne({_id: 1}, {$set: {active: false}})",
        "db.users.updateMany({}, [{$set: {a: 1}}])",
        "db.users.replaceOne({_id: 1}, {active: false})",
        "db.users.replaceOne({_id: 1}, {})",
    ] {
        assert!(parse_command(sql).is_ok(), "{sql}");
    }
}

#[test]
fn an_option_cannot_replace_a_field_of_the_call() {
    for (sql, key) in [
        ("db.a.deleteOne({x: 1}, {limit: 0})", "limit"),
        ("db.a.deleteOne({x: 1}, {q: {}})", "q"),
        (
            "db.a.updateOne({x: 1}, {$set: {y: 1}}, {multi: true})",
            "multi",
        ),
        ("db.a.updateOne({x: 1}, {$set: {y: 1}}, {q: {}})", "q"),
        ("db.a.replaceOne({x: 1}, {y: 1}, {u: {}})", "u"),
        ("db.a.insertOne({x: 1}, {documents: [{x: 2}]})", "documents"),
        ("db.a.insertMany([{x: 1}], {insert: 'b'})", "insert"),
        ("db.a.createIndex({x: 1}, {key: {y: 1}})", "key"),
        ("db.a.aggregate([], {pipeline: [{$out: 'b'}]})", "pipeline"),
        ("db.a.aggregate([], {aggregate: 'b'})", "aggregate"),
        ("db.a.find({x: 1}, {}, {filter: {}})", "filter"),
        ("db.createCollection('a', {create: 'b'})", "create"),
    ] {
        let error = parse_command(sql).unwrap_err();
        assert!(
            error.message.contains(&format!("cannot hold {key},")),
            "{sql}: {error:?}"
        );
    }
    let sql = "db.a.aggregate([], {pipeline: [{$changeStream: {}}]})";
    assert!(parse_command(sql).is_err());
    for sql in [
        "db.a.updateOne({x: 1}, {$set: {y: 1}}, {upsert: true, hint: {x: 1}})",
        "db.a.createIndex({x: 1}, {name: 'own', unique: true})",
        "db.a.insertMany([{x: 1}], {ordered: false})",
        "db.a.find({}, null, {batchSize: 5})",
    ] {
        assert!(parse_command(sql).is_ok(), "{sql}");
    }
    for (sql, names) in [
        (
            "db.a.aggregate([], {cursor: {batchSize: 5}})",
            vec!["batchSize"],
        ),
        ("db.a.aggregate([])", Vec::new()),
    ] {
        let command = parse_command(sql).unwrap();
        assert_eq!(
            keys(mongodb::field(&command.body, "cursor").unwrap()),
            names
        );
    }
}

#[test]
fn a_name_takes_letters_and_not_typographic_quotes() {
    assert!(parse_command("db.a.insertOne({\u{201c}status\u{201d}: 'A'})").is_err());
    assert!(parse_command("db.a.find({x\u{a0}: 1})").is_err());
    let command = parse_command("db.ação.find({preço: 1, 名前: 2})").unwrap();
    let filter = mongodb::field(&command.body, "filter").unwrap();
    assert_eq!(keys(filter), ["preço", "名前"]);
}

#[test]
fn a_single_surrogate_does_not_change_the_next_escape() {
    let text = |codes: [&str; 2]| {
        let escapes = codes.map(|code| format!("{}u{code}", '\\'));
        parse_value(&format!("\"{}\"", escapes.concat())).unwrap()
    };
    let alone = format!("{}A", char::REPLACEMENT_CHARACTER);
    assert_eq!(text(["D83D", "0041"]), Value::String(alone));
    let pair = char::from_u32(0x1f600).unwrap().to_string();
    assert_eq!(text(["D83D", "DE00"]), Value::String(pair));
}

#[test]
fn an_open_text_with_accents_is_checked_for_a_secret() {
    sqln_mongodb_lang::install();
    for text in [
        "db.users.find({name: \"José",
        "db.users.find({name: /é",
        "db.users.find({name: '中",
        "db.users.find({name: \"",
    ] {
        assert!(!is_secret(text, Dialect::Mongodb), "{text}");
    }
    assert!(is_secret("db.runCommand({\"pwd\": 1})", Dialect::Mongodb));
    assert!(is_secret("db.runCommand({\"pwd", Dialect::Mongodb));
}

#[test]
fn a_cursor_method_replaces_the_option_of_find() {
    let command =
        parse_command("db.a.find({}, {}, {limit: 5, sort: {a: 1}, batchSize: 2}).limit(3)")
            .unwrap();
    let option = |key| mongodb::field(&command.body, key);
    assert_eq!(option("limit"), Some(&Value::Int64(3)));
    assert_eq!(keys(option("sort").unwrap()), ["a"]);
    assert_eq!(option("batchSize"), Some(&Value::Int32(2)));
    assert!(parse_command("db.a.createIndex({a: 1}, {name: 5})").is_err());
}
