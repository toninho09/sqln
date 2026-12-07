//! The words of the clause at the end of a statement of a metrics or a logs language:
//! `OVER <range> [STEP <step>]`, `AT <time>`, `LIMIT <n>`, and `TAIL`. A clause word
//! counts only at the end of the text, at bracket depth 0, outside the strings, and
//! outside a `#` comment. Prometheus and Loki share this scan.

use super::window::{self, Window};

pub(crate) const OVER: &str = "OVER";
pub(crate) const AT: &str = "AT";
pub(crate) const STEP: &str = "STEP";
pub(crate) const LIMIT: &str = "LIMIT";
pub(crate) const TAIL: &str = "TAIL";

/// The clause words of PromQL.
pub(crate) const PROMETHEUS_WORDS: [&str; 3] = [OVER, AT, STEP];
/// The clause words of LogQL.
pub(crate) const LOKI_WORDS: [&str; 5] = [OVER, AT, STEP, LIMIT, TAIL];

/// One word of the clause that the scan found outside the strings and the brackets.
pub(crate) struct ClauseWord {
    pub start: usize,
    pub word: &'static str,
}

/// Finds clause words outside brackets, strings, and comments. A clause follows
/// an operand. A leading clause with a numeric value has no expression.
pub(crate) fn clause_words(text: &str, words: &[&'static str]) -> Vec<ClauseWord> {
    let bytes = text.as_bytes();
    let is_word = |byte: u8| window::is_word_char(char::from(byte));
    let mut found = Vec::new();
    let mut depth = 0usize;
    let mut quote = None::<u8>;
    let mut started = false;
    let mut operand = false;
    let mut modifier = false;
    let mut pipeline = false;
    let mut optional_label = false;
    let loki = words == LOKI_WORDS;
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
                    pipeline = false;
                    optional_label = false;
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
                let rest = &text[end..];
                let leading_value = !started
                    && bytes[end..]
                        .iter()
                        .find(|byte| !byte.is_ascii_whitespace())
                        .is_some_and(u8::is_ascii_digit);
                if (operand || leading_value || !found.is_empty())
                    && let Some(word) = words.iter().find(|word| token == word.as_bytes())
                    && !(loki && is_label(word, rest, optional_label))
                {
                    found.push(ClauseWord { start: index, word });
                }
                modifier = ["on", "ignoring", "group_left", "group_right"]
                    .iter()
                    .any(|word| token.eq_ignore_ascii_case(word.as_bytes()));
                let needs_label = loki
                    && pipeline
                    && matches!(token, b"drop" | b"keep" | b"label_format" | b"unwrap");
                optional_label = loki && pipeline && matches!(token, b"json" | b"logfmt");
                let rest = if optional_label && token == b"logfmt" {
                    skip_logfmt_flags(rest)
                } else {
                    rest
                };
                pipeline = false;
                operand = !needs_label
                    && !modifier
                    && ![
                        "and", "or", "unless", "atan2", "bool", "offset", "by", "without",
                    ]
                    .iter()
                    .any(|word| token.eq_ignore_ascii_case(word.as_bytes()));
                started = true;
                index = text.len() - rest.len();
                continue;
            }
            _ if depth == 0 && !byte.is_ascii_whitespace() => {
                started = true;
                operand = false;
                pipeline = byte == b'|';
                optional_label = false;
            }
            _ => {}
        }
        index += 1;
    }
    found
}

/// A LogQL label can precede an operator or a comma. An extracted label can also end
/// the expression. A bare TAIL at the end starts a live query.
fn is_label(word: &str, rest: &str, optional_label: bool) -> bool {
    let next = skip_space_and_comments(rest);
    next.starts_with(['=', '!', '<', '>', ','])
        || optional_label
            && (next.starts_with('|')
                || word != TAIL && (next.is_empty() || LOKI_WORDS.contains(&first_token(next).0)))
}

/// Skips the flags before the optional label list of a LogQL logfmt parser.
fn skip_logfmt_flags(mut rest: &str) -> &str {
    loop {
        let next = skip_space_and_comments(rest);
        if !next.starts_with("--") {
            return rest;
        }
        match first_token(next) {
            ("--strict" | "--keep-empty", next) => rest = next,
            _ => return rest,
        }
    }
}

/// Returns the texts of the range and of the step of the first `OVER` clause of a
/// statement, such as `6h` and `1m`. The step is empty when the clause has none.
/// Returns `None` when the statement has no `OVER` clause. The range bar of a result
/// shows them.
pub(crate) fn over_text(text: &str, words: &[&'static str]) -> Option<(String, String)> {
    let clause = clause_words(text, words)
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

/// Returns the first token after the first `word` of the clause, such as the `100` of
/// `LIMIT 100`. Returns `None` when the clause has no such word.
pub(crate) fn word_value(text: &str, words: &[&'static str], word: &'static str) -> Option<String> {
    let clause = clause_words(text, words)
        .into_iter()
        .find(|found| found.word == word)?;
    let tail = &text[clause.start + word.len()..];
    Some(first_token(tail.trim_start()).0.to_owned())
}

/// Reads the window of `OVER`: a duration from now, or two times with `..`. An
/// optional `STEP <duration>` sets the step. Without `STEP`, the step keeps the
/// points at 240 or below. It returns the text after the clause.
pub(crate) fn over_window(tail: &str) -> Result<(Window, &str), String> {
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
    let auto = window::auto_step(end - start);
    let (step, rest) = match first_token(rest) {
        ("", rest) => (auto, rest),
        (STEP, rest) => {
            let (value, rest) = first_token(rest);
            let step = if value == "auto" {
                auto
            } else {
                window::parse_duration(value)
                    .filter(|step| step.is_finite() && *step > 0.0)
                    .ok_or_else(|| "STEP needs auto or a positive duration.".to_owned())?
            };
            (step, rest)
        }
        _ => (auto, rest),
    };
    Ok((Window::Range { start, end, step }, rest))
}

/// Reads the window of `AT`: one time. It returns the text after the clause.
pub(crate) fn at_window(tail: &str) -> Result<(Window, &str), String> {
    let (value, rest) = first_token(tail.trim_start());
    let Some(time) = window::parse_time(value) else {
        return Err("AT needs a time.".to_owned());
    };
    Ok((Window::At(time), rest))
}

fn skip_space_and_comments(part: &str) -> &str {
    let mut part = part.trim_start();
    while part.starts_with('#') {
        part = part
            .split_once('\n')
            .map_or("", |(_, rest)| rest.trim_start());
    }
    part
}

/// Splits the first word of a clause part from the rest. Skips comments.
pub(crate) fn first_token(part: &str) -> (&str, &str) {
    let part = skip_space_and_comments(part);
    let end = part
        .find(|c: char| c.is_whitespace() || c == '#')
        .unwrap_or(part.len());
    (&part[..end], skip_space_and_comments(&part[end..]))
}

/// The current time in Unix seconds.
pub(crate) fn unix_now() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0.0, |time| time.as_secs_f64())
}
