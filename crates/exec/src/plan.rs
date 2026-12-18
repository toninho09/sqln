//! The plan of one statement: the `EXPLAIN` text of each database, and the tree of its
//! nodes for the results grid.

use std::collections::HashMap;

use serde_json::Value as Json;
use unicode_width::UnicodeWidthStr;

use crate::dialect::features;
use crate::grid::{ResultTable, Row, RowWriter, Value};
use crate::sql::{self, Dialect, TokenKind};
use crate::text;

/// The cells of the bar in the `Share` column.
const BAR_CELLS: usize = 10;
/// The spaces of one level in the plan text of MySQL.
const MYSQL_INDENT: usize = 4;
/// The least share of the work that makes a node `hot`.
const HOT_SHARE: f64 = 0.3;
/// The rows that a full scan reads before the plan calls it `seq scan`.
const SEQ_SCAN_ROWS: f64 = 10_000.0;
/// The factor between the estimate and the real rows that makes `estimate off`.
const ESTIMATE_FACTOR: f64 = 10.0;
/// The rows that the larger side must have, so a small count does not raise the hint.
const ESTIMATE_MIN_ROWS: f64 = 100.0;
/// The fields of a PostgreSQL node that explain what the node does.
const POSTGRES_DETAILS: [&str; 8] = [
    "Index Cond",
    "Hash Cond",
    "Merge Cond",
    "Join Filter",
    "Filter",
    "Recheck Cond",
    "Sort Key",
    "Group Key",
];

/// The plan of a source: the text before the statement, and the form of the answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlanSyntax {
    pub explain: &'static str,
    /// The text that also runs the statement, or `None` when the source cannot do it.
    pub analyze: Option<&'static str>,
    pub format: PlanFormat,
}

/// The form of the plan that a database returns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlanFormat {
    /// One JSON document, as `EXPLAIN (FORMAT JSON)` of PostgreSQL.
    PostgresJson,
    /// One text tree, as `EXPLAIN FORMAT=TREE` of MySQL.
    MySqlTree,
    /// One row for each node, as `EXPLAIN QUERY PLAN` of SQLite.
    SqliteRows,
}

/// The plan that one execution of a console asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Explain {
    pub dialect: Dialect,
    prefix: &'static str,
}

impl Explain {
    /// Returns `None` for a source without this plan. With `analyze`, the database runs
    /// the statement. SQLite cannot do this, and Redis has no plan.
    pub fn new(dialect: Dialect, analyze: bool) -> Option<Self> {
        let plan = features(dialect).catalog_sql()?.plan();
        let prefix = if analyze { plan.analyze? } else { plan.explain };
        Some(Self { dialect, prefix })
    }

    /// Returns the text that the database receives.
    pub fn wrap(&self, statement: &str) -> String {
        format!("{}{statement}", self.prefix)
    }

    /// Returns the bytes before the statement. An error position must skip them.
    pub fn prefix_len(&self) -> usize {
        self.prefix.len()
    }
}

/// One step of a plan.
#[derive(Clone, Debug, Default, PartialEq)]
struct Node {
    depth: usize,
    name: String,
    object: Option<String>,
    /// The estimate of this node and of the nodes under it.
    cost: Option<f64>,
    rows: Option<f64>,
    /// The milliseconds of all the loops of this node and of the nodes under it.
    time: Option<f64>,
    actual_rows: Option<f64>,
    loops: Option<f64>,
    detail: Option<String>,
    /// The rows that a filter of the node threw away.
    removed: Option<f64>,
    /// The shared blocks that the node found in the cache, and the ones that it read.
    buffers: Option<(f64, f64)>,
    /// True for a node that reads the whole table.
    scan: bool,
}

/// What a reader finds in the text of a database.
struct Reading {
    nodes: Vec<Node>,
    /// The time of the whole statement, when the database reports it.
    time: Option<f64>,
}

