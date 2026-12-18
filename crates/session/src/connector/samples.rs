//! Turns a JSON answer into the columns and the rows of a grid. Each rule keeps the text
//! of the server: a number and a string stay as they came.

use std::collections::{BTreeSet, HashMap, HashSet};

use serde_json::{Map, Value};

use super::api::Data;
use super::{ErrorKind, ExecError, check_stop};
use crate::catalog::{ColumnNote, Relation, RelationKind, Schema};
use crate::chart::ChartHint;
use crate::grid::{Row as GridRow, RowWriter, Value as CellValue};
use crate::message::MessageLevel;
use crate::sink::{Flow, ResultSink};
use crate::sql::window::rfc3339;

/// One cell of a grid.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Cell {
    Null,
    Text(String),
    Number(String),
}

impl Cell {
    /// The cell of a JSON value. A composite value stays as compact JSON.
    pub fn of(value: &Value) -> Self {
        match value {
            Value::Null => Cell::Null,
            Value::Bool(value) => Cell::Text(value.to_string()),
            Value::Number(value) => Cell::Number(value.to_string()),
            Value::String(value) => Cell::Text(value.clone()),
            value => Cell::Text(value.to_string()),
        }
    }

    /// The text of the cell: empty for `NULL`.
    pub fn as_str(&self) -> &str {
        match self {
            Cell::Null => "",
            Cell::Text(text) | Cell::Number(text) => text,
        }
    }
}

/// The columns and rows of one answer. The iterator builds only one row at a time.
pub struct Grid<'a> {
    pub columns: Vec<String>,
    pub rows: Box<dyn Iterator<Item = Vec<Cell>> + Send + 'a>,
    /// What the answer tells about the chart of the grid.
    pub chart: Option<ChartHint>,
}

/// A row of a REST answer before its columns are known: the name and the value of each
/// field. A list item repeats the fields of its parent.
pub type Row<'a> = Vec<(String, &'a Value)>;
pub type Rows<'a> = Box<dyn Iterator<Item = Row<'a>> + Send + 'a>;

/// The cell of a sample value. A native histogram stays as compact JSON text.
fn sample_value(value: &Value) -> Cell {
    match value.as_str() {
        Some(text) if text.parse::<f64>().is_ok_and(f64::is_finite) => {
            Cell::Number(text.to_owned())
        }
        _ => Cell::of(value),
    }
}

fn pair(value: &Value) -> Option<(f64, &Value)> {
    let [time, value] = value.as_array()?.as_slice() else {
        return None;
    };
    Some((time.as_f64()?, value))
}

fn pairs<'a>(item: &'a Value, name: &str) -> impl Iterator<Item = (f64, &'a Value)> + use<'a> {
    item.get(name)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(pair)
}

fn sample_cells(time: f64, value: &Value) -> [Cell; 2] {
    [Cell::Text(rfc3339(time)), sample_value(value)]
}

/// The names of the label columns of samples in alphabetical order.
pub fn label_names<'a>(labels: impl IntoIterator<Item = &'a str>) -> Vec<&'a str> {
    let mut names: Vec<_> = labels
        .into_iter()
        .filter(|name| *name != "__name__")
        .collect();
    names.sort_unstable();
    names.dedup();
    names
}

/// Builds a grid of samples in series order: a matrix, a vector, a scalar, or a string.
/// Each series keeps its time order. The columns are `__name__`, the other labels in
/// alphabetical order, `time`, and `value`. `None` when the answer holds no samples.
pub fn query(data: &Value) -> Option<Grid<'_>> {
    let result = data.get("result")?;
    let matrix = match data.get("resultType")?.as_str()? {
        "matrix" => true,
        "vector" => false,
        "scalar" | "string" => {
            let (time, value) = pair(result)?;
            return Some(Grid {
                columns: vec!["time".to_owned(), "value".to_owned()],
                rows: Box::new(std::iter::once_with(move || {
                    sample_cells(time, value).into()
                })),
                chart: Some(ChartHint::Series {
                    time: 0,
                    value: 1,
                    labels: Vec::new(),
                    instant: true,
                }),
            });
        }
        _ => return None,
    };
    let series = result.as_array()?;
    let labels: BTreeSet<&str> = series
        .iter()
        .filter_map(|item| item.get("metric")?.as_object())
        .flat_map(|metric| metric.keys().map(String::as_str))
        .collect();
    let mut keys = vec!["__name__"];
    keys.extend(label_names(labels));
    let columns = keys
        .iter()
        .copied()
        .chain(["time", "value"])
        .map(str::to_owned)
        .collect();
    let chart = Some(ChartHint::Series {
        time: keys.len(),
        value: keys.len() + 1,
        labels: (0..keys.len()).collect(),
        instant: !matrix,
    });
    let keys = std::sync::Arc::new(keys);
    let rows = Box::new(series.iter().flat_map(move |item| {
        let keys = keys.clone();
        let metric = item.get("metric");
        let mut values = pairs(item, "values").peekable();
        let mut histograms = pairs(item, "histograms").peekable();
        let mut instant = item
            .get("value")
            .or_else(|| item.get("histogram"))
            .and_then(pair);
        std::iter::from_fn(move || {
            let (time, value) = if matrix {
                match (values.peek(), histograms.peek()) {
                    (Some((left, _)), Some((right, _))) if right < left => histograms.next(),
                    (Some(_), _) => values.next(),
                    _ => histograms.next(),
                }
            } else {
                instant.take()
            }?;
            let mut row: Vec<_> = keys
                .iter()
                .map(|key| {
                    metric
                        .and_then(|metric| metric.get(key))
                        .map_or(Cell::Null, Cell::of)
                })
                .collect();
            row.extend(sample_cells(time, value));
            Some(row)
        })
    }));
    Some(Grid {
        columns,
        rows,
        chart,
    })
}

