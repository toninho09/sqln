//! Turns a JSON answer of the server into the columns and the rows of a grid. Each rule
//! keeps the text of the server: a number and a string stay as they came.

use serde_json::{Map, Value};

use std::collections::{BTreeSet, HashMap, HashSet};

use crate::connector::ExecError;
use crate::sql::prometheus::window::rfc3339;
use crate::text;

/// One cell of a grid.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Cell {
    Null,
    Text(String),
    Number(String),
}

impl Cell {
    /// The cell of a JSON value. A composite value stays as compact JSON.
    fn of(value: &Value) -> Self {
        match value {
            Value::Null => Cell::Null,
            Value::Bool(value) => Cell::Text(value.to_string()),
            Value::Number(value) => Cell::Number(value.to_string()),
            Value::String(value) => Cell::Text(value.clone()),
            value => Cell::Text(value.to_string()),
        }
    }

    /// The text of the cell: empty for `NULL`.
    pub(super) fn as_str(&self) -> &str {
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
}

/// Returns true for the path of a query endpoint.
pub(super) fn is_query(path: &str) -> bool {
    matches!(
        path.trim_start_matches('/').split('?').next().unwrap_or(""),
        "api/v1/query" | "api/v1/query_range"
    )
}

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

/// Builds a grid of samples in series order. Each series keeps its time order.
pub fn query(data: &Value) -> Result<Grid<'_>, ExecError> {
    samples(data).ok_or_else(|| ExecError::new(text::PROMETHEUS_BAD_ANSWER))
}

fn samples(data: &Value) -> Option<Grid<'_>> {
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
            });
        }
        _ => return None,
    };
    let series = result.as_array()?;
    let labels: BTreeSet<&str> = series
        .iter()
        .filter_map(|item| item.get("metric")?.as_object())
        .flat_map(|metric| metric.keys().map(String::as_str))
        .filter(|name| *name != "__name__")
        .collect();
    let mut keys = vec!["__name__"];
    keys.extend(labels);
    let columns = keys
        .iter()
        .copied()
        .chain(["time", "value"])
        .map(str::to_owned)
        .collect();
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
    Some(Grid { columns, rows })
}

type Row<'a> = Vec<(String, &'a Value)>;
type Rows<'a> = Box<dyn Iterator<Item = Row<'a>> + Send + 'a>;

/// Builds the grid of a REST answer. An item filter does not change the columns.
pub fn rest<'a>(
    data: &'a Value,
    item: Option<(List, &str)>,
    check: impl Fn() -> Result<(), ExecError>,
) -> Result<Grid<'a>, ExecError> {
    check()?;
    let mut columns = Columns::default();
    let rows = if let Some((list, name)) = item {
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
        selected.map_or_else(|| Box::new(std::iter::empty()) as Rows<'_>, Item::rows)
    } else {
        sparse(data, &mut columns, &check)?
    };
    check()?;
    if columns.names.is_empty() && data.is_null() && item.is_none() {
        return Ok(whole(data.to_string()));
    }
    let mut columns = columns.names;
    if columns.is_empty() {
        columns.push("value".to_owned());
    }
    let names = columns.clone();
    Ok(Grid {
        columns,
        rows: Box::new(rows.map(move |row| {
            let mut cells = std::collections::HashMap::new();
            for (name, value) in row {
                cells.entry(name).or_insert(value);
            }
            names
                .iter()
                .map(|name| cells.remove(name).map_or(Cell::Null, Cell::of))
                .collect()
        })),
    })
}

#[derive(Default)]
struct Columns {
    names: Vec<String>,
    seen: HashSet<String>,
}

impl Columns {
    fn add(&mut self, name: String) {
        if self.seen.insert(name.clone()) {
            self.names.push(name);
        }
    }

    /// Visits each field once without copying its value or building output rows.
    fn object(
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
        Value::Null => Box::new(std::iter::empty()),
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

/// Each list item keeps the fields of its parent.
fn object<'a>(map: &'a Map<String, Value>, prefix: &str, skip: Option<&str>) -> Rows<'a> {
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

/// Expands only lists that contain objects and no other values.
fn object_list<E>(items: &[Value], check: &impl Fn() -> Result<(), E>) -> Result<bool, E> {
    for item in items {
        check()?;
        if !item.is_object() {
            return Ok(false);
        }
    }
    Ok(!items.is_empty())
}

pub(super) fn whole(text: String) -> Grid<'static> {
    Grid {
        columns: vec!["response".to_owned()],
        rows: Box::new(std::iter::once(vec![Cell::Text(text)])),
    }
}

/// One of the lists of the explorer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum List {
    Targets,
    Rules,
    Alerts,
}

/// The item of a list request: `name=<item>` on the path of a list.
pub fn item_of(path: &str) -> Option<(List, String)> {
    let Ok(url) = reqwest::Url::parse("http://server").and_then(|url| url.join(path)) else {
        return None;
    };
    let list = match url.path().trim_end_matches('/') {
        "/api/v1/targets" => List::Targets,
        "/api/v1/rules" => List::Rules,
        "/api/v1/alerts" => List::Alerts,
        _ => return None,
    };
    let item = url
        .query_pairs()
        .find(|(name, _)| name == "name")
        .map(|(_, item)| item.into_owned())
        .filter(|item| !item.is_empty())?;
    Some((list, item))
}

pub(super) struct Item<'a> {
    pub fields: &'a Map<String, Value>,
    group: Option<&'a Map<String, Value>>,
}

impl<'a> Item<'a> {
    fn prefix(&self) -> &'static str {
        if self.group.is_some() { "rules." } else { "" }
    }

    fn rows(self) -> Rows<'a> {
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

fn objects(value: Option<&Value>) -> impl Iterator<Item = &Map<String, Value>> {
    value
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_object)
}

/// Gives the catalog and the item lookup the same names, including duplicate suffixes.
pub(super) fn items(data: &Value, list: List) -> impl Iterator<Item = (String, Item<'_>)> {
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
