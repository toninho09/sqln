//! The parser of a Kafka filter: the conditions, the operands, `ANY` and `EVERY`, and `IN`.

use serde_json::Value as Json;

use super::super::command::{Cursor, Token, TokenKind, error_at, parse_time};
use super::{Condition, Expr, Filter, Operator, Root, Segment, expr, like_regex, regex};
use crate::text;
use sqln_core::failure::ExecError;

/// Reads a filter. It stops before a word that does not continue the filter, such as
/// `LIMIT`, so the next clause can follow.
pub fn parse(cursor: &mut Cursor<'_>) -> Result<Filter, ExecError> {
    parse_or(cursor, &mut Vec::new())
}

/// Reads one value of a SELECT column.
pub fn expression(cursor: &mut Cursor<'_>) -> Result<Expr, ExecError> {
    expr::parse(cursor, &[])
}

pub(super) fn parse_or(
    cursor: &mut Cursor<'_>,
    vars: &mut Vec<String>,
) -> Result<Filter, ExecError> {
    let mut left = parse_and(cursor, vars)?;
    while cursor.peek().is_some_and(|token| token.is_word("OR")) {
        cursor.advance();
        let right = parse_and(cursor, vars)?;
        left = Filter::Or(Box::new(left), Box::new(right));
    }
    Ok(left)
}

fn parse_and(cursor: &mut Cursor<'_>, vars: &mut Vec<String>) -> Result<Filter, ExecError> {
    let mut left = parse_not(cursor, vars)?;
    while cursor.peek().is_some_and(|token| token.is_word("AND")) {
        cursor.advance();
        let right = parse_not(cursor, vars)?;
        left = Filter::And(Box::new(left), Box::new(right));
    }
    Ok(left)
}

/// Each group, `NOT`, and quantifier body passes here, so the cursor counts its level.
fn parse_not(cursor: &mut Cursor<'_>, vars: &mut Vec<String>) -> Result<Filter, ExecError> {
    let result = cursor.enter().and_then(|()| not_level(cursor, vars));
    cursor.leave();
    result
}

fn not_level(cursor: &mut Cursor<'_>, vars: &mut Vec<String>) -> Result<Filter, ExecError> {
    if cursor.peek().is_some_and(|token| token.is_word("NOT")) {
        cursor.advance();
        return Ok(Filter::Not(Box::new(parse_not(cursor, vars)?)));
    }
    if cursor.peek().is_some_and(|token| token.is_operator("(")) && !value_group(cursor) {
        cursor.advance();
        let inner = parse_or(cursor, vars)?;
        expr::close(cursor)?;
        return Ok(inner);
    }
    parse_condition(cursor, vars)
}

/// Returns true when the parenthesis at the cursor holds a value, as in
/// `(value.a + 1) > 2`, and not a group of conditions.
fn value_group(cursor: &Cursor<'_>) -> bool {
    let mut depth = 0usize;
    let mut index = 0;
    while let Some(token) = cursor.peek_nth(index) {
        if token.is_operator("(") {
            depth += 1;
        } else if token.is_operator(")") {
            depth -= 1;
            if depth == 0 {
                return cursor.peek_nth(index + 1).is_some_and(continues_value);
            }
        }
        index += 1;
    }
    false
}

/// Returns true when the token can come after a value in a condition.
fn continues_value(token: &Token) -> bool {
    comparison(token).is_some()
        || expr::is_op(token)
        || [
            "IS", "IN", "NOT", "BETWEEN", "LIKE", "ILIKE", "CONTAINS", "MATCHES",
        ]
        .iter()
        .any(|word| token.is_word(word))
}

fn comparison(token: &Token) -> Option<Operator> {
    if token.kind != TokenKind::Operator {
        return None;
    }
    Some(match token.text.as_str() {
        "=" => Operator::Equal,
        "!=" => Operator::NotEqual,
        "<" => Operator::Less,
        "<=" => Operator::LessOrEqual,
        ">" => Operator::Greater,
        ">=" => Operator::GreaterOrEqual,
        _ => return None,
    })
}

/// Reads a text between quotes after `CONTAINS`, `MATCHES`, or `LIKE`.
fn text_operand(cursor: &mut Cursor<'_>) -> Result<(String, usize), ExecError> {
    let offset = cursor.offset();
    match cursor.advance() {
        Some(token) if token.kind == TokenKind::Text => Ok((token.text.clone(), offset)),
        _ => Err(error_at(text::KAFKA_NEEDS_TEXT, offset)),
    }
}

