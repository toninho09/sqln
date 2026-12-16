//! The filter of a Kafka read. Kafka does not filter on the server, so SQLN reads each
//! message and keeps the messages that match, after the decoding.

mod evaluation;
mod expr;
mod functions;
mod parse;
mod time;

pub use self::evaluation::Evaluation;
pub(crate) use self::evaluation::Text;
use self::parse::parse_or;
pub use self::parse::{expression, parse};

use std::cmp::Ordering;

use regex::{Regex, RegexBuilder};
use serde_json::{Number, Value as Json};

pub use self::expr::{Context, Expr, Needs, Root, Segment, parse_path, path_name};
use crate::text;
use sqln_core::failure::ExecError;

/// The functions of a filter and of the SELECT columns, with `CAST`, for the completion
/// and the keywords.
pub fn function_names() -> impl Iterator<Item = &'static str> {
    std::iter::once("CAST").chain(functions::FUNCTIONS.iter().map(|spec| spec.name))
}

/// The largest compiled regular expression. A larger one stops the read before it starts.
const REGEX_LIMIT: usize = 1 << 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operator {
    Equal,
    NotEqual,
    Less,
    LessOrEqual,
    Greater,
    GreaterOrEqual,
}

#[derive(Clone, Debug)]
pub enum Condition {
    /// One value of the left side and one value of the right side match.
    Compare {
        left: Expr,
        operator: Operator,
        right: Expr,
    },
    /// `BETWEEN`: one value is in the range, with its ends.
    Between { value: Expr, low: Expr, high: Expr },
    /// `IS NULL` is true for an absent value or null. `IS MISSING` is true only for an
    /// absent value.
    Is { value: Expr, missing: bool },
    /// The text holds this text, without case. The text is in lowercase.
    Contains(Expr, String),
    /// `MATCHES`, `LIKE`, and `ILIKE`.
    Matches(Expr, Regex),
    /// `ANY` and `EVERY`: the items of a list. `EVERY` is true for an empty list.
    Quantified {
        every: bool,
        list: Expr,
        body: Box<Filter>,
    },
}

#[derive(Clone, Debug)]
pub enum Filter {
    Condition(Condition),
    Not(Box<Filter>),
    And(Box<Filter>, Box<Filter>),
    Or(Box<Filter>, Box<Filter>),
}

/// Facts of one message that its text does not keep.
#[derive(Clone, Copy, Debug, Default)]
pub struct Meta {
    /// The time when SQLN examines the message, in milliseconds since 1970. `NOW()` gives it.
    pub now: i64,
    /// The bytes of the key and of the value that Kafka sent, before the decoding.
    pub key_bytes: Option<usize>,
    pub value_bytes: Option<usize>,
}

/// The parts of one message that a filter reads. A key or a value without UTF-8 text has
/// no text.
#[derive(Debug, Default)]
pub struct Message<'a> {
    pub partition: i64,
    pub offset: i64,
    /// Milliseconds since 1970, in UTC.
    pub timestamp: Option<i64>,
    pub key: Option<&'a str>,
    /// The key as JSON, when the filter reads a field of the key.
    pub key_json: Option<&'a Json>,
    pub value: Option<&'a str>,
    /// The decoded value. `None` for a value without JSON.
    pub json: Option<&'a Json>,
    pub headers: Option<&'a str>,
    pub headers_json: Option<&'a Json>,
    pub schema: Option<&'a str>,
    pub meta: Meta,
}

/// Builds a regular expression with the size limit.
fn regex(source: &str, ignore_case: bool) -> Option<Regex> {
    RegexBuilder::new(source)
        .case_insensitive(ignore_case)
        .dot_matches_new_line(true)
        .size_limit(REGEX_LIMIT)
        .dfa_size_limit(REGEX_LIMIT)
        .build()
        .ok()
}

/// Converts a LIKE pattern: `%` is any text, `_` is one character, and `\` makes the
/// next character literal.
fn like_regex(pattern: &str, ignore_case: bool) -> Result<Regex, &'static str> {
    let mut source = String::from("^");
    let mut chars = pattern.chars();
    while let Some(char) = chars.next() {
        match char {
            '%' => source.push_str(".*"),
            '_' => source.push('.'),
            '\\' => {
                let next = chars.next().ok_or(text::KAFKA_LIKE_END)?;
                source.push_str(&regex::escape(next.encode_utf8(&mut [0; 4])));
            }
            other => source.push_str(&regex::escape(other.encode_utf8(&mut [0; 4]))),
        }
    }
    source.push('$');
    regex(&source, ignore_case).ok_or(text::KAFKA_BAD_REGEX)
}

impl Filter {
    /// Returns the parts of the message that need JSON.
    pub fn needs(&self) -> Needs {
        let mut needs = Needs::default();
        self.add_needs(&mut needs);
        needs
    }

    fn add_needs(&self, needs: &mut Needs) {
        match self {
            Filter::Condition(condition) => condition.add_needs(needs),
            Filter::Not(inner) => inner.add_needs(needs),
            Filter::And(left, right) | Filter::Or(left, right) => {
                left.add_needs(needs);
                right.add_needs(needs);
            }
        }
    }

    pub fn matches(
        &self,
        message: &Message<'_>,
        evaluation: &Evaluation,
    ) -> Result<bool, ExecError> {
        self.matches_in(Context {
            message,
            scope: None,
            evaluation,
        })
    }

    fn matches_in(&self, context: Context<'_>) -> Result<bool, ExecError> {
        context.evaluation.check()?;
        match self {
            Filter::Condition(condition) => condition.matches(context),
            Filter::Not(inner) => Ok(!inner.matches_in(context)?),
            Filter::And(left, right) => Ok(left.matches_in(context)? && right.matches_in(context)?),
            Filter::Or(left, right) => Ok(left.matches_in(context)? || right.matches_in(context)?),
        }
    }
}

