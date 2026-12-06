//! The parts of the Prometheus language that need no driver library: the window
//! clause, the requests, the names of the explorer, and the syntax guide. The rules
//! here serve the interface, the agent, and the driver crate, which sends the
//! queries and the requests.

pub mod window;

use crate::catalog::RelationRef;
use crate::sql::dialect::Language;
use crate::sql::elasticsearch::{self, Method, ParseError, Request, Statement};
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

/// The word that starts a range window.
const OVER: &str = "OVER";
/// The word that starts an instant window.
const AT: &str = "AT";
/// The word that sets the step of a range window.
const STEP: &str = "STEP";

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
    let words = clause_words(text);
    let Some(clause) = words.iter().find(|word| word.word != STEP) else {
        if words.iter().any(|word| word.word == STEP) {
            return Err("STEP needs OVER.".to_owned());
        }
        return Ok((text.trim().to_owned(), None));
    };
    let expression = text[..clause.start].trim();
    if expression.is_empty() {
        return Err("The clause needs an expression before it.".to_owned());
    }
    let has_over = words.iter().any(|word| word.word == OVER);
    let has_at = words.iter().any(|word| word.word == AT);
    if has_over && has_at {
        return Err("Use OVER or AT, not both.".to_owned());
    }
    let tail = &text[clause.start + clause.word.len()..];
    let window = match clause.word {
        OVER => over_window(tail)?,
        _ => at_window(tail)?,
    };
    Ok((expression.to_owned(), Some(window)))
}

/// Returns the texts of the range and of the step of the `OVER` clause of a statement,
/// such as `6h` and `1m`. The step is empty when the clause has none. Returns `None`
/// when the statement has no `OVER` clause. The range bar of a result shows them.
pub fn clause_text(text: &str) -> Option<(String, String)> {
    let clause = clause_words(text)
        .into_iter()
        .find(|word| word.word == OVER)?;
    let tail = &text[clause.start + OVER.len()..];
    let (value, rest) = first_token(tail.trim_start());
    let step = match first_token(rest) {
        (STEP, rest) => first_token(rest).0,
        _ => "",
    };
    Some((value.to_owned(), step.to_owned()))
}

/// Returns the last clause word and the first token after it, if any.
/// Uses the same rules as `parse_window`, also for unfinished clauses.
pub fn last_clause_word(text: &str) -> Option<(&'static str, &str)> {
    let clause = clause_words(text).pop()?;
    let (value, _) = first_token(&text[clause.start + clause.word.len()..]);
    Some((clause.word, value))
}

/// One word of the clause that the scan found outside the strings and the brackets.
struct ClauseWord {
    start: usize,
    word: &'static str,
}

/// Finds clause words outside brackets, strings, and comments. A clause follows
/// an operand. A leading clause with a numeric value has no expression.
fn clause_words(text: &str) -> Vec<ClauseWord> {
    let bytes = text.as_bytes();
    let is_word = |byte: u8| window::is_word_char(char::from(byte));
    let mut words = Vec::new();
    let mut depth = 0usize;
    let mut quote = None::<u8>;
    let mut started = false;
    let mut operand = false;
    let mut modifier = false;
    let mut index = 0;
    while index < bytes.len() {
        let byte = bytes[index];
        if let Some(open) = quote {
            if open != b'`' && byte == b'\\' {
                // The escape hides the next byte, also inside a string.
                index += 2;
                continue;
            }
            if byte == open {
                quote = None;
            }
            index += 1;
            continue;
        }
        if byte == b'#' {
            // A comment runs to the end of the line.
            while index < bytes.len() && bytes[index] != b'\n' {
                index += 1;
            }
            continue;
        }
        match byte {
            b'\'' | b'"' | b'`' => {
                quote = Some(byte);
                if depth == 0 {
                    started = true;
                    operand = true;
                    modifier = false;
                }
            }
            b'(' | b'[' | b'{' => {
                started = true;
                depth += 1;
            }
            b')' | b']' | b'}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    operand = !modifier;
                    // A vector matching modifier can precede another modifier.
                    modifier = false;
                }
            }
            _ if depth == 0 && is_word(byte) => {
                let end = index
                    + bytes[index..]
                        .iter()
                        .take_while(|&&byte| is_word(byte))
                        .count();
                let token = &bytes[index..end];
                let leading_value = !started
                    && bytes[end..]
                        .iter()
                        .find(|byte| !byte.is_ascii_whitespace())
                        .is_some_and(u8::is_ascii_digit);
                if (operand || leading_value || !words.is_empty())
                    && let Some(word) = [OVER, AT, STEP]
                        .into_iter()
                        .find(|word| token == word.as_bytes())
                {
                    words.push(ClauseWord { start: index, word });
                }
                modifier = ["on", "ignoring", "group_left", "group_right"]
                    .iter()
                    .any(|word| token.eq_ignore_ascii_case(word.as_bytes()));
                operand = !modifier
                    && ![
                        "and", "or", "unless", "atan2", "bool", "offset", "by", "without",
                    ]
                    .iter()
                    .any(|word| token.eq_ignore_ascii_case(word.as_bytes()));
                started = true;
                index = end;
                continue;
            }
            _ if depth == 0 && !byte.is_ascii_whitespace() => {
                started = true;
                operand = false;
            }
            _ => {}
        }
        index += 1;
    }
    words
}