/// One step of a plan, for the profile that compares two runs.
#[derive(Clone, Debug, PartialEq)]
pub struct PlanNode {
    pub depth: usize,
    pub name: String,
    pub object: Option<String>,
}

/// A plan, ready for the grid.
#[derive(Debug)]
pub struct PlanView {
    /// The steps of the tree, in the order of the rows.
    pub nodes: Vec<PlanNode>,
    pub columns: Vec<String>,
    pub rows: Vec<Row>,
    pub summary: String,
    /// The width of the tree. The first column holds the main text of a plan, so it
    /// does not stop at the width of a normal column.
    pub tree_width: usize,
}

/// One column of the grid. A column without a value stays out.
struct Column {
    title: &'static str,
    number: bool,
    cells: Vec<Option<String>>,
}

/// Builds the grid of a plan from the rows of the database. It returns `None` for a
/// text that this module cannot read.
pub fn plan_view(dialect: Dialect, raw: &ResultTable) -> Option<PlanView> {
    let first_cell = || raw.rows.first()?.get(0).map(Value::full_text);
    let reading = match features(dialect).catalog_sql()?.plan().format {
        PlanFormat::PostgresJson => read_postgres(&first_cell()?)?,
        PlanFormat::MySqlTree => read_mysql(&first_cell()?)?,
        PlanFormat::SqliteRows => read_sqlite(raw)?,
    };
    let shares = shares(&reading.nodes);
    let columns = columns(dialect, &reading.nodes, &shares);
    let tree = columns.first()?.cells.iter().flatten();
    let nodes = reading
        .nodes
        .iter()
        .map(|node| PlanNode {
            depth: node.depth,
            name: node.name.clone(),
            object: node.object.clone(),
        })
        .collect();
    Some(PlanView {
        nodes,
        tree_width: tree.map(|cell| cell.width()).max()?,
        columns: columns.iter().map(|item| item.title.to_owned()).collect(),
        rows: grid_rows(&columns, reading.nodes.len()),
        summary: summary(&reading, &shares),
    })
}

fn read_postgres(text: &str) -> Option<Reading> {
    let root: Json = serde_json::from_str(text).ok()?;
    let entry = root.get(0)?;
    let mut nodes = Vec::new();
    push_postgres_node(entry.get("Plan")?, 0, &mut nodes)?;
    let time = entry.get("Execution Time").and_then(Json::as_f64);
    Some(Reading { nodes, time })
}

/// Adds a node and the nodes under it. The JSON reader has a depth limit, so this
/// recursion has one too.
fn push_postgres_node(node: &Json, depth: usize, nodes: &mut Vec<Node>) -> Option<()> {
    let number = |key: &str| node.get(key).and_then(Json::as_f64);
    let label = |key: &str| node.get(key).and_then(Json::as_str);
    let kind = label("Node Type")?;
    let name = match label("Join Type").filter(|join| *join != "Inner") {
        Some(join) => format!("{kind} ({join})"),
        None => kind.to_owned(),
    };
    let loops = number("Actual Loops");
    nodes.push(Node {
        depth,
        name,
        object: postgres_object(node),
        cost: number("Total Cost"),
        rows: number("Plan Rows"),
        // PostgreSQL reports the average time of one loop.
        time: number("Actual Total Time").map(|time| time * loops.unwrap_or(1.0)),
        actual_rows: number("Actual Rows"),
        loops,
        detail: postgres_detail(node),
        removed: number("Rows Removed by Filter"),
        buffers: number("Shared Hit Blocks")
            .zip(number("Shared Read Blocks"))
            .or_else(|| number("Shared Hit Blocks").map(|hit| (hit, 0.0)))
            .or_else(|| number("Shared Read Blocks").map(|read| (0.0, read))),
        scan: kind == "Seq Scan",
    });
    let children = node.get("Plans").and_then(Json::as_array);
    for child in children.into_iter().flatten() {
        push_postgres_node(child, depth + 1, nodes)?;
    }
    Some(())
}