/// Builds a grid from the rows of fields. A cell with no field is `NULL`. Without
/// columns, the grid has the one column `value`.
pub fn grid(columns: Vec<String>, rows: Rows<'_>) -> Grid<'_> {
    let mut columns = columns;
    if columns.is_empty() {
        columns.push("value".to_owned());
    }
    let names = columns.clone();
    Grid {
        columns,
        rows: Box::new(rows.map(move |row| {
            let mut cells = HashMap::new();
            for (name, value) in row {
                cells.entry(name).or_insert(value);
            }
            names
                .iter()
                .map(|name| cells.remove(name).map_or(Cell::Null, Cell::of))
                .collect()
        })),
        chart: None,
    }
}

/// A list of items of an answer of an API: the rules of a ruler, the targets, or the
/// alerts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum List {
    Targets,
    Rules,
    Alerts,
}

/// One item of a list, with its group when a ruler lists the rules in groups.
pub struct Item<'a> {
    pub fields: &'a Map<String, Value>,
    pub group: Option<&'a Map<String, Value>>,
}

impl Item<'_> {
    /// The prefix of the fields of a rule in a group.
    pub fn prefix(&self) -> &'static str {
        if self.group.is_some() { "rules." } else { "" }
    }

    /// The rows of the item: one row by object of a list field, with the fields of the group.
    pub fn rows<'a>(self) -> Rows<'a>
    where
        Self: 'a,
    {
        let Some(group) = self.group else {
            return object(self.fields, "", None);
        };
        Box::new(object(group, "", Some("rules")).flat_map(move |parent| {
            object(self.fields, self.prefix(), None).map(move |child| {
                let mut row = parent.clone();
                row.extend(child);
                row
            })
        }))
    }
}

/// Builds the grid of a REST answer. An item filter selects the rows of one item of a
/// list, and it does not change the columns.
pub fn rest<'a>(
    data: &'a Value,
    item: Option<(List, &str)>,
    check: impl Fn() -> Result<(), ExecError>,
) -> Result<Grid<'a>, ExecError> {
    check()?;
    let Some((list, name)) = item else {
        return plain(data, check);
    };
    let mut columns = Columns::default();
    let mut selected = None;
    for (candidate, item) in items(data, list) {
        if let Some(group) = item.group {
            columns.object(group, "", Some("rules"), &check)?;
        }
        columns.object(item.fields, item.prefix(), None, &check)?;
        if candidate == name {
            selected = Some(item);
        }
    }
    check()?;
    let rows = selected.map_or_else(|| Box::new(std::iter::empty()) as Rows<'_>, Item::rows);
    Ok(grid(std::mem::take(&mut columns.names), rows))
}

/// A grid with all the fields of the answer.
fn plain(data: &Value, check: impl Fn() -> Result<(), ExecError>) -> Result<Grid<'_>, ExecError> {
    check()?;
    if data.is_null() {
        return Ok(whole(data.to_string()));
    }
    let mut columns = Columns::default();
    let rows = sparse(data, &mut columns, &check)?;
    Ok(grid(std::mem::take(&mut columns.names), rows))
}

/// A grid with one row and the column `response`.
pub fn whole(text: String) -> Grid<'static> {
    Grid {
        columns: vec!["response".to_owned()],
        rows: Box::new(std::iter::once(vec![Cell::Text(text)])),
        chart: None,
    }
}

fn objects(value: Option<&Value>) -> impl Iterator<Item = &Map<String, Value>> {
    value
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_object)
}

