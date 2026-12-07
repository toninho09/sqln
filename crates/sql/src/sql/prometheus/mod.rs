//! The parts of the Prometheus language that need no driver library: the window
//! clause, the requests, the names of the explorer, and the syntax guide. The rules
//! here serve the interface, the agent, and the driver crate, which sends the
//! queries and the requests.

use crate::catalog::RelationRef;
use crate::sql::clause;
use crate::sql::dialect::Language;
use crate::sql::elasticsearch::{self, Method, ParseError, Request, Statement};
/// The window clause, which Loki shares.
pub use crate::sql::window;
use crate::structure::{Scope, Section};

/// The syntax guide of the Prometheus language, for the AI completion and the MCP
/// agents.
pub const GUIDE: &str = include_str!("guide.md");

/// The schema of the explorer that lists the metric names.
pub const METRICS: &str = "metrics";
/// The schema of the explorer that lists the targets.
pub const TARGETS: &str = "targets";
/// The schema of the explorer that lists the rules.
pub const RULES: &str = "rules";
/// The schema of the explorer that lists the alerts.
pub const ALERTS: &str = "alerts";
/// The schema of the catalog that lists the label names. The explorer hides it, and
/// the completion reads it.
pub const LABELS: &str = "labels";

/// Returns true when the line starts a request of the HTTP API: a method and exactly
/// one path. The grammar is the grammar of the Elasticsearch console.
pub fn is_request_line(line: &str) -> bool {
    elasticsearch::request_line(line).is_some()
}

/// Reads a REST request after leading comments, or keeps the PromQL text.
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

/// Returns the expression and its window, or an error with its message. The window is
/// `None` for an instant query at the current time.
///
/// The clause counts only at the end of the text, at bracket depth 0, outside the
/// strings, and outside a `#` comment. The clause is `OVER <duration>`, `OVER
/// <start>..<end>` with an optional `STEP <duration>`, or `AT <time>`. Only the upper
/// case words count, so a metric with the name `over` stays in the expression.
pub fn parse_window(text: &str) -> Result<(String, Option<window::Window>), String> {
    let words = clause::clause_words(text, &clause::PROMETHEUS_WORDS);
    let Some(clause) = words.iter().find(|word| word.word != clause::STEP) else {
        if words.iter().any(|word| word.word == clause::STEP) {
            return Err("STEP needs OVER.".to_owned());
        }
        return Ok((text.trim().to_owned(), None));
    };
    let expression = text[..clause.start].trim();
    if expression.is_empty() {
        return Err("The clause needs an expression before it.".to_owned());
    }
    let has_over = words.iter().any(|word| word.word == clause::OVER);
    let has_at = words.iter().any(|word| word.word == clause::AT);
    if has_over && has_at {
        return Err("Use OVER or AT, not both.".to_owned());
    }
    let tail = &text[clause.start + clause.word.len()..];
    let (window, rest) = match clause.word {
        clause::OVER => clause::over_window(tail)?,
        _ => clause::at_window(tail)?,
    };
    // The clause ends the statement.
    match clause::first_token(rest) {
        ("", _) => {}
        (clause::STEP, _) if clause.word == clause::AT => {
            return Err("STEP needs OVER.".to_owned());
        }
        _ => return Err("The clause must end the statement.".to_owned()),
    }
    Ok((expression.to_owned(), Some(window)))
}

/// Returns the texts of the range and of the step of the `OVER` clause of a statement,
/// such as `6h` and `1m`. The step is empty when the clause has none. Returns `None`
/// when the statement has no `OVER` clause. The range bar of a result shows them.
pub fn clause_text(text: &str) -> Option<(String, String)> {
    clause::over_text(text, &clause::PROMETHEUS_WORDS)
}

/// Returns the last clause word and the first token after it, if any.
/// Uses the same rules as `parse_window`, also for unfinished clauses.
pub fn last_clause_word(text: &str) -> Option<(&'static str, &str)> {
    let clause = clause::clause_words(text, &clause::PROMETHEUS_WORDS).pop()?;
    let (value, _) = clause::first_token(&text[clause.start + clause.word.len()..]);
    Some((clause.word, value))
}

/// Returns true when SQLN knows that the statement only reads. PromQL always reads; a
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

/// The `/api/v1` endpoints that read as a `POST`. A `GET` or a `HEAD` also reads the
/// lists and the status.
const READ_POST: &[&str] = &[
    "query",
    "query_range",
    "series",
    "labels",
    "query_exemplars",
    "format_query",
    "parse_query",
];

/// Returns true for a request that only reads. The list is fixed, because the server
/// does not mark its endpoints as reads.
pub fn is_read_request(request: &Request) -> bool {
    let path = request.segments();
    match request.method {
        Method::Put | Method::Delete | Method::Patch => false,
        Method::Get | Method::Head => matches!(
            path.as_slice(),
            [
                "api",
                "v1",
                "query"
                    | "query_range"
                    | "series"
                    | "labels"
                    | "metadata"
                    | "targets"
                    | "rules"
                    | "alerts"
                    | "query_exemplars"
                    | "format_query"
                    | "parse_query"
            ] | ["api", "v1", "label", _, "values"]
                | ["api", "v1", "status", _]
        ),
        Method::Post => {
            matches!(
                path.as_slice(),
                ["api", "v1", endpoint] if READ_POST.contains(endpoint)
            ) || matches!(path.as_slice(), ["api", "v1", "label", _, "values"])
        }
    }
}

/// Returns true for a schema that the explorer hides. The `labels` schema feeds the
/// completion only.
pub fn is_hidden_schema(language: Language, schema: &str) -> bool {
    language == Language::Prometheus && schema == LABELS
}

/// Returns the request of a structure section, or `None` when the source has no such
/// section. The `name` parameter is a parameter of SQLN: the driver removes it and
/// selects the item by its name, because the server has no such parameter for every
/// list.
pub fn structure_sql(scope: Scope, relation: &RelationRef, section: Section) -> Option<String> {
    let item = elasticsearch::encode(&relation.relation);
    match (scope, section) {
        (Scope::Relation, Section::Columns) => match relation.schema.as_str() {
            TARGETS => Some(format!("GET /api/v1/targets?state=any&name={item}")),
            RULES => Some(format!("GET /api/v1/rules?name={item}")),
            ALERTS => Some(format!("GET /api/v1/alerts?name={item}")),
            _ => None,
        },
        (Scope::Relation, Section::Statistics) if relation.schema.as_str() == METRICS => {
            Some(format!("GET /api/v1/metadata?metric={item}"))
        }
        (Scope::Relation, _) | (Scope::Sessions | Scope::Locks, _) => None,
        (Scope::Schema | Scope::Connection, _) => {
            Some("GET /api/v1/label/__name__/values".to_owned())
        }
    }
}