fn postgres_object(node: &Json) -> Option<String> {
    let label = |key: &str| node.get(key).and_then(Json::as_str);
    let target = label("Relation Name")
        .or(label("CTE Name"))
        .or(label("Function Name"));
    match (target, label("Index Name")) {
        (Some(target), Some(index)) => Some(format!("{target} ({index})")),
        (target, index) => target.or(index).map(str::to_owned),
    }
}

fn postgres_detail(node: &Json) -> Option<String> {
    let parts: Vec<String> = POSTGRES_DETAILS
        .iter()
        .filter_map(|key| {
            let value = match node.get(key)? {
                Json::String(text) => text.clone(),
                Json::Array(items) => {
                    let items: Vec<&str> = items.iter().filter_map(Json::as_str).collect();
                    items.join(", ")
                }
                _ => return None,
            };
            Some(format!("{key}: {value}"))
        })
        .collect();
    (!parts.is_empty()).then(|| parts.join(" · "))
}

/// Reads the tree of `EXPLAIN FORMAT=TREE` and `EXPLAIN ANALYZE`. A line without an
/// arrow continues the node before it, because a string in a condition can hold a break.
fn read_mysql(text: &str) -> Option<Reading> {
    let mut lines: Vec<(usize, String)> = Vec::new();
    for line in text.lines().filter(|line| !line.trim().is_empty()) {
        let body = line.trim_start();
        match body.strip_prefix("-> ") {
            Some(label) => lines.push((line.len() - body.len(), label.to_owned())),
            None => {
                let (_, label) = lines.last_mut()?;
                label.push(' ');
                label.push_str(body);
            }
        }
    }
    let nodes: Vec<Node> = lines
        .iter()
        .map(|(spaces, label)| mysql_node(spaces / MYSQL_INDENT, label))
        .collect();
    (!nodes.is_empty()).then_some(Reading { nodes, time: None })
}

/// Removes the last `(<start>...)` part of a label. It keeps the label when that part
/// is not at the end, because the text of a condition can look the same.
fn split_tail<'a>(label: &'a str, start: &str) -> Option<(&'a str, &'a str)> {
    let at = label.rfind(start)?;
    let tail = label[at + start.len()..].strip_suffix(')')?;
    (!tail.contains(')')).then_some((label[..at].trim_end(), tail))
}

/// Returns the value of `key=` in the words of a plan part.
fn field(tail: &str, key: &str) -> Option<f64> {
    tail.split_whitespace()
        .find_map(|word| word.strip_prefix(key)?.parse().ok())
}

/// Returns the last number of `first..last`, or the only number.
fn range_end(tail: &str) -> Option<f64> {
    let word = tail.split_whitespace().next()?;
    word.rsplit("..").next()?.parse().ok()
}

fn mysql_node(depth: usize, label: &str) -> Node {
    let (label, actual) =
        split_tail(label, "(actual time=").map_or((label, None), |(rest, tail)| (rest, Some(tail)));
    let label = label.strip_suffix("(never executed)").unwrap_or(label);
    let (label, estimate) = split_tail(label.trim_end(), "(cost=")
        .map_or((label.trim_end(), None), |(rest, tail)| (rest, Some(tail)));
    let loops = actual.and_then(|tail| field(tail, "loops="));
    Node {
        depth,
        name: label.to_owned(),
        cost: estimate.and_then(range_end),
        rows: estimate.and_then(|tail| field(tail, "rows=")),
        // MySQL reports the average time of one loop.
        time: actual
            .and_then(range_end)
            .map(|time| time * loops.unwrap_or(1.0)),
        actual_rows: actual.and_then(|tail| field(tail, "rows=")),
        loops,
        scan: label.starts_with("Table scan on "),
        ..Node::default()
    }
}

