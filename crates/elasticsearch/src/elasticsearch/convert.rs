//! Turns a JSON answer of the server into the columns and the rows of a grid. Each rule
//! keeps the text of the server: a field order, a number, and a string stay as they came.

use std::fmt;

use serde::Deserialize;
use serde::de::{Deserializer, MapAccess, Visitor};
use serde_json::value::RawValue;

use crate::text;
use sqln_rest_lang::elasticsearch::{
    AGGREGATIONS_ROW, COUNT_COLUMN, HIT_COLUMNS, Method, RESPONSE_COLUMN, Request, compact_json,
};

/// One cell of a grid.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Cell {
    Null,
    Text(String),
    Number(String),
}

/// The grid of one answer.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Table {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<Cell>>,
    /// The notes of the answer, such as the count of hits that the grid does not show.
    pub notes: Vec<String>,
    /// The documents of a `_bulk` that the server refused: the place and the reason.
    pub rejected: Vec<(usize, String)>,
    /// The documents that a `_bulk` saved.
    pub changed: Option<u64>,
    /// The cursor of the rows after the first page of a `_sql` request.
    pub cursor: Option<String>,
}

impl Table {
    fn new(columns: Vec<String>) -> Self {
        Self {
            columns,
            ..Self::default()
        }
    }
}

/// A JSON object that keeps the order of its keys and the text of its values.
struct Ordered(Vec<(String, Box<RawValue>)>);

impl<'de> Deserialize<'de> for Ordered {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct OrderedVisitor;

        impl<'de> Visitor<'de> for OrderedVisitor {
            type Value = Ordered;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a JSON object")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Ordered, A::Error> {
                let mut items = Vec::new();
                while let Some(item) = map.next_entry::<String, Box<RawValue>>()? {
                    items.push(item);
                }
                Ok(Ordered(items))
            }
        }

        deserializer.deserialize_map(OrderedVisitor)
    }
}

impl Ordered {
    fn get(&self, key: &str) -> Option<&RawValue> {
        self.0
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value.as_ref())
    }
}

/// Returns the cell of a JSON value: a string without its quotes, a number as its text,
/// and an object or an array as compact JSON.
pub fn cell(raw: &RawValue) -> Cell {
    let text = raw.get();
    match text.as_bytes().first() {
        Some(b'"') => Cell::Text(serde_json::from_str(text).unwrap_or_else(|_| text.to_owned())),
        Some(b'n') => Cell::Null,
        Some(b't' | b'f') => Cell::Text(text.to_owned()),
        Some(b'{' | b'[') => Cell::Text(compact_json(text)),
        _ => Cell::Number(text.to_owned()),
    }
}

fn is_scalar(raw: &RawValue) -> bool {
    !matches!(raw.get().as_bytes().first(), Some(b'{' | b'['))
}

#[derive(Deserialize)]
struct Hit {
    #[serde(rename = "_index", default)]
    index: Option<String>,
    #[serde(rename = "_id", default)]
    id: Option<String>,
    #[serde(rename = "_source", default)]
    source: Option<Box<RawValue>>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Total {
    Number(u64),
    Object {
        value: u64,
        #[serde(default)]
        relation: Option<String>,
    },
}

#[derive(Deserialize)]
struct HitList {
    #[serde(default)]
    total: Option<Total>,
    hits: Vec<Hit>,
}

/// The shards of an answer. A server can answer with only a part of them.
#[derive(Default, Deserialize)]
struct Shards {
    #[serde(default)]
    failed: u64,
}

impl Shards {
    fn note(&self) -> Option<String> {
        (self.failed > 0).then(|| text::elastic_failed_shards(self.failed))
    }
}

#[derive(Deserialize)]
struct Search {
    #[serde(default)]
    timed_out: bool,
    #[serde(rename = "_shards", default)]
    shards: Shards,
    hits: HitList,
    #[serde(default)]
    aggregations: Option<Box<RawValue>>,
}

/// The hits of a search, and one more row for its aggregations.
fn search(search: Search) -> Table {
    let mut table = Table::new(HIT_COLUMNS.iter().map(|name| (*name).to_owned()).collect());
    let text = |value: Option<String>| value.map_or(Cell::Null, Cell::Text);
    table.notes.extend(search.shards.note());
    if search.timed_out {
        table.notes.push(text::ELASTIC_TIMED_OUT.to_owned());
    }
    let shown = search.hits.hits.len();
    for hit in search.hits.hits {
        table.rows.push(vec![
            text(hit.index),
            text(hit.id),
            hit.source.map_or(Cell::Null, |source| cell(&source)),
        ]);
    }
    if let Some(aggregations) = search.aggregations {
        table.rows.push(vec![
            Cell::Null,
            Cell::Text(AGGREGATIONS_ROW.to_owned()),
            cell(&aggregations),
        ]);
    }
    let (total, at_least) = match search.hits.total {
        Some(Total::Number(value)) => (value, false),
        Some(Total::Object { value, relation }) => (value, relation.as_deref() == Some("gte")),
        None => (0, false),
    };
    if total > shown as u64 {
        table
            .notes
            .push(text::elastic_hits_note(shown, total, at_least));
    }
    table
}

#[derive(Deserialize)]
struct Column {
    name: String,
}

/// The columns and the rows of SQL, ES|QL, and PPL: `columns` with `rows` or `values`
/// on Elasticsearch, and `schema` with `datarows` on OpenSearch.
#[derive(Deserialize)]
pub struct SqlPage {
    #[serde(default, alias = "schema")]
    columns: Option<Vec<Column>>,
    #[serde(default, alias = "values", alias = "datarows")]
    rows: Option<Vec<Vec<Box<RawValue>>>>,
    /// The next page of an SQL answer.
    #[serde(default)]
    pub cursor: Option<String>,
    /// True for an ES|QL answer without a part of its data.
    #[serde(default)]
    is_partial: bool,
}

impl SqlPage {
    /// Returns the names of the columns. A later page of a cursor has none.
    pub fn columns(&self) -> Option<Vec<String>> {
        self.columns
            .as_ref()
            .map(|columns| columns.iter().map(|column| column.name.clone()).collect())
    }

