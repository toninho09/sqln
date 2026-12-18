//! `sqln describe`: the schema of one database without the terminal interface.

use std::io::Write;

use super::{
    Access, Drain, Error, Executor, STOPPED, Sinks, auth, dialect_of, drain, explain, resolve,
    stdout_sink,
};
use crate::catalog::{Catalog, RelationRef, Schema};
use crate::connection::Definition;
use crate::connector::kafka::{GROUPS, TOPICS};
use crate::definition::{Target, definition_sql, definition_text};
use crate::exec::{ConnectionId, ConsoleId, ExecEvent, RunOptions};
use crate::export::ExportFormat;
use crate::grid::{Row, RowWriter, Value};
use crate::sql::Dialect;
use crate::sql::dialect::Language;
use crate::structure::{Scope, Section, structure_sql};
use crate::ui::text;

/// What `sqln describe` reads.
pub struct Describe {
    /// Without an object, the command lists the relations and the objects.
    pub object: Option<String>,
    pub schema: Option<String>,
    /// Writes the DDL of the object instead of its sections.
    pub ddl: bool,
    /// `None` writes TSV.
    pub output: Option<ExportFormat>,
    /// Authorizes the download of a DuckDB extension and a connection without TLS to a
    /// remote server without TLS.
    pub yes: bool,
}

/// Reads in a read-only session, and creates no database.
pub fn describe(access: Access, request: Describe) -> Result<(), Error> {
    let (mut definition, stored, _) = resolve(&access)?;
    let language = dialect_of(&definition).language();
    if request.object.is_some() && matches!(language, Language::Redis | Language::Mongodb) {
        return Err(Error::usage(text::DESCRIBE_NO_STRUCTURE));
    }
    auth::authenticate(&mut definition, stored.as_ref(), &access)?;
    let _copy = super::url::prepare(&mut definition, stored.as_ref(), &access, request.yes)?;
    let mut executor = Executor::new()?;
    let connection = executor.add(&definition, true);
    if request.yes {
        executor.manager.allow_plain_tls(connection);
    }
    crate::log::event("describe started");
    let result = read(&mut executor, connection, &definition, &request);
    executor.manager.remove_connection(connection);
    executor.manager.shutdown();
    result
}

fn read(
    executor: &mut Executor,
    connection: ConnectionId,
    definition: &Definition,
    request: &Describe,
) -> Result<(), Error> {
    let dialect = dialect_of(definition);
    // Without `--schema`, a saved connection reads its visible schemas, as the
    // interface does.
    let schemas = match &request.schema {
        Some(schema) => vec![schema.clone()],
        None => definition.schemas.clone(),
    };
    executor.manager.load_catalog(connection, 0, schemas);
    let mut catalog = executor
        .answer(|event| match event {
            ExecEvent::CatalogLoaded { catalog, .. } => Some(catalog),
            _ => None,
        })?
        .map_err(Error::failed)?;
    catalog
        .schemas
        .retain(|schema| !crate::sql::hidden_schema(dialect.language(), &schema.name));
    if let Some(schema) = &request.schema
        && catalog.schema(schema).is_none()
    {
        return Err(Error::failed(text::describe_no_schema(schema)));
    }
    let output = request.output.unwrap_or(ExportFormat::Tsv);
    let Some(name) = &request.object else {
        let mut sinks = Sinks::new(
            Some(output),
            &executor.signals.stopped,
            &executor.stream_stopped,
        )?;
        return list(&catalog, request.schema.as_deref(), &mut sinks);
    };
    let missing = || Error::failed(text::describe_no_object(name));
    if request.ddl {
        let targets = ddl_targets(&catalog, request.schema.as_deref(), name);
        if targets.is_empty() {
            return Err(Error::failed(text::describe_no_ddl_object(name)));
        }
        let console = executor.console(connection)?;
        return ddl(executor, console, dialect, &definition.name, &targets);
    }
    if dialect.language() == Language::Kafka {
        let (_, topic) = catalog
            .relation(Some(TOPICS), name)
            .ok_or_else(|| Error::failed(text::describe_no_topic(name)))?;
        let topic = RelationRef {
            schema: TOPICS.to_owned(),
            relation: topic.name.clone(),
        };
        return fields(executor, connection, topic, output);
    }
    let (schema, relation) = catalog
        .relation(request.schema.as_deref(), name)
        .ok_or_else(missing)?;
    let relation = RelationRef {
        schema: schema.name.clone(),
        relation: relation.name.clone(),
    };
    let console = executor.console(connection)?;
    sections(executor, console, dialect, &relation, output)
}

