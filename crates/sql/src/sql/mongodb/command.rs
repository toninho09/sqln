//! Converts a shell statement to one database command. The command name is always the
//! first field, as MongoDB requires.

use super::parse::{Action, Call, ParseError, Shell};
use super::value::{Document, Value, field};

/// The database that runs the command.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    /// The database of the console.
    Current,
    /// The database of `db.getSiblingDB("name")`.
    Named(String),
    /// The `admin` database.
    Admin,
}

/// How the session reads the answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Output {
    /// The answer holds a cursor of documents. Each document is one row.
    Cursor,
    /// The answer holds a cursor of documents with a `name`. Each name is one row.
    Names,
    /// The answer holds a `databases` list. Each name is one row.
    DatabaseNames,
    /// The answer holds a cursor with at most one document, with the count in `n`.
    /// Without a document, the count is 0.
    CursorCount,
    /// The answer holds the count in `n`.
    Count,
    /// The answer holds a `values` list. Each value is one row.
    Values,
    /// A write. The answer holds the count of changed documents.
    Write,
    /// The answer is one row.
    Reply,
}

/// One command of the database.
#[derive(Clone, Debug, PartialEq)]
pub struct Command {
    pub target: Target,
    pub body: Document,
    pub output: Output,
}

impl Command {
    /// Returns the name of the command, such as `find`.
    pub fn name(&self) -> &str {
        self.body.first().map_or("", |(name, _)| name.as_str())
    }
}

/// The collection methods that the subset accepts. The completion reads this list.
pub const COLLECTION_METHODS: &[&str] = &[
    "aggregate",
    "countDocuments",
    "createIndex",
    "deleteMany",
    "deleteOne",
    "distinct",
    "drop",
    "dropIndex",
    "estimatedDocumentCount",
    "find",
    "findOne",
    "getIndexes",
    "insertMany",
    "insertOne",
    "replaceOne",
    "updateMany",
    "updateOne",
];

/// The methods of `db` that the subset accepts.
pub const DATABASE_METHODS: &[&str] = &[
    "adminCommand",
    "createCollection",
    "dropDatabase",
    "getCollection",
    "getCollectionNames",
    "getSiblingDB",
    "runCommand",
];

/// The methods after `find`.
pub const CURSOR_METHODS: &[&str] = &[
    "hint",
    "limit",
    "pretty",
    "projection",
    "skip",
    "sort",
    "toArray",
];

/// Commands that only read. `aggregate` also needs a pipeline without `$out` or `$merge`.
const READ_COMMANDS: &[&str] = &[
    "aggregate",
    "buildInfo",
    "buildinfo",
    "collStats",
    "connectionStatus",
    "count",
    "currentOp",
    "dataSize",
    "dbStats",
    "distinct",
    "explain",
    "find",
    "getCmdLineOpts",
    "getParameter",
    "hello",
    "hostInfo",
    "isMaster",
    "ismaster",
    "listCollections",
    "listCommands",
    "listDatabases",
    "listIndexes",
    "ping",
    "rolesInfo",
    "serverStatus",
    "usersInfo",
    "whatsmyuri",
];

/// Commands whose answer holds a cursor.
const CURSOR_COMMANDS: &[&str] = &["aggregate", "find", "listCollections", "listIndexes"];

fn fail(call: &Call, message: impl Into<String>) -> ParseError {
    ParseError {
        message: message.into(),
        offset: call.offset,
    }
}

fn document_arg(call: &Call, index: usize, what: &str) -> Result<Option<Document>, ParseError> {
    match call.args.get(index) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Document(document)) => Ok(Some(document.clone())),
        Some(_) => Err(fail(
            call,
            format!("The {what} of {} must be a document.", call.name),
        )),
    }
}

fn required_document(call: &Call, index: usize, what: &str) -> Result<Document, ParseError> {
    document_arg(call, index, what)?
        .ok_or_else(|| fail(call, format!("{} needs a {what} document.", call.name)))
}

fn max_args(call: &Call, count: usize) -> Result<(), ParseError> {
    if call.args.len() > count {
        return Err(fail(
            call,
            format!("{} takes at most {count} arguments.", call.name),
        ));
    }
    Ok(())
}

