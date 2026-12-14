//! The parts of the Loki language that need no driver library: the clause, the requests,
//! the names of the explorer, and the syntax guide. The rules here serve the interface, the
//! agent, and the driver crate, which sends the queries and the requests.

pub(crate) mod dialect;

use crate::catalog::RelationRef;
use crate::elasticsearch::{self, Method, ParseError, Request, Statement};
use crate::sql::clause::{self, AT, LIMIT, OVER, STEP, TAIL};
use crate::sql::window::Window;
use crate::structure::{Scope, Section};

/// The guide of the language. The AI completion and the MCP agent read it.
pub const GUIDE: &str = include_str!("loki/guide.md");

/// The name of the schema of the streams: the label sets with logs in the time range.
pub const STREAMS: &str = "streams";
/// The name of the schema of the labels.
pub const LABELS: &str = "labels";
/// The name of the schema of the rules of the ruler.
pub const RULES: &str = "rules";
/// The name of the schema of the alerts of the ruler.
pub const ALERTS: &str = "alerts";

/// A statement of the console without its clause.
#[derive(Clone, Debug, PartialEq)]
pub struct Query {
    /// The LogQL expression, or the text of a request.
    pub expression: String,
    /// The time window: `None` reads the last minutes, as the server sets the range.
    pub window: Option<Window>,
    /// The maximum number of rows: `None` uses the default of the server.
    pub limit: Option<u32>,
    /// True when the statement tails: it sends rows until the user stops it.
    pub tail: bool,
}

/// Returns true when the line starts a request of the HTTP API: a method and exactly
/// one path. The grammar is the grammar of the Elasticsearch console.
pub fn is_request_line(line: &str) -> bool {
    elasticsearch::request_line(line).is_some()
}

/// Reads a REST request after leading comments, or keeps the LogQL text.
pub fn parse_statement(text: &str) -> Result<Statement, ParseError> {
    let mut request = text.trim_start();
    while request.starts_with('#') {
        request = request
            .split_once('\n')
            .map_or("", |(_, rest)| rest.trim_start());
    }
    if request.lines().next().is_some_and(is_request_line) {
        let offset = text.len() - request.len();
        return elasticsearch::parse(request).map_err(|mut error| {
            error.offset += offset;
            error
        });
    }
    Ok(Statement::Sql(text.trim().to_owned()))
}

/// Reads a LogQL statement with its clause, or returns an error with its message. The
/// clause is at the end of the statement:
///
/// - `OVER <duration>` or `OVER <start>..<end>`, with an optional `STEP <duration>`, for
///   a range of time. `STEP` applies to a metric query only.
/// - `AT <time>` for one instant.
/// - `LIMIT <n>` for the maximum number of rows. It applies to a log query only.
/// - `TAIL` at the end, for a live query. `LIMIT <n>` before it sets the backlog.
///
/// The clause words count only in the upper case, at bracket depth 0, outside the
/// strings, and outside a `#` comment, so a label with the name `limit` stays in the
/// expression.
pub fn parse_query(text: &str) -> Result<Query, String> {
    let words = clause::clause_words(text, &clause::LOKI_WORDS);
    let Some(first) = words.first() else {
        return Ok(Query {
            expression: text.trim().to_owned(),
            window: None,
            limit: None,
            tail: false,
        });
    };
    let mut query = Query {
        expression: text[..first.start].trim().to_owned(),
        window: None,
        limit: None,
        tail: false,
    };
    if query.expression.is_empty() {
        return Err("The clause needs an expression before it.".to_owned());
    }
    if words.iter().any(|word| word.word == OVER) && words.iter().any(|word| word.word == AT) {
        return Err("Use OVER or AT, not both.".to_owned());
    }
    let mut previous: Option<&'static str> = None;
    for (index, word) in words.iter().enumerate() {
        let tail = &text[word.start + word.word.len()..];
        let (value, rest) = clause::first_token(tail);
        // The text after the value is the next clause word, or nothing.
        match words.get(index + 1) {
            Some(next) if rest == &text[next.start..] => {}
            Some(_) => return Err("The clause must end the statement.".to_owned()),
            None if !rest.trim_start().is_empty() => {
                return Err("The clause must end the statement.".to_owned());
            }
            None => {}
        }
        if previous == Some(LIMIT) && word.word != TAIL
            || query.window.is_some() && matches!(word.word, OVER | AT)
        {
            return Err("The clause must end the statement.".to_owned());
        }
        match word.word {
            TAIL => {
                if !value.is_empty() {
                    return Err("TAIL ends the statement.".to_owned());
                }
                query.tail = true;
            }
            LIMIT => {
                query.limit = Some(
                    value
                        .parse::<u32>()
                        .ok()
                        .filter(|limit| *limit > 0)
                        .ok_or_else(|| "LIMIT needs a positive integer.".to_owned())?,
                );
            }
            AT => {
                let (window, _) = clause::at_window(tail)?;
                query.window = Some(window);
            }
            OVER => {
                let (window, _) = clause::over_window(tail)?;
                query.window = Some(window);
            }
            STEP => {
                // `over_window` reads the step after the range.
                if previous != Some(OVER) {
                    return Err("STEP needs OVER.".to_owned());
                }
            }
            _ => {}
        }
        previous = Some(word.word);
    }
    if query.tail && query.window.is_some() {
        return Err("TAIL needs no OVER or AT.".to_owned());
    }
    Ok(query)
}

/// The range of a count of lines when the log query has no `OVER` range.
const VOLUME_RANGE: &str = "1h";