/// Gives the catalog and the item lookup the same names, including duplicate suffixes.
pub fn items(data: &Value, list: List) -> impl Iterator<Item = (String, Item<'_>)> {
    let entries: Box<dyn Iterator<Item = Item<'_>> + Send> = match list {
        List::Rules => Box::new(objects(data.get("groups")).flat_map(|group| {
            objects(group.get("rules")).map(move |fields| Item {
                fields,
                group: Some(group),
            })
        })),
        List::Targets | List::Alerts => {
            let key = if list == List::Targets {
                "activeTargets"
            } else {
                "alerts"
            };
            Box::new(objects(data.get(key)).map(|fields| Item {
                fields,
                group: None,
            }))
        }
    };
    let mut used = HashSet::new();
    let mut next_suffix = HashMap::new();
    entries.filter_map(move |item| {
        let base = match list {
            List::Rules => item.fields.get("name")?.as_str()?.to_owned(),
            List::Targets | List::Alerts => {
                let label = |key| {
                    item.fields
                        .get("labels")
                        .and_then(|labels| labels.get(key))
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                };
                let key = if list == List::Targets {
                    "job"
                } else {
                    "alertname"
                };
                let (name, instance) = (label(key), label("instance"));
                if name.is_empty() && instance.is_empty() {
                    return None;
                }
                format!("{name}/{instance}")
            }
        };
        if used.insert(base.clone()) {
            return Some((base, item));
        }
        let suffix = next_suffix.entry(base.clone()).or_insert(2);
        loop {
            let name = format!("{base}-{suffix}");
            *suffix += 1;
            if used.insert(name.clone()) {
                return Some((name, item));
            }
        }
    })
}

/// The columns of the rows of an answer, in the order of their first field.
#[derive(Default)]
pub struct Columns {
    pub names: Vec<String>,
    seen: HashSet<String>,
}

impl Columns {
    pub fn add(&mut self, name: String) {
        if self.seen.insert(name.clone()) {
            self.names.push(name);
        }
    }

    /// Adds each field of an object and of its nested objects once, without copying
    /// its values or building output rows.
    pub fn object(
        &mut self,
        map: &Map<String, Value>,
        prefix: &str,
        skip: Option<&str>,
        check: &impl Fn() -> Result<(), ExecError>,
    ) -> Result<(), ExecError> {
        check()?;
        let layout = layout(map, prefix, skip, check)?;
        for (name, _) in layout.fields {
            check()?;
            self.add(name);
        }
        for (prefix, items) in layout.lists {
            for item in items.iter().filter_map(Value::as_object) {
                self.object(item, &prefix, None, check)?;
            }
        }
        Ok(())
    }
}

fn sparse<'a>(
    data: &'a Value,
    columns: &mut Columns,
    check: &impl Fn() -> Result<(), ExecError>,
) -> Result<Rows<'a>, ExecError> {
    // Remove the list name only when there are no other fields to keep.
    if let Some(items) = data.as_array().or_else(|| {
        data.as_object()
            .filter(|map| map.len() == 1)?
            .values()
            .next()?
            .as_array()
    }) && object_list(items, check)?
    {
        for item in items.iter().filter_map(Value::as_object) {
            columns.object(item, "", None, check)?;
        }
        return Ok(Box::new(
            items
                .iter()
                .filter_map(Value::as_object)
                .flat_map(|item| object(item, "", None)),
        ));
    }
    Ok(match data {
        Value::Array(items) => {
            columns.add("value".to_owned());
            Box::new(items.iter().map(|item| vec![("value".to_owned(), item)]))
        }
        Value::Object(map) => {
            columns.object(map, "", None, check)?;
            object(map, "", None)
        }
        _ => {
            columns.add("value".to_owned());
            Box::new(std::iter::once(vec![("value".to_owned(), data)]))
        }
    })
}

struct Layout<'a> {
    fields: Row<'a>,
    lists: Vec<(String, &'a [Value])>,
}

/// Escapes field names so a literal dot cannot match a nested field.
fn field_name(prefix: &str, key: &str) -> String {
    let mut name = String::with_capacity(prefix.len() + key.len());
    name.push_str(prefix);
    for c in key.chars() {
        if matches!(c, '.' | '\\') {
            name.push('\\');
        }
        name.push(c);
    }
    name
}