/// Writes one result set that SQLN builds from the catalog.
fn write_set<const N: usize>(
    sinks: &mut Sinks<'_>,
    columns: [&str; N],
    rows: impl IntoIterator<Item = [String; N]>,
) -> Result<(), Error> {
    let mut writer = RowWriter::default();
    let rows: Vec<Row> = rows
        .into_iter()
        .map(|cells| {
            for cell in &cells {
                // An empty cell is a value that the source does not give.
                writer.push(if cell.is_empty() {
                    Value::Null
                } else {
                    Value::Text(cell)
                });
            }
            writer.finish()
        })
        .collect();
    sinks.start_set(&columns.map(str::to_owned))?;
    sinks.rows(0, &rows)?;
    sinks.finish()?;
    Ok(())
}

/// Writes each relation and each object of the schemas.
fn list(catalog: &Catalog, schema: Option<&str>, sinks: &mut Sinks<'_>) -> Result<(), Error> {
    let shown: Vec<&Schema> = match schema {
        Some(name) => catalog.schema(name).into_iter().collect(),
        None => catalog.schemas.iter().collect(),
    };
    let mut rows = Vec::new();
    for schema in shown {
        if schema.partial {
            sinks.notice(&text::describe_partial(&schema.name))?;
        }
        let name = &schema.name;
        // A Kafka consumer group is a relation of the catalog, so the list names its kind.
        let groups = schema.name == GROUPS;
        rows.extend(schema.relations.iter().map(|relation| {
            let kind = if groups {
                "group"
            } else {
                relation.kind.name()
            };
            [
                name.clone(),
                relation.name.clone(),
                kind.to_owned(),
                String::new(),
            ]
        }));
        rows.extend(schema.objects.iter().map(|object| {
            let kind = object.kind.name().to_owned();
            [
                name.clone(),
                object.name.clone(),
                kind,
                object.detail.clone(),
            ]
        }));
    }
    write_set(sinks, ["schema", "name", "kind", "detail"], rows)
}

/// Writes the fields of a Kafka topic, which come from its Schema Registry schemas.
fn fields(
    executor: &mut Executor,
    connection: ConnectionId,
    topic: RelationRef,
    output: ExportFormat,
) -> Result<(), Error> {
    executor.manager.load_columns(connection, topic);
    let (paths, notes) = executor.answer(|event| match event {
        ExecEvent::ColumnsLoaded { columns, notes, .. } => Some((columns, notes)),
        _ => None,
    })?;
    let paths = paths.map_err(Error::failed)?;
    let mut sinks = Sinks::new(
        Some(output),
        &executor.signals.stopped,
        &executor.stream_stopped,
    )?;
    if paths.is_empty() {
        sinks.notice(text::AGENT_KAFKA_NO_FIELDS)?;
    }
    let rows = paths.into_iter().enumerate().map(|(index, path)| {
        let detail = notes.get(index).map(|note| note.detail.clone());
        [path, detail.unwrap_or_default()]
    });
    write_set(&mut sinks, ["field", "detail"], rows)
}