/// Reads the rows of `EXPLAIN QUERY PLAN`: `id`, `parent`, `notused`, and `detail`.
fn read_sqlite(raw: &ResultTable) -> Option<Reading> {
    let mut depths: HashMap<i64, usize> = HashMap::new();
    let mut nodes = Vec::with_capacity(raw.rows.len());
    for row in &raw.rows {
        let number = |column: usize| row.get(column)?.full_text().parse::<i64>().ok();
        let (id, parent) = (number(0)?, number(1)?);
        let depth = depths.get(&parent).map_or(0, |depth| depth + 1);
        depths.insert(id, depth);
        let name = row.get(3)?.full_text();
        nodes.push(Node {
            depth,
            scan: sqlite_scans_table(&name),
            name,
            ..Node::default()
        });
    }
    (!nodes.is_empty()).then_some(Reading { nodes, time: None })
}

/// Returns true for `SCAN table`, and false for a scan that uses an index.
fn sqlite_scans_table(detail: &str) -> bool {
    detail.starts_with("SCAN ") && !detail.contains(" USING ")
}

/// Returns the labels that mark a node: `hot` for the node that does most of the work,
/// `seq scan` for a full scan of many rows, and `estimate off` for rows far from the
/// estimate. A label is text, so a terminal without color shows it too.
///
/// A `seq scan` with a filter also names the columns of the filter, because an index on
/// them can replace the scan.
fn hints(dialect: Dialect, nodes: &[Node], shares: &[Option<f64>]) -> Vec<Option<String>> {
    let hottest = shares
        .iter()
        .enumerate()
        .filter_map(|(index, share)| Some((index, (*share)?)))
        .filter(|(_, share)| *share >= HOT_SHARE)
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(index, _)| index);
    nodes
        .iter()
        .enumerate()
        .map(|(index, node)| {
            let mut labels: Vec<String> = Vec::new();
            if hottest == Some(index) {
                labels.push(text::PLAN_HINT_HOT.to_owned());
            }
            if node.scan && node.actual_rows.or(node.rows) >= Some(SEQ_SCAN_ROWS) {
                labels.push(text::PLAN_HINT_SEQ_SCAN.to_owned());
                let columns = scan_filter(nodes, index)
                    .map(|filter| filter_columns(filter, dialect))
                    .unwrap_or_default();
                if !columns.is_empty() {
                    labels.push(text::plan_hint_index(&columns));
                }
            }
            if node.loops != Some(0.0)
                && let Some((estimate, actual)) = node.rows.zip(node.actual_rows)
            {
                let (small, large) = (estimate.min(actual).max(1.0), estimate.max(actual));
                if large >= ESTIMATE_MIN_ROWS && large / small > ESTIMATE_FACTOR {
                    labels.push(text::PLAN_HINT_ESTIMATE_OFF.to_owned());
                }
            }
            (!labels.is_empty()).then(|| labels.join(", "))
        })
        .collect()
}

/// Returns the filter of a scan: the `Filter` of a PostgreSQL node, or the `Filter:` node
/// just above a MySQL scan.
fn scan_filter(nodes: &[Node], index: usize) -> Option<&str> {
    let node = &nodes[index];
    let own = node.detail.as_deref().and_then(|detail| {
        detail
            .split(" · ")
            .find_map(|part| part.strip_prefix("Filter: "))
    });
    own.or_else(|| {
        let parent = nodes[..index]
            .iter()
            .rev()
            .find(|other| other.depth < node.depth)?;
        (parent.depth + 1 == node.depth)
            .then(|| parent.name.strip_prefix("Filter: "))
            .flatten()
    })
}