fn number_order(left: &Number, right: &Number) -> Option<Ordering> {
    if let (Some(left), Some(right)) = (left.as_i64(), right.as_i64()) {
        return Some(left.cmp(&right));
    }
    if let (Some(left), Some(right)) = (left.as_u64(), right.as_u64()) {
        return Some(left.cmp(&right));
    }
    left.as_f64()?.partial_cmp(&right.as_f64()?)
}

fn holds(order: Ordering, operator: Operator) -> bool {
    match operator {
        Operator::Equal => order == Ordering::Equal,
        Operator::NotEqual => order != Ordering::Equal,
        Operator::Less => order == Ordering::Less,
        Operator::LessOrEqual => order != Ordering::Greater,
        Operator::Greater => order == Ordering::Greater,
        Operator::GreaterOrEqual => order != Ordering::Less,
    }
}

/// Compares two values of the same type. `null` equals only `null` and has no order.
/// Lists and objects have only `=` and `!=`. Other types do not match.
fn compare(left: &Json, operator: Operator, right: &Json) -> bool {
    let equality = |same: bool| match operator {
        Operator::Equal => same,
        Operator::NotEqual => !same,
        _ => false,
    };
    let order = match (left, right) {
        (Json::Null, _) | (_, Json::Null) => return equality(left.is_null() && right.is_null()),
        (Json::Array(_), Json::Array(_)) | (Json::Object(_), Json::Object(_)) => {
            return equality(left == right);
        }
        (Json::Number(left), Json::Number(right)) => number_order(left, right),
        (Json::String(left), Json::String(right)) => Some(left.cmp(right)),
        (Json::Bool(left), Json::Bool(right)) => Some(left.cmp(right)),
        _ => None,
    };
    order.is_some_and(|order| holds(order, operator))
}

/// Checks text without collecting expression results.
fn texts(
    value: &Expr,
    context: Context<'_>,
    check: &mut dyn FnMut(&str) -> Result<bool, ExecError>,
) -> Result<bool, ExecError> {
    let message = context.message;
    let whole = match value.bare_part() {
        Some(Root::Key) => message.key,
        Some(Root::Value) => message.value,
        Some(_) => message.headers,
        None => {
            return value.visit(context, &mut |value| match value {
                Json::String(value) => check(value),
                _ => Ok(false),
            });
        }
    };
    match whole {
        Some(text) => check(text),
        None => Ok(false),
    }
}

impl Condition {
    fn add_needs(&self, needs: &mut Needs) {
        match self {
            Condition::Compare { left, right, .. } => {
                left.needs(needs);
                right.needs(needs);
            }
            Condition::Between { value, low, high } => {
                for value in [value, low, high] {
                    value.needs(needs);
                }
            }
            Condition::Is { value, .. } => value.needs(needs),
            Condition::Contains(value, _) | Condition::Matches(value, _) => match value.bare_part()
            {
                // The text of the headers comes from their JSON, and the text of the
                // key and of the value is written for the condition.
                Some(Root::Headers) => needs.headers = true,
                Some(Root::Key) => needs.key_text = true,
                Some(Root::Value) => needs.value_text = true,
                Some(_) => {}
                None => value.needs(needs),
            },
            Condition::Quantified { list, body, .. } => {
                list.needs(needs);
                body.add_needs(needs);
            }
        }
    }

    fn matches(&self, context: Context<'_>) -> Result<bool, ExecError> {
        match self {
            Condition::Compare {
                left,
                operator,
                right,
            } => left.visit(context, &mut |left| {
                right.visit(context, &mut |right| Ok(compare(left, *operator, right)))
            }),
            Condition::Between { value, low, high } => value.visit(context, &mut |value| {
                Ok(low.visit(context, &mut |low| {
                    Ok(compare(value, Operator::GreaterOrEqual, low))
                })? && high.visit(context, &mut |high| {
                    Ok(compare(value, Operator::LessOrEqual, high))
                })?)
            }),
            Condition::Is { value, missing } => {
                let mut found = false;
                let null = value.visit(context, &mut |value| {
                    found = true;
                    Ok(*missing || value.is_null())
                })?;
                Ok(!found || !missing && null)
            }
            Condition::Contains(value, needle) => texts(value, context, &mut |value| {
                let (lower, _memory) = context.evaluation.case(value, false)?;
                Ok(lower.contains(needle.as_str()))
            }),
            Condition::Matches(value, regex) => texts(value, context, &mut |value| {
                context.evaluation.check()?;
                Ok(regex.is_match(value))
            }),
            Condition::Quantified { every, list, body } => {
                // Validate all roots first. A later non-list still makes the condition false.
                let mut found = false;
                let invalid = list.visit(context, &mut |value| {
                    found = true;
                    Ok(!value.is_array())
                })?;
                if invalid || !found {
                    return Ok(false);
                }
                let depth = context.scope.map_or(0, |scope| scope.depth + 1);
                let decisive = list.visit(context, &mut |value| {
                    let Json::Array(items) = value else {
                        unreachable!("validated list")
                    };
                    for item in items {
                        context.evaluation.check()?;
                        let scope = expr::Scope {
                            item,
                            depth,
                            parent: context.scope,
                        };
                        let matches = body.matches_in(Context {
                            message: context.message,
                            scope: Some(&scope),
                            evaluation: context.evaluation,
                        })?;
                        if matches != *every {
                            return Ok(true);
                        }
                    }
                    Ok(false)
                })?;
                Ok(if *every { !decisive } else { decisive })
            }
        }
    }
}

#[cfg(test)]
mod tests;