fn whole_arg(call: &Call) -> Result<i64, ParseError> {
    match call.args.as_slice() {
        [value] => value
            .as_i64()
            .filter(|number| *number >= 0)
            .ok_or_else(|| fail(call, format!("{} takes a whole number.", call.name))),
        _ => Err(fail(call, format!("{} takes one whole number.", call.name))),
    }
}

/// Adds the fields of an options document after the fields of a command. An option
/// cannot replace a field of the call, because it can change which documents a write
/// touches, such as `limit` in `deleteOne`.
fn extend(call: &Call, body: &mut Document, options: Option<Document>) -> Result<(), ParseError> {
    for (key, value) in options.into_iter().flatten() {
        if field(body, &key).is_some() {
            return Err(fail(
                call,
                format!(
                    "The options of {} cannot hold {key}, because the call sets it.",
                    call.name
                ),
            ));
        }
        body.push((key, value));
    }
    Ok(())
}

/// Adds the empty `cursor` that `aggregate` needs, when the body has none.
fn add_cursor(body: &mut Document) {
    if field(body, "cursor").is_none() {
        body.push(("cursor".to_owned(), Value::Document(Vec::new())));
    }
}

/// Builds the command of a statement.
pub fn command(shell: &Shell) -> Result<Command, ParseError> {
    let target = match &shell.database {
        Some(name) => Target::Named(name.clone()),
        None => Target::Current,
    };
    match &shell.action {
        Action::ShowDatabases => Ok(list_databases()),
        Action::ShowCollections => Ok(Command {
            target,
            body: list_collections(),
            output: Output::Names,
        }),
        Action::Use(_) => Err(ParseError {
            message: "Use the database selector of the console.".to_owned(),
            offset: 0,
        }),
        Action::Database(call) => database_command(target, call),
        Action::Collection { name, calls } => collection_command(target, name, calls),
    }
}

fn list_databases() -> Command {
    Command {
        target: Target::Admin,
        body: vec![
            ("listDatabases".to_owned(), Value::Int32(1)),
            ("nameOnly".to_owned(), Value::Bool(true)),
            ("authorizedDatabases".to_owned(), Value::Bool(true)),
        ],
        output: Output::DatabaseNames,
    }
}

fn list_collections() -> Document {
    vec![
        ("listCollections".to_owned(), Value::Int32(1)),
        ("nameOnly".to_owned(), Value::Bool(true)),
        ("authorizedCollections".to_owned(), Value::Bool(true)),
    ]
}

/// The output of a command document of `runCommand`.
fn raw_output(body: &Document) -> Output {
    let name = body.first().map_or("", |(name, _)| name.as_str());
    if CURSOR_COMMANDS.contains(&name) {
        Output::Cursor
    } else {
        Output::Reply
    }
}

fn database_command(target: Target, call: &Call) -> Result<Command, ParseError> {
    match call.name.as_str() {
        "runCommand" | "adminCommand" => {
            max_args(call, 1)?;
            let mut body = required_document(call, 0, "command")?;
            if body.is_empty() {
                return Err(fail(call, "The command document needs a command name."));
            }
            if body[0].0 == "aggregate" {
                refuse_change_stream(call, &body)?;
                add_cursor(&mut body);
            }
            let target = if call.name == "adminCommand" {
                Target::Admin
            } else {
                target
            };
            let output = raw_output(&body);
            Ok(Command {
                target,
                body,
                output,
            })
        }
        "getCollectionNames" => {
            max_args(call, 0)?;
            Ok(Command {
                target,
                body: list_collections(),
                output: Output::Names,
            })
        }
        "createCollection" => {
            max_args(call, 2)?;
            let Some(Value::String(name)) = call.args.first() else {
                return Err(fail(call, "createCollection takes a name in quotes."));
            };
            let mut body = vec![("create".to_owned(), Value::String(name.clone()))];
            extend(call, &mut body, document_arg(call, 1, "options")?)?;
            Ok(Command {
                target,
                body,
                output: Output::Reply,
            })
        }
        "dropDatabase" => {
            max_args(call, 0)?;
            Ok(Command {
                target,
                body: vec![("dropDatabase".to_owned(), Value::Int32(1))],
                output: Output::Reply,
            })
        }
        name => Err(fail(
            call,
            format!(
                "db.{name} is not supported. Use one of: {}, or a collection method.",
                DATABASE_METHODS.join(", ")
            ),
        )),
    }
}