fn layout<'a, E>(
    map: &'a Map<String, Value>,
    prefix: &str,
    skip: Option<&str>,
    check: &impl Fn() -> Result<(), E>,
) -> Result<Layout<'a>, E> {
    let mut fields = Vec::new();
    let mut lists = Vec::new();
    for (key, value) in map {
        check()?;
        if skip == Some(key.as_str()) {
            continue;
        }
        let mut name = field_name(prefix, key);
        match value {
            Value::Array(items) if object_list(items, check)? => {
                name.push('.');
                lists.push((name, items.as_slice()));
            }
            Value::Object(inner) if !inner.is_empty() => {
                name.push('.');
                for (field, value) in inner {
                    check()?;
                    fields.push((field_name(&name, field), value));
                }
            }
            _ => fields.push((name, value)),
        }
    }
    Ok(Layout { fields, lists })
}

/// The rows of an object. Each item of a list of objects keeps the fields of its parent.
pub fn object<'a>(map: &'a Map<String, Value>, prefix: &str, skip: Option<&str>) -> Rows<'a> {
    let Ok(Layout { fields, lists }) =
        layout(
            map,
            prefix,
            skip,
            &|| Ok::<(), std::convert::Infallible>(()),
        );
    if lists.is_empty() {
        return Box::new(std::iter::once(fields));
    }
    Box::new(lists.into_iter().flat_map(move |(prefix, items)| {
        let fields = fields.clone();
        items
            .iter()
            .filter_map(Value::as_object)
            .flat_map(move |item| object(item, &prefix, None))
            .map(move |child| {
                let mut row = fields.clone();
                row.extend(child);
                row
            })
    }))
}

/// Returns true for a list with objects only.
fn object_list<E>(items: &[Value], check: &impl Fn() -> Result<(), E>) -> Result<bool, E> {
    for item in items {
        check()?;
        if !item.is_object() {
            return Ok(false);
        }
    }
    Ok(!items.is_empty())
}

/// Builds one row of the grid from its cells.
pub fn row(cells: &[Cell]) -> GridRow {
    let mut writer = RowWriter::default();
    for cell in cells {
        writer.push(match cell {
            Cell::Null => CellValue::Null,
            Cell::Text(text) => CellValue::Text(text),
            Cell::Number(text) => CellValue::Number(text),
        });
    }
    writer.finish()
}

/// Writes the warnings and the infos of an answer as notices, and returns its `data`.
pub async fn report(data: Data, sink: &mut ResultSink) -> Value {
    for text in data.warnings {
        sink.notice(MessageLevel::Warning, text).await;
    }
    for text in data.infos {
        sink.notice(MessageLevel::Info, text).await;
    }
    data.value
}

/// Sets the columns of the grid, then writes its rows.
pub async fn push(sink: &mut ResultSink, grid: Grid<'_>) -> Result<(), ExecError> {
    sink.set_chart_hint(grid.chart);
    sink.set_columns(grid.columns).await;
    for cells in grid.rows {
        check_stop(sink)?;
        if sink.push(row(&cells)).await != Flow::Continue {
            break;
        }
    }
    Ok(())
}

/// The strings of a list answer, such as the names of the labels.
pub fn strings(value: &Value) -> Vec<String> {
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(ToOwned::to_owned)
        .collect()
}

/// A relation without columns: they arrive when the user opens it.
pub fn relation(name: String, kind: RelationKind) -> Relation {
    Relation {
        name,
        kind,
        ..Relation::default()
    }
}

/// The relations of a list of names, such as the answer of a label endpoint.
pub fn named_relations(value: &Value, kind: RelationKind) -> Vec<Relation> {
    strings(value)
        .into_iter()
        .map(|name| relation(name, kind))
        .collect()
}

/// A schema with relations and no other objects.
pub fn schema(name: &str, relations: Vec<Relation>) -> Schema {
    Schema {
        name: name.to_owned(),
        relations,
        ..Schema::default()
    }
}

/// The columns of the rows of one item of a list, with the first value of each column
/// as the note of the column. `missing` is the text of the error when the list has no
/// item with that name.
pub fn fields(
    data: &Value,
    item: (List, &str),
    missing: &'static str,
) -> Result<(Vec<String>, Vec<ColumnNote>), ExecError> {
    let Grid { columns, rows, .. } = rest(data, Some(item), || Ok(()))?;
    let mut rows = rows.peekable();
    if rows.peek().is_none() {
        return Err(ExecError::with_kind(ErrorKind::Syntax, missing));
    }
    let mut notes = vec![
        ColumnNote {
            detail: String::new(),
            values: Vec::new(),
            comment: String::new(),
            primary: false,
        };
        columns.len()
    ];
    for row in rows {
        for (note, cell) in notes.iter_mut().zip(row) {
            if note.detail.is_empty() {
                note.detail.push_str(cell.as_str());
            }
        }
        if notes.iter().all(|note| !note.detail.is_empty()) {
            break;
        }
    }
    Ok((columns, notes))
}