/// Returns the columns that a condition compares, in order and once each: the name just
/// before `=`, `<`, `>`, `!`, `~`, `LIKE`, `ILIKE`, `IN`, `IS`, `NOT`, or `BETWEEN`. A name
/// after `::` is a type, a value in quotes is not a name, and a cast in parentheses
/// (`(status)::text = ...`) does not separate the column from the operator.
fn filter_columns(filter: &str, dialect: Dialect) -> Vec<String> {
    const OPERATORS: [&str; 7] = ["like", "ilike", "in", "is", "not", "between", "regexp"];
    const NOT_NAMES: [&str; 5] = ["and", "or", "null", "true", "false"];
    let tokens: Vec<_> = sql::tokenize(filter, dialect)
        .into_iter()
        .filter(|token| token.kind != TokenKind::Comment)
        .collect();
    let text = |token: &sql::Token| &filter[token.start()..token.end()];
    let mut columns: Vec<String> = Vec::new();
    for at in 0..tokens.len().saturating_sub(1) {
        let name = &tokens[at];
        let column = match name.kind {
            TokenKind::Word => {
                let word = text(name).to_ascii_lowercase();
                if NOT_NAMES.contains(&word.as_str()) || OPERATORS.contains(&word.as_str()) {
                    continue;
                }
                text(name).to_owned()
            }
            TokenKind::QuotedIdentifier => {
                let quoted = text(name);
                quoted[1..quoted.len().saturating_sub(1).max(1)].to_owned()
            }
            _ => continue,
        };
        // A cast of a column in parentheses: `(status)::text = ...`. The cast does not make
        // the column a type.
        let mut next = at + 1;
        while next + 3 < tokens.len()
            && text(&tokens[next]) == ")"
            && text(&tokens[next + 1]) == ":"
            && text(&tokens[next + 2]) == ":"
            && tokens[next + 3].kind == TokenKind::Word
        {
            next += 4;
        }
        // A cast at the end of the filter compares nothing.
        let Some(next) = tokens.get(next) else {
            continue;
        };
        let compares = match next.kind {
            TokenKind::Punctuation => matches!(text(next), "=" | "<" | ">" | "!" | "~"),
            TokenKind::Word => OPERATORS.contains(&text(next).to_ascii_lowercase().as_str()),
            _ => false,
        };
        // A name after `::` is a type, not a column.
        let cast = at > 0 && text(&tokens[at - 1]) == ":";
        if compares && !cast && !column.is_empty() && !columns.contains(&column) {
            columns.push(column);
        }
    }
    columns
}

/// Returns the part of the work that each node does by itself, from 0 to 1. It uses the
/// real time when the plan has it, and the cost when it does not. A database reports a
/// value with the nodes under it, so each node subtracts its children.
fn shares(nodes: &[Node]) -> Vec<Option<f64>> {
    let timed = nodes.iter().any(|node| node.time.is_some());
    let deepest = nodes.iter().map(|node| node.depth).max().unwrap_or(0);
    // The sum of the values at each level that wait for their parent.
    let mut below = vec![0.0; deepest + 2];
    let mut own = vec![None; nodes.len()];
    for (index, node) in nodes.iter().enumerate().rev() {
        let children = std::mem::take(&mut below[node.depth + 1]);
        match if timed { node.time } else { node.cost } {
            Some(value) => {
                own[index] = Some((value - children).max(0.0));
                below[node.depth] += value;
            }
            // A node without a value gives its children to its parent.
            None => below[node.depth] += children,
        }
    }
    let total: f64 = own.iter().flatten().sum();
    own.into_iter()
        .map(|value: Option<f64>| value.filter(|_| total > 0.0).map(|value| value / total))
        .collect()
}

/// Writes the lines of the tree before each node. The walk starts at the end, because a
/// node must know if a sibling comes after it.
fn tree_prefixes(nodes: &[Node]) -> Vec<String> {
    let deepest = nodes.iter().map(|node| node.depth).max().unwrap_or(0);
    let mut open = vec![false; deepest + 1];
    let mut prefixes = vec![String::new(); nodes.len()];
    for (index, node) in nodes.iter().enumerate().rev() {
        let depth = node.depth;
        open[depth + 1..].fill(false);
        let prefix = &mut prefixes[index];
        for level in open.iter().take(depth).skip(1) {
            prefix.push_str(if *level { "│  " } else { "   " });
        }
        if depth > 0 {
            prefix.push_str(if open[depth] { "├─ " } else { "└─ " });
        }
        open[depth] = true;
    }
    prefixes
}