fn collection_command(target: Target, name: &str, calls: &[Call]) -> Result<Command, ParseError> {
    let Some((first, chain)) = calls.split_first() else {
        return Err(ParseError {
            message: "Call a method of the collection.".to_owned(),
            offset: 0,
        });
    };
    let collection = Value::String(name.to_owned());
    if first.name != "find"
        && let Some(extra) = chain.iter().find(|call| !is_no_op(call))
    {
        return Err(fail(
            extra,
            format!("{} does not take {}.", first.name, extra.name),
        ));
    }
    let command = |body: Document, output: Output| Command {
        target: target.clone(),
        body,
        output,
    };
    match first.name.as_str() {
        "find" => find(target.clone(), collection, first, chain),
        "findOne" => {
            max_args(first, 2)?;
            let mut body = vec![("find".to_owned(), collection)];
            body.push((
                "filter".to_owned(),
                Value::Document(document_arg(first, 0, "filter")?.unwrap_or_default()),
            ));
            if let Some(projection) = document_arg(first, 1, "projection")? {
                body.push(("projection".to_owned(), Value::Document(projection)));
            }
            body.push(("limit".to_owned(), Value::Int32(1)));
            body.push(("singleBatch".to_owned(), Value::Bool(true)));
            Ok(command(body, Output::Cursor))
        }
        "aggregate" => {
            max_args(first, 2)?;
            let pipeline = match first.args.first() {
                None => Vec::new(),
                Some(Value::Array(stages)) => stages.clone(),
                Some(_) => return Err(fail(first, "aggregate takes a list of stages.")),
            };
            let mut body = vec![
                ("aggregate".to_owned(), collection),
                ("pipeline".to_owned(), Value::Array(pipeline)),
            ];
            extend(first, &mut body, document_arg(first, 1, "options")?)?;
            add_cursor(&mut body);
            refuse_change_stream(first, &body)?;
            Ok(command(body, Output::Cursor))
        }
        "countDocuments" => {
            max_args(first, 2)?;
            let filter = document_arg(first, 0, "filter")?.unwrap_or_default();
            let mut stages = vec![Value::Document(vec![(
                "$match".to_owned(),
                Value::Document(filter),
            )])];
            let options = document_arg(first, 1, "options")?.unwrap_or_default();
            for key in ["skip", "limit"] {
                if let Some(value) = field(&options, key) {
                    stages.push(Value::Document(vec![(format!("${key}"), value.clone())]));
                }
            }
            stages.push(Value::Document(vec![(
                "$group".to_owned(),
                Value::Document(vec![
                    ("_id".to_owned(), Value::Int32(1)),
                    (
                        "n".to_owned(),
                        Value::Document(vec![("$sum".to_owned(), Value::Int32(1))]),
                    ),
                ]),
            )]));
            let mut body = vec![
                ("aggregate".to_owned(), collection),
                ("pipeline".to_owned(), Value::Array(stages)),
                ("cursor".to_owned(), Value::Document(Vec::new())),
            ];
            for (key, value) in options {
                match key.as_str() {
                    "skip" | "limit" => {}
                    "hint" | "maxTimeMS" | "collation" => body.push((key, value)),
                    _ => {
                        return Err(fail(
                            first,
                            format!("countDocuments does not take the {key} option."),
                        ));
                    }
                }
            }
            Ok(command(body, Output::CursorCount))
        }
        "estimatedDocumentCount" => {
            max_args(first, 1)?;
            let mut body = vec![("count".to_owned(), collection)];
            extend(first, &mut body, document_arg(first, 0, "options")?)?;
            Ok(command(body, Output::Count))
        }
        "distinct" => {
            max_args(first, 3)?;
            let Some(Value::String(key)) = first.args.first() else {
                return Err(fail(first, "distinct takes a field name in quotes."));
            };
            let mut body = vec![
                ("distinct".to_owned(), collection),
                ("key".to_owned(), Value::String(key.clone())),
            ];
            if let Some(filter) = document_arg(first, 1, "filter")? {
                body.push(("query".to_owned(), Value::Document(filter)));
            }
            extend(first, &mut body, document_arg(first, 2, "options")?)?;
            Ok(command(body, Output::Values))
        }
        "insertOne" => {
            max_args(first, 2)?;
            let document = required_document(first, 0, "document")?;
            let mut body = vec![
                ("insert".to_owned(), collection),
                (
                    "documents".to_owned(),
                    Value::Array(vec![Value::Document(document)]),
                ),
            ];
            extend(first, &mut body, document_arg(first, 1, "options")?)?;
            Ok(command(body, Output::Write))
        }
        "insertMany" => {
            max_args(first, 2)?;
            let Some(Value::Array(documents)) = first.args.first() else {
                return Err(fail(first, "insertMany takes a list of documents."));
            };
            if documents.is_empty() || documents.iter().any(|item| item.as_document().is_none()) {
                return Err(fail(first, "insertMany takes a list of documents."));
            }
            let mut body = vec![
                ("insert".to_owned(), collection),
                ("documents".to_owned(), Value::Array(documents.clone())),
            ];
            extend(first, &mut body, document_arg(first, 1, "options")?)?;
            Ok(command(body, Output::Write))
        }
        "updateOne" | "updateMany" | "replaceOne" => {
            max_args(first, 3)?;
            let filter = required_document(first, 0, "filter")?;
            let update = match first.args.get(1) {
                Some(Value::Document(update)) => {
                    // As in mongosh: a document without operators replaces the whole
                    // document, so only replaceOne takes one.
                    let operators = update.first().is_some_and(|(key, _)| key.starts_with('$'));
                    if first.name == "replaceOne" && operators {
                        return Err(fail(
                            first,
                            "replaceOne takes a document without $ operators. Use updateOne to change fields.",
                        ));
                    }
                    if first.name != "replaceOne" && !operators {
                        return Err(fail(
                            first,
                            format!(
                                "{} needs $ operators, such as {{$set: {{...}}}}. Use replaceOne to replace the document.",
                                first.name
                            ),
                        ));
                    }
                    Value::Document(update.clone())
                }
                Some(Value::Array(stages)) if first.name != "replaceOne" => {
                    Value::Array(stages.clone())
                }
                _ => {
                    return Err(fail(
                        first,
                        format!("{} needs an update document.", first.name),
                    ));
                }
            };
            let mut statement = vec![
                ("q".to_owned(), Value::Document(filter)),
                ("u".to_owned(), update),
                ("multi".to_owned(), Value::Bool(first.name == "updateMany")),
            ];
            extend(first, &mut statement, document_arg(first, 2, "options")?)?;
            let body = vec![
                ("update".to_owned(), collection),
                (
                    "updates".to_owned(),
                    Value::Array(vec![Value::Document(statement)]),
                ),
            ];
            Ok(command(body, Output::Write))
        }
        "deleteOne" | "deleteMany" => {
            max_args(first, 2)?;
            let filter = required_document(first, 0, "filter")?;
            let limit = i32::from(first.name == "deleteOne");
            let mut statement = vec![
                ("q".to_owned(), Value::Document(filter)),
                ("limit".to_owned(), Value::Int32(limit)),
            ];
            extend(first, &mut statement, document_arg(first, 1, "options")?)?;
            let body = vec![
                ("delete".to_owned(), collection),
                (
                    "deletes".to_owned(),
                    Value::Array(vec![Value::Document(statement)]),
                ),
            ];
            Ok(command(body, Output::Write))
        }
        "createIndex" => {
            max_args(first, 2)?;
            let keys = required_document(first, 0, "keys")?;
            let mut options = document_arg(first, 1, "options")?.unwrap_or_default();
            let name = match field(&options, "name") {
                Some(Value::String(name)) => name.clone(),
                Some(_) => return Err(fail(first, "The name of an index must be a text.")),
                None => index_name(&keys),
            };
            options.retain(|(key, _)| key != "name");
            let mut index = vec![
                ("key".to_owned(), Value::Document(keys)),
                ("name".to_owned(), Value::String(name)),
            ];
            extend(first, &mut index, Some(options))?;
            let body = vec![
                ("createIndexes".to_owned(), collection),
                (
                    "indexes".to_owned(),
                    Value::Array(vec![Value::Document(index)]),
                ),
            ];
            Ok(command(body, Output::Reply))
        }
        "dropIndex" => {
            max_args(first, 1)?;
            let index = match first.args.first() {
                Some(value @ (Value::String(_) | Value::Document(_))) => value.clone(),
                _ => return Err(fail(first, "dropIndex takes an index name or its keys.")),
            };
            let body = vec![
                ("dropIndexes".to_owned(), collection),
                ("index".to_owned(), index),
            ];
            Ok(command(body, Output::Reply))
        }
        "getIndexes" => {
            max_args(first, 0)?;
            Ok(command(
                vec![("listIndexes".to_owned(), collection)],
                Output::Cursor,
            ))
        }
        "drop" => {
            max_args(first, 0)?;
            Ok(command(
                vec![("drop".to_owned(), collection)],
                Output::Reply,
            ))
        }
        "watch" => Err(fail(
            first,
            "watch does not end, so SQLN does not run it. Use find or aggregate.",
        )),
        other => Err(fail(
            first,
            format!(
                "{other} is not supported. Use one of: {}.",
                COLLECTION_METHODS.join(", ")
            ),
        )),
    }
}