    /// Takes the rows of the page.
    pub fn take_rows(&mut self) -> Vec<Vec<Cell>> {
        self.rows
            .take()
            .unwrap_or_default()
            .iter()
            .map(|row| row.iter().map(|value| cell(value)).collect())
            .collect()
    }

    fn is_table(&self) -> bool {
        self.columns.is_some() && self.rows.is_some()
    }
}

/// Reads one page of an SQL answer.
pub fn sql_page(body: &[u8]) -> Option<SqlPage> {
    serde_json::from_slice::<SqlPage>(body)
        .ok()
        .filter(|page| page.rows.is_some())
}

/// One field of a mapping: its path, its type, and its index.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Field {
    pub name: String,
    pub kind: String,
    pub index: String,
}

/// Adds the fields of the `properties` of a mapping. An object gives its fields with
/// its path before their names, and a multi-field gives `name.sub`.
fn add_fields(prefix: &str, properties: &serde_json::Value, index: &str, fields: &mut Vec<Field>) {
    let Some(properties) = properties.as_object() else {
        return;
    };
    for (name, definition) in properties {
        let path = if prefix.is_empty() {
            name.clone()
        } else {
            format!("{prefix}.{name}")
        };
        if let Some(inner) = definition.get("properties") {
            add_fields(&path, inner, index, fields);
            continue;
        }
        let kind = definition
            .get("type")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("object");
        fields.push(Field {
            name: path.clone(),
            kind: kind.to_owned(),
            index: index.to_owned(),
        });
        if let Some(subfields) = definition
            .get("fields")
            .and_then(serde_json::Value::as_object)
        {
            for (sub, definition) in subfields {
                let kind = definition
                    .get("type")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("object");
                fields.push(Field {
                    name: format!("{path}.{sub}"),
                    kind: kind.to_owned(),
                    index: index.to_owned(),
                });
            }
        }
    }
}

/// Reads the fields of the answer of `GET /<index>/_mapping`, index by index.
pub fn mapping_fields(body: &[u8]) -> Option<Vec<Field>> {
    let value: serde_json::Value = serde_json::from_slice(body).ok()?;
    let mut fields = Vec::new();
    for (index, entry) in value.as_object()? {
        if let Some(properties) = entry
            .get("mappings")
            .and_then(|mappings| mappings.get("properties"))
        {
            add_fields("", properties, index, &mut fields);
        }
    }
    Some(fields)
}

fn mapping(fields: Vec<Field>) -> Table {
    let mut table = Table::new(vec![
        "name".to_owned(),
        "type".to_owned(),
        "index".to_owned(),
    ]);
    table.rows = fields
        .into_iter()
        .map(|field| {
            vec![
                Cell::Text(field.name),
                Cell::Text(field.kind),
                Cell::Text(field.index),
            ]
        })
        .collect();
    table
}

/// A list of objects with scalar values, such as the answer of `_cat`. The keys of all
/// objects are the columns, in the order of their first place.
fn flat_list(body: &[u8]) -> Option<Table> {
    let items: Vec<Ordered> = serde_json::from_slice(body).ok()?;
    if items.is_empty()
        || items
            .iter()
            .any(|item| item.0.iter().any(|(_, value)| !is_scalar(value)))
    {
        return None;
    }
    let mut columns: Vec<String> = Vec::new();
    for item in &items {
        for (name, _) in &item.0 {
            if !columns.contains(name) {
                columns.push(name.clone());
            }
        }
    }
    let rows = items
        .iter()
        .map(|item| {
            columns
                .iter()
                .map(|name| item.get(name).map_or(Cell::Null, cell))
                .collect()
        })
        .collect();
    Some(Table {
        rows,
        ..Table::new(columns)
    })
}