/// Writes a number without zeros at its end.
fn number_text(value: f64) -> String {
    let text = format!("{value:.3}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    text.to_owned()
}

fn share_text(share: f64) -> String {
    let filled = ((share * BAR_CELLS as f64).round() as usize).min(BAR_CELLS);
    let empty = BAR_CELLS - filled;
    format!(
        "{}{} {:.0}%",
        "█".repeat(filled),
        "░".repeat(empty),
        share * 100.0
    )
}

fn columns(dialect: Dialect, nodes: &[Node], shares: &[Option<f64>]) -> Vec<Column> {
    let numbers = |read: fn(&Node) -> Option<f64>| -> Vec<Option<String>> {
        nodes
            .iter()
            .map(|node| read(node).map(number_text))
            .collect()
    };
    let names = tree_prefixes(nodes)
        .into_iter()
        .zip(nodes)
        .map(|(prefix, node)| Some(format!("{prefix}{}", node.name)))
        .collect();
    let texts = |read: fn(&Node) -> Option<String>| nodes.iter().map(read).collect();
    let columns = [
        (text::PLAN_NODE, false, names),
        (text::PLAN_OBJECT, false, texts(|node| node.object.clone())),
        (
            text::PLAN_SHARE,
            false,
            shares.iter().map(|share| share.map(share_text)).collect(),
        ),
        (text::PLAN_COST, true, numbers(|node| node.cost)),
        (text::PLAN_ROWS, true, numbers(|node| node.rows)),
        (text::PLAN_TIME, true, numbers(|node| node.time)),
        (
            text::PLAN_ACTUAL_ROWS,
            true,
            numbers(|node| node.actual_rows),
        ),
        (text::PLAN_LOOPS, true, numbers(|node| node.loops)),
        (text::PLAN_REMOVED, true, numbers(|node| node.removed)),
        (
            text::PLAN_BUFFERS,
            false,
            texts(|node| {
                let (hit, read) = node.buffers?;
                Some(format!("{}/{}", number_text(hit), number_text(read)))
            }),
        ),
        (text::PLAN_DETAIL, false, texts(|node| node.detail.clone())),
        (text::PLAN_HINT, false, hints(dialect, nodes, shares)),
    ];
    columns
        .into_iter()
        .map(|(title, number, cells)| Column {
            title,
            number,
            cells,
        })
        .filter(|column| column.cells.iter().any(Option::is_some))
        .collect()
}

fn grid_rows(columns: &[Column], count: usize) -> Vec<Row> {
    let mut writer = RowWriter::default();
    (0..count)
        .map(|index| {
            for column in columns {
                let cell = column.cells[index].as_deref().unwrap_or_default();
                writer.push(if column.number && !cell.is_empty() {
                    Value::Number(cell)
                } else {
                    Value::Text(cell)
                });
            }
            writer.finish()
        })
        .collect()
}

fn summary(reading: &Reading, shares: &[Option<f64>]) -> String {
    let nodes = &reading.nodes;
    let cost = nodes.iter().find_map(|node| node.cost).map(number_text);
    let time = reading
        .time
        .or_else(|| nodes.iter().find_map(|node| node.time))
        .map(number_text);
    let top = nodes
        .iter()
        .zip(shares)
        .filter_map(|(node, share)| Some((node.name.as_str(), (*share)?)))
        .max_by(|a, b| a.1.total_cmp(&b.1));
    text::plan_summary(nodes.len(), cost.as_deref(), time.as_deref(), top)
}