/// `pretty()` and `toArray()` change only the output of `mongosh`.
fn is_no_op(call: &Call) -> bool {
    matches!(call.name.as_str(), "pretty" | "toArray") && call.args.is_empty()
}

fn find(
    target: Target,
    collection: Value,
    first: &Call,
    chain: &[Call],
) -> Result<Command, ParseError> {
    max_args(first, 3)?;
    let mut filter = document_arg(first, 0, "filter")?.unwrap_or_default();
    let mut projection = document_arg(first, 1, "projection")?;
    let mut options = document_arg(first, 2, "options")?;
    // A method replaces the option with its name, as in `mongosh`.
    if let Some(options) = &mut options {
        options.retain(|(key, _)| chain.iter().all(|call| call.name != *key));
    }
    let mut sort = None;
    let mut skip = None;
    let mut limit = None;
    let mut hint = None;
    for call in chain {
        match call.name.as_str() {
            "sort" => sort = Some(required_document(call, 0, "sort")?),
            "projection" => projection = Some(required_document(call, 0, "projection")?),
            "skip" => skip = Some(whole_arg(call)?),
            "limit" => limit = Some(whole_arg(call)?),
            "hint" => {
                hint = match call.args.as_slice() {
                    [value @ (Value::String(_) | Value::Document(_))] => Some(value.clone()),
                    _ => return Err(fail(call, "hint takes an index name or its keys.")),
                }
            }
            _ if is_no_op(call) => {}
            other => {
                return Err(fail(
                    call,
                    format!(
                        "find does not take {other}. Use one of: {}.",
                        CURSOR_METHODS.join(", ")
                    ),
                ));
            }
        }
    }
    let mut body = vec![
        ("find".to_owned(), collection),
        (
            "filter".to_owned(),
            Value::Document(std::mem::take(&mut filter)),
        ),
    ];
    if let Some(projection) = projection {
        body.push(("projection".to_owned(), Value::Document(projection)));
    }
    if let Some(sort) = sort {
        body.push(("sort".to_owned(), Value::Document(sort)));
    }
    if let Some(skip) = skip {
        body.push(("skip".to_owned(), Value::Int64(skip)));
    }
    if let Some(limit) = limit.filter(|limit| *limit > 0) {
        body.push(("limit".to_owned(), Value::Int64(limit)));
    }
    if let Some(hint) = hint {
        body.push(("hint".to_owned(), hint));
    }
    extend(first, &mut body, options)?;
    Ok(Command {
        target,
        body,
        output: Output::Cursor,
    })
}