#[derive(Deserialize)]
struct BulkItem {
    #[serde(default)]
    error: Option<serde_json::Value>,
}

#[derive(Deserialize)]
struct Bulk {
    errors: bool,
    items: Vec<std::collections::BTreeMap<String, BulkItem>>,
}

/// Returns the text of an error object: its type and its reason.
pub fn reason(error: &serde_json::Value) -> String {
    let kind = error.get("type").and_then(serde_json::Value::as_str);
    let reason = error
        .get("reason")
        .and_then(serde_json::Value::as_str)
        .or_else(|| error.as_str());
    match (kind, reason) {
        (Some(kind), Some(reason)) => format!("{kind}: {reason}"),
        (None, Some(reason)) => reason.to_owned(),
        (Some(kind), None) => kind.to_owned(),
        (None, None) => error.to_string(),
    }
}

/// Reads the documents that a `_bulk` saved and the ones that it refused.
fn bulk(body: &[u8]) -> Option<(u64, Vec<(usize, String)>)> {
    let bulk: Bulk = serde_json::from_slice(body).ok()?;
    let mut rejected = Vec::new();
    for (place, item) in bulk.items.iter().enumerate() {
        if let Some(error) = item.values().find_map(|item| item.error.as_ref()) {
            rejected.push((place, reason(error)));
        }
    }
    if !bulk.errors {
        rejected.clear();
    }
    let saved = bulk.items.len().saturating_sub(rejected.len()) as u64;
    Some((saved, rejected))
}

/// One row with the whole answer: compact JSON, or one row for each line of a text.
fn whole(body: &[u8]) -> Table {
    let mut table = Table::new(vec![RESPONSE_COLUMN.to_owned()]);
    if let Ok(raw) = serde_json::from_slice::<Box<RawValue>>(body) {
        table.rows.push(vec![cell(&raw)]);
        return table;
    }
    let text = String::from_utf8_lossy(body);
    table.rows = text
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| vec![Cell::Text(line.to_owned())])
        .collect();
    table
}

/// Returns true when the request names an endpoint, such as `_mapping`.
fn has_endpoint(request: &Request, endpoint: &str) -> bool {
    request.segments().contains(&endpoint)
}

/// Turns the answer of a request into a grid. `status` serves `HEAD`, which has no body.
pub fn response(request: &Request, status: u16, body: &[u8]) -> Table {
    if request.method == Method::Head {
        return Table {
            rows: vec![vec![Cell::Number(status.to_string())]],
            ..Table::new(vec!["status".to_owned()])
        };
    }
    if request.method == Method::Get
        && (has_endpoint(request, "_mapping") || has_endpoint(request, "_mappings"))
        && let Some(fields) = mapping_fields(body)
    {
        return mapping(fields);
    }
    if let Ok(found) = serde_json::from_slice::<Search>(body) {
        return search(found);
    }
    if let Some(mut page) = serde_json::from_slice::<SqlPage>(body)
        .ok()
        .filter(SqlPage::is_table)
    {
        let mut table = Table::new(page.columns().unwrap_or_default());
        table.rows = page.take_rows();
        table.cursor = page.cursor.take();
        if page.is_partial {
            table.notes.push(text::ELASTIC_PARTIAL.to_owned());
        }
        if table.cursor.is_some() {
            table.notes.push(text::ELASTIC_FIRST_PAGE.to_owned());
        }
        return table;
    }
    if has_endpoint(request, "_bulk")
        && let Some((saved, rejected)) = bulk(body)
    {
        let mut table = whole(body);
        if !rejected.is_empty() {
            table.notes.push(text::elastic_bulk_rejected(
                rejected.len(),
                saved as usize + rejected.len(),
            ));
        }
        table.changed = Some(saved);
        table.rejected = rejected;
        return table;
    }
    if let Ok(object) = serde_json::from_slice::<Ordered>(body)
        && let Some(count) = object.get(COUNT_COLUMN)
        && let Some(shards) = object.get("_shards")
    {
        let shards: Shards = serde_json::from_str(shards.get()).unwrap_or_default();
        return Table {
            rows: vec![vec![cell(count)]],
            notes: shards.note().into_iter().collect(),
            ..Table::new(vec![COUNT_COLUMN.to_owned()])
        };
    }
    flat_list(body).unwrap_or_else(|| whole(body))
}