/// Reads an expression and checks it against the other side of the condition. A text
/// next to a time becomes a time. A value that gives only numbers refuses a text,
/// `true`, `false`, and `null`.
fn operand(
    cursor: &mut Cursor<'_>,
    vars: &[String],
    other: &Expr,
) -> Result<(Expr, usize), ExecError> {
    let offset = cursor.offset();
    let value = expr::parse(cursor, vars)?;
    Ok((check_operand(other, value, offset)?, offset))
}

fn check_operand(other: &Expr, value: Expr, offset: usize) -> Result<Expr, ExecError> {
    match value {
        Expr::Literal(Json::String(time)) if other.is_time() => parse_time(&time)
            .map(|time| Expr::Literal(Json::from(time)))
            .ok_or_else(|| error_at(text::KAFKA_BAD_TIME, offset)),
        Expr::Literal(ref json) if other.number_only() && !json.is_number() => {
            Err(error_at(text::KAFKA_NEEDS_NUMBER, offset))
        }
        value => Ok(value),
    }
}

/// Reads a field that holds a list, after `IN` or in `ANY`.
fn list_field(cursor: &mut Cursor<'_>, vars: &[String]) -> Result<Expr, ExecError> {
    let offset = cursor.offset();
    let bad = || error_at(text::KAFKA_NEEDS_LIST, offset);
    let token = cursor.advance().ok_or_else(bad)?;
    match expr::field(token, vars).map_err(|_| bad())? {
        Expr::Field(root, _) if !root.has_json() => Err(bad()),
        field => Ok(field),
    }
}

/// Returns true when the name can name the item of `ANY` or `EVERY`.
fn item_name(name: &str, vars: &[String]) -> bool {
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|first| first.is_alphabetic() || first == '_')
        && chars.all(|char| char.is_alphanumeric() || char == '_')
        && Root::column(name).is_none()
        && !["true", "false", "null"]
            .iter()
            .any(|word| word.eq_ignore_ascii_case(name))
        && !vars.iter().any(|var| var.eq_ignore_ascii_case(name))
}

/// Reads `ANY name IN field SATISFIES condition END`, or `EVERY` in place of `ANY`.
fn quantified(cursor: &mut Cursor<'_>, vars: &mut Vec<String>) -> Result<Filter, ExecError> {
    let every = cursor.advance().is_some_and(|token| token.is_word("EVERY"));
    let offset = cursor.offset();
    let name = cursor
        .advance()
        .map(|token| token.text.clone())
        .unwrap_or_default();
    if !item_name(&name, vars) {
        return Err(error_at(text::KAFKA_ITEM_NAME, offset));
    }
    let expect = |cursor: &mut Cursor<'_>, word: &str| {
        let offset = cursor.offset();
        if cursor.advance().is_some_and(|token| token.is_word(word)) {
            Ok(())
        } else {
            Err(error_at(text::KAFKA_QUANTIFIER, offset))
        }
    };
    expect(cursor, "IN")?;
    let list = list_field(cursor, vars)?;
    expect(cursor, "SATISFIES")?;
    vars.push(name);
    let body = parse_or(cursor, vars);
    vars.pop();
    let body = body?;
    expect(cursor, "END")?;
    Ok(Filter::Condition(Condition::Quantified {
        every,
        list,
        body: Box::new(body),
    }))
}