/// Writes the metric query that counts the lines of a log query on the server: the sum
/// of `count_over_time` per step, grouped by the label `by` when it is a label name. The
/// range and the step of the log query stay; without a range, the count reads the last
/// hour. The expression goes on its own line, so a `#` comment in it ends there.
pub fn volume_statement(text: &str, by: Option<&str>) -> Result<String, String> {
    let query = parse_query(text)?;
    let expression = query.expression.trim();
    if !expression.starts_with('{') {
        return Err("Only a log query has a count of lines on the server.".to_owned());
    }
    let (range, step) = match (query.window, clause::over_text(text, &clause::LOKI_WORDS)) {
        (Some(Window::Range { step, .. }), Some((range, _))) => (range, step),
        _ => match clause::over_window(VOLUME_RANGE)? {
            (Window::Range { step, .. }, _) => (VOLUME_RANGE.to_owned(), step),
            (Window::At(_), _) => return Err("OVER needs a duration or A..B.".to_owned()),
        },
    };
    // The step is a whole number of seconds: a range of LogQL takes no fraction.
    let step = format!("{}s", step.round().max(1.0) as u64);
    let group = by
        .filter(|label| is_label_name(label))
        .map(|label| format!(" by ({label})"))
        .unwrap_or_default();
    Ok(format!(
        "sum{group} (count_over_time(\n{expression}\n[{step}])) OVER {range} STEP {step}"
    ))
}

/// Returns true for a label name of LogQL: a letter or `_`, then letters, digits, or `_`.
fn is_label_name(text: &str) -> bool {
    let mut chars = text.chars();
    chars
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic() || first == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Returns the texts of the range, of the step, and of the limit of the clause of a
/// statement, such as `6h`, `1m`, and `100`. A text is empty when the clause has no
/// such part. Returns `None` for `TAIL`, or when there is no `OVER` or `LIMIT` clause.
pub fn clause_text(text: &str) -> Option<(String, String, String)> {
    let words = clause::clause_words(text, &clause::LOKI_WORDS);
    if words.iter().any(|word| word.word == TAIL) {
        return None;
    }
    let over = clause::over_text(text, &clause::LOKI_WORDS);
    let limit = clause::word_value(text, &clause::LOKI_WORDS, LIMIT);
    Some(match (over, limit) {
        (Some((range, step)), limit) => (range, step, limit.unwrap_or_default()),
        (None, Some(limit)) => (String::new(), String::new(), limit),
        (None, None) => return None,
    })
}

/// Returns the last clause word and the first token after it, if any. Uses the same
/// rules as `parse_query`, also for an unfinished clause.
pub fn last_clause_word(text: &str) -> Option<(&'static str, &str)> {
    let clause = clause::clause_words(text, &clause::LOKI_WORDS).pop()?;
    let (value, _) = clause::first_token(&text[clause.start + clause.word.len()..]);
    Some((clause.word, value))
}

/// Returns true when the statement tails: it sends rows until the user stops it.
pub fn is_continuous(text: &str) -> bool {
    parse_query(text).is_ok_and(|query| query.tail)
}

/// Returns true when SQLN knows that the statement only reads. LogQL always reads; a
/// request reads when its path is in the fixed list.
pub fn is_known_read(text: &str) -> bool {
    parse_statement(text).is_ok_and(|statement| match statement {
        Statement::Rest(request) => is_read_request(&request),
        Statement::Sql(_) => true,
    })
}

/// Returns true when the statement holds a secret. No request of the console holds
/// one, and the values of the labels are data.
pub fn is_secret(_: &str) -> bool {
    false
}

/// The `/loki/api/v1` endpoints that read as a `POST`.
const READ_POST: &[&str] = &["query", "query_range", "series", "labels"];

/// Returns true for a request that only reads. The list is fixed, because the server
/// does not mark its endpoints as reads.
pub fn is_read_request(request: &Request) -> bool {
    let path = request.segments();
    match request.method {
        Method::Put | Method::Delete | Method::Patch => false,
        Method::Get | Method::Head => matches!(
            path.as_slice(),
            [
                "loki",
                "api",
                "v1",
                "query" | "query_range" | "labels" | "series" | "rules"
            ] | ["loki", "api", "v1", "index", "stats"]
                | ["loki", "api", "v1", "label", _, "values"]
                | ["loki", "api", "v1", "status", _]
                | ["prometheus", "api", "v1", "rules" | "alerts"]
        ),
        Method::Post => {
            matches!(
                path.as_slice(),
                ["loki", "api", "v1", endpoint] if READ_POST.contains(endpoint)
            ) || matches!(path.as_slice(), ["loki", "api", "v1", "label", _, "values"])
        }
    }
}

/// Returns the request of a structure section, or `None` when the source has no such
/// section. The `name` parameter is a parameter of SQLN: the driver removes it and
/// selects the item by its name, because the server has no such parameter for every
/// list.
pub fn structure_sql(scope: Scope, relation: &RelationRef, section: Section) -> Option<String> {
    let item = elasticsearch::encode(&relation.relation);
    match (scope, section) {
        (Scope::Relation, Section::Columns) => match relation.schema.as_str() {
            STREAMS => Some(format!("GET /loki/api/v1/series?match[]={item}")),
            LABELS => Some(format!("GET /loki/api/v1/label/{item}/values")),
            RULES => Some(format!("GET /prometheus/api/v1/rules?name={item}")),
            ALERTS => Some(format!("GET /prometheus/api/v1/alerts?name={item}")),
            _ => None,
        },
        (Scope::Relation, _)
        | (
            Scope::Sessions
            | Scope::Locks
            | Scope::Queries
            | Scope::TableSizes
            | Scope::UnusedIndexes
            | Scope::Statements,
            _,
        ) => None,
        (Scope::Schema | Scope::Connection, _) => Some("GET /loki/api/v1/labels".to_owned()),
    }
}