/// Runs the query of each section of the structure tab, one result set for each.
fn sections(
    executor: &mut Executor,
    console: ConsoleId,
    dialect: Dialect,
    relation: &RelationRef,
    output: ExportFormat,
) -> Result<(), Error> {
    let mut sinks = Sinks::new(
        Some(output),
        &executor.signals.stopped,
        &executor.stream_stopped,
    )?;
    let mut context = Drain {
        manager: &executor.manager,
        events: &mut executor.events,
        console,
        stopped: &executor.signals.stopped,
    };
    for section in Section::sections(dialect) {
        let Some(sql) = structure_sql(dialect, Scope::Relation, relation, *section) else {
            continue;
        };
        sinks.notice(section.label())?;
        read_statements(&mut context, vec![sql], None, &mut sinks)?;
    }
    sinks.finish()?;
    Ok(())
}

/// Finds the objects whose DDL `describe --ddl` writes: one relation, or each object
/// with the name in one schema, such as the overloads of a function.
fn ddl_targets(catalog: &Catalog, schema: Option<&str>, name: &str) -> Vec<Target> {
    if let Some((schema, relation)) = catalog.relation(schema, name) {
        let found = RelationRef {
            schema: schema.name.clone(),
            relation: relation.name.clone(),
        };
        return vec![Target::relation(&found, relation.kind)];
    }
    let mut schemas: Vec<&Schema> = match schema {
        Some(name) => catalog.schema(name).into_iter().collect(),
        None => catalog.schemas.iter().collect(),
    };
    // The current schema has priority, as for a relation.
    schemas.sort_by_key(|schema| !catalog.is_current(schema));
    objects(&schemas, |found| found == name)
        .or_else(|| objects(&schemas, |found| found.eq_ignore_ascii_case(name)))
        .unwrap_or_default()
}

/// Returns the objects of the first schema that holds a match.
fn objects(schemas: &[&Schema], matches: impl Fn(&str) -> bool) -> Option<Vec<Target>> {
    schemas
        .iter()
        .map(|schema| {
            schema
                .objects
                .iter()
                .filter(|object| matches(&object.name))
                .map(|object| Target::object(&schema.name, object))
                .collect::<Vec<_>>()
        })
        .find(|targets| !targets.is_empty())
}

/// Writes the DDL of each target to standard output.
fn ddl(
    executor: &mut Executor,
    console: ConsoleId,
    dialect: Dialect,
    connection: &str,
    targets: &[Target],
) -> Result<(), Error> {
    let mut sinks = Sinks::new(None, &executor.signals.stopped, &executor.stream_stopped)?;
    let mut context = Drain {
        manager: &executor.manager,
        events: &mut executor.events,
        console,
        stopped: &executor.signals.stopped,
    };
    let mut texts = Vec::new();
    for target in targets {
        let statements =
            definition_sql(dialect, target).ok_or_else(|| Error::usage(text::DESCRIBE_NO_DDL))?;
        sinks.kept = Some(Vec::new());
        read_statements(
            &mut context,
            statements,
            Some(target.schema.clone()),
            &mut sinks,
        )?;
        let rows = sinks.kept.take().unwrap_or_default();
        texts.push(definition_text(dialect, target, connection, &rows).map_err(Error::failed)?);
    }
    let mut out = stdout_sink(&executor.signals.stopped, &executor.stream_stopped)?;
    out.write_all(texts.join("\n").as_bytes())?;
    out.flush()?;
    Ok(())
}

/// Runs the statements of one read until their end. With `schema`, the session reads
/// only that schema, so a name of that schema stays without it.
fn read_statements(
    context: &mut Drain<'_>,
    statements: Vec<String>,
    schema: Option<String>,
    sinks: &mut Sinks<'_>,
) -> Result<(), Error> {
    let execution = context.manager.run(
        context.console,
        statements,
        RunOptions {
            stream: true,
            only_schema: schema.is_some(),
            schema,
            ..RunOptions::default()
        },
    );
    let summary = drain(context, execution, false, false, None, sinks)?;
    if summary.signal {
        return Err(Error::failed(STOPPED));
    }
    if summary.failed() {
        return Err(explain(&summary, 1, false).into());
    }
    Ok(())
}