fn parse_condition(cursor: &mut Cursor<'_>, vars: &mut Vec<String>) -> Result<Filter, ExecError> {
    if cursor
        .peek()
        .is_some_and(|token| token.is_word("ANY") || token.is_word("EVERY"))
        && cursor
            .peek_nth(1)
            .is_some_and(|token| token.kind == TokenKind::Word)
    {
        return quantified(cursor, vars);
    }
    let start = cursor.offset();
    let left = expr::parse(cursor, vars)?;
    let offset = cursor.offset();
    let token = cursor
        .advance()
        .ok_or_else(|| error_at(text::KAFKA_NEEDS_OPERATOR, offset))?;
    if let Some(operator) = comparison(token) {
        let (right, _) = operand(cursor, vars, &left)?;
        let left = check_operand(&right, left, start)?;
        return Ok(Filter::Condition(Condition::Compare {
            left,
            operator,
            right,
        }));
    }
    if token.is_word("IS") {
        let negated = cursor.peek().is_some_and(|token| token.is_word("NOT"));
        cursor.index += usize::from(negated);
        let at = cursor.offset();
        let missing = match cursor.advance() {
            Some(token) if token.is_word("NULL") => false,
            Some(token) if token.is_word("MISSING") => true,
            _ => return Err(error_at(text::KAFKA_NEEDS_NULL, at)),
        };
        return Ok(negate(
            negated,
            Filter::Condition(Condition::Is {
                value: left,
                missing,
            }),
        ));
    }
    let negated = token.is_word("NOT");
    let (token, offset) = if negated {
        let offset = cursor.offset();
        let token = cursor
            .advance()
            .ok_or_else(|| error_at(text::KAFKA_NEEDS_OPERATOR, offset))?;
        (token, offset)
    } else {
        (token, offset)
    };
    let word = token.text.to_ascii_uppercase();
    let text_word = ["CONTAINS", "MATCHES", "LIKE", "ILIKE"].contains(&word.as_str());
    if token.kind != TokenKind::Word || text_word && left.number_only() {
        let message = if text_word {
            text::KAFKA_TEXT_OPERATOR
        } else {
            text::KAFKA_NEEDS_OPERATOR
        };
        return Err(error_at(message, offset));
    }
    let filter = match word.as_str() {
        "IN" => in_condition(cursor, vars, left, start)?,
        "BETWEEN" => {
            let (low, _) = operand(cursor, vars, &left)?;
            let at = cursor.offset();
            if !cursor.advance().is_some_and(|token| token.is_word("AND")) {
                return Err(error_at(text::KAFKA_NEEDS_AND, at));
            }
            let (high, _) = operand(cursor, vars, &left)?;
            Filter::Condition(Condition::Between {
                value: left,
                low,
                high,
            })
        }
        "CONTAINS" => {
            let (needle, _) = text_operand(cursor)?;
            Filter::Condition(Condition::Contains(left, needle.to_lowercase()))
        }
        "MATCHES" => {
            let (pattern, at) = text_operand(cursor)?;
            let regex =
                regex(&pattern, false).ok_or_else(|| error_at(text::KAFKA_BAD_REGEX, at))?;
            Filter::Condition(Condition::Matches(left, regex))
        }
        "LIKE" | "ILIKE" => {
            let (pattern, at) = text_operand(cursor)?;
            let regex =
                like_regex(&pattern, word == "ILIKE").map_err(|message| error_at(message, at))?;
            Filter::Condition(Condition::Matches(left, regex))
        }
        _ => return Err(error_at(text::KAFKA_NEEDS_OPERATOR, offset)),
    };
    Ok(negate(negated, filter))
}

fn negate(negated: bool, filter: Filter) -> Filter {
    if negated {
        Filter::Not(Box::new(filter))
    } else {
        filter
    }
}

/// Reads the rest of `IN`: a list of values between parentheses, or a field that holds
/// a list. `x IN (a, b)` is `x = a OR x = b`.
#[expect(clippy::expect_used, reason = "the loop adds one value or more")]
fn in_condition(
    cursor: &mut Cursor<'_>,
    vars: &[String],
    left: Expr,
    start: usize,
) -> Result<Filter, ExecError> {
    let compare = |left: Expr, right: Expr| {
        Filter::Condition(Condition::Compare {
            left,
            operator: Operator::Equal,
            right,
        })
    };
    if !cursor.peek().is_some_and(|token| token.is_operator("(")) {
        let Expr::Field(root, mut path) = list_field(cursor, vars)? else {
            unreachable!("a list field is a field");
        };
        path.push(Segment::Any);
        return Ok(compare(left, Expr::Field(root, path)));
    }
    cursor.advance();
    let mut filter: Option<Filter> = None;
    loop {
        let (right, _) = operand(cursor, vars, &left)?;
        let checked_left = check_operand(&right, left.clone(), start)?;
        let next = compare(checked_left, right);
        filter = Some(match filter {
            None => next,
            Some(filter) => Filter::Or(Box::new(filter), Box::new(next)),
        });
        if !cursor.peek().is_some_and(|token| token.is_operator(",")) {
            break;
        }
        cursor.advance();
    }
    expr::close(cursor)?;
    Ok(filter.expect("the list has one value or more"))
}