/// Writes the default index name of `mongosh`, such as `a_1_b_-1`.
fn index_name(keys: &Document) -> String {
    keys.iter()
        .map(|(key, value)| {
            let direction = match value {
                Value::String(text) => text.clone(),
                Value::Int32(number) => number.to_string(),
                Value::Int64(number) => number.to_string(),
                Value::Double(number) => number.to_string(),
                _ => "1".to_owned(),
            };
            format!("{key}_{direction}")
        })
        .collect::<Vec<_>>()
        .join("_")
}

/// Returns true when a pipeline has a stage that writes.
fn pipeline_writes(pipeline: Option<&Value>) -> bool {
    let Some(Value::Array(stages)) = pipeline else {
        return false;
    };
    stages.iter().any(|stage| {
        stage
            .as_document()
            .and_then(|stage| stage.first())
            .is_some_and(|(name, _)| name == "$out" || name == "$merge")
    })
}

/// Returns true when a pipeline starts with `$changeStream`, which does not end.
fn pipeline_watches(pipeline: Option<&Value>) -> bool {
    let Some(Value::Array(stages)) = pipeline else {
        return false;
    };
    stages
        .first()
        .and_then(Value::as_document)
        .and_then(|stage| stage.first())
        .is_some_and(|(name, _)| name == "$changeStream")
}