/// Reads the window of `OVER`: a duration from now, or two times with `..`. An
/// optional `STEP <duration>` sets the step. Without `STEP`, the step keeps the
/// points at 240 or below.
fn over_window(tail: &str) -> Result<window::Window, String> {
    let (value, rest) = first_token(tail.trim_start());
    let (start, end) = if let Some((start, end)) = value.split_once("..") {
        let start = window::parse_time(start.trim());
        let end = window::parse_time(end.trim());
        let (Some(start), Some(end)) = (start, end) else {
            return Err("OVER needs a duration or A..B.".to_owned());
        };
        (start, end)
    } else {
        let Some(duration) = window::parse_duration(value) else {
            return Err("OVER needs a duration or A..B.".to_owned());
        };
        let now = unix_now();
        (now - duration, now)
    };
    if !window::is_time(start) || !window::is_time(end) || start > end {
        return Err("OVER needs a valid start and end in order.".to_owned());
    }
    let step = match first_token(rest) {
        ("", _) => window::auto_step(end - start),
        (STEP, rest) => {
            let (value, extra) = first_token(rest);
            if !extra.is_empty() {
                return Err("The clause must end the statement.".to_owned());
            }
            if value == "auto" {
                window::auto_step(end - start)
            } else {
                window::parse_duration(value)
                    .filter(|step| step.is_finite() && *step > 0.0)
                    .ok_or_else(|| "STEP needs auto or a positive duration.".to_owned())?
            }
        }
        _ => return Err("The clause must end the statement.".to_owned()),
    };
    Ok(window::Window::Range { start, end, step })
}

/// Reads the window of `AT`: one time.
fn at_window(tail: &str) -> Result<window::Window, String> {
    let (value, rest) = first_token(tail.trim_start());
    let Some(time) = window::parse_time(value) else {
        return Err("AT needs a time.".to_owned());
    };
    match first_token(rest) {
        ("", _) => Ok(window::Window::At(time)),
        (STEP, _) => Err("STEP needs OVER.".to_owned()),
        _ => Err("The clause must end the statement.".to_owned()),
    }
}

/// Splits the first word of a clause part from the rest. Skips comments.
fn first_token(part: &str) -> (&str, &str) {
    fn skip(part: &str) -> &str {
        let mut part = part.trim_start();
        while part.starts_with('#') {
            part = part
                .split_once('\n')
                .map_or("", |(_, rest)| rest.trim_start());
        }
        part
    }
    let part = skip(part);
    let end = part
        .find(|c: char| c.is_whitespace() || c == '#')
        .unwrap_or(part.len());
    (&part[..end], skip(&part[end..]))
}

/// The current time in Unix seconds.
fn unix_now() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0.0, |time| time.as_secs_f64())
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