fn refuse_change_stream(call: &Call, body: &Document) -> Result<(), ParseError> {
    if body
        .iter()
        .any(|(key, value)| key == "pipeline" && pipeline_watches(Some(value)))
    {
        return Err(fail(
            call,
            "$changeStream does not end, so SQLN does not run it. Use find or aggregate without $changeStream.",
        ));
    }
    Ok(())
}

/// Returns true for an `update` with `multi` or a `delete` without a limit whose filter
/// is empty, so it changes each document of the collection.
pub(super) fn lacks_filter(command: &Command) -> bool {
    let (list, each): (&str, fn(&Document) -> bool) = match command.name() {
        "update" => ("updates", |statement| {
            matches!(field(statement, "multi"), Some(Value::Bool(true)))
        }),
        "delete" => ("deletes", |statement| {
            field(statement, "limit").and_then(Value::as_i64) != Some(1)
        }),
        _ => return false,
    };
    let Some(Value::Array(statements)) = field(&command.body, list) else {
        return false;
    };
    statements
        .iter()
        .filter_map(Value::as_document)
        .any(|statement| {
            each(statement)
                && match field(statement, "q") {
                    None => true,
                    Some(Value::Document(filter)) => filter.is_empty(),
                    Some(_) => false,
                }
        })
}

/// Returns true for a command that only reads.
pub fn is_read(command: &Command) -> bool {
    let name = command.name();
    if !READ_COMMANDS.contains(&name) {
        return false;
    }
    if name == "aggregate" {
        return !pipeline_writes(field(&command.body, "pipeline"));
    }
    if name == "explain" {
        // An explain of a write does not write. An explain of an aggregate with `$out`
        // or `$merge` stays out, as the aggregate itself.
        return !matches!(
            field(&command.body, "explain").and_then(Value::as_document),
            Some(inner) if pipeline_writes(field(inner, "pipeline"))
        );
    }
    true
}

/// Returns true for a statement that does not end: `watch()` or a `$changeStream`.
pub fn is_continuous(shell: &Shell) -> bool {
    match &shell.action {
        Action::Collection { calls, .. } => calls.iter().any(|call| {
            call.name == "watch"
                || (call.name == "aggregate" && pipeline_watches(call.args.first()))
        }),
        Action::Database(call) => {
            call.name == "watch"
                || (matches!(call.name.as_str(), "runCommand" | "adminCommand")
                    && call
                        .args
                        .first()
                        .and_then(Value::as_document)
                        .is_some_and(|body| pipeline_watches(field(body, "pipeline"))))
        }
        _ => false,
    }
}
