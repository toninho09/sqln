//! Reading a TSV block from the clipboard, in the format of `tsv::encode`.

const LIMIT_BYTES: usize = 1 << 20;
const LIMIT_CELLS: usize = 10_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PasteError {
    Empty,
    TooLarge,
    BadQuote,
}

/// Parses a TSV block. A trailing line break does not add an empty row.
pub fn parse(text: &str) -> Result<Vec<Vec<String>>, PasteError> {
    if text.is_empty() {
        return Err(PasteError::Empty);
    }
    if text.len() > LIMIT_BYTES {
        return Err(PasteError::TooLarge);
    }
    let bytes = text.as_bytes();
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut cells = 0usize;
    let mut index = 0usize;
    loop {
        let mut cell = String::new();
        if bytes.get(index) == Some(&b'"') {
            index += 1;
            loop {
                let Some(&byte) = bytes.get(index) else {
                    return Err(PasteError::BadQuote);
                };
                if byte == b'"' {
                    if bytes.get(index + 1) == Some(&b'"') {
                        cell.push('"');
                        index += 2;
                    } else {
                        index += 1;
                        break;
                    }
                } else {
                    let character = text[index..].chars().next().ok_or(PasteError::BadQuote)?;
                    cell.push(character);
                    index += character.len_utf8();
                }
            }
            if !matches!(bytes.get(index), None | Some(b'\t' | b'\n' | b'\r')) {
                return Err(PasteError::BadQuote);
            }
        } else {
            let start = index;
            while let Some(&byte) = bytes.get(index) {
                if matches!(byte, b'\t' | b'\n' | b'\r') {
                    break;
                }
                index += 1;
            }
            cell.push_str(&text[start..index]);
        }
        cells += 1;
        if cells > LIMIT_CELLS {
            return Err(PasteError::TooLarge);
        }
        row.push(cell);
        match bytes.get(index) {
            None => {
                rows.push(row);
                break;
            }
            Some(b'\t') => index += 1,
            Some(b'\r') => {
                index += 1;
                if bytes.get(index) == Some(&b'\n') {
                    index += 1;
                }
                rows.push(row);
                row = Vec::new();
                if index >= bytes.len() {
                    break;
                }
            }
            Some(b'\n') => {
                index += 1;
                rows.push(row);
                row = Vec::new();
                if index >= bytes.len() {
                    break;
                }
            }
            _ => return Err(PasteError::BadQuote),
        }
    }
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grid::tsv::encode;
    use crate::grid::{Row, Value};

    #[test]
    fn a_block_round_trips_the_tsv_encoder() {
        let row = |values: &[Value<'_>]| -> Row { values.iter().copied().collect() };
        let rows = vec![
            row(&[
                Value::Text("a\tb"),
                Value::Text("line\nbreak"),
                Value::Text("\"quote\""),
            ]),
            row(&[Value::Text("plain"), Value::Null, Value::Text("")]),
        ];
        let text = encode(&rows, 0, 2, 128);
        let parsed = parse(&text).unwrap();
        assert_eq!(
            parsed,
            vec![
                vec![
                    "a\tb".to_owned(),
                    "line\nbreak".to_owned(),
                    "\"quote\"".to_owned()
                ],
                vec!["plain".to_owned(), String::new(), String::new()],
            ]
        );
    }

    #[test]
    fn crlf_and_a_trailing_newline_keep_the_rows() {
        assert_eq!(
            parse("a\tb\r\nc\td\r\n").unwrap(),
            vec![
                vec!["a".to_owned(), "b".to_owned()],
                vec!["c".to_owned(), "d".to_owned()],
            ]
        );
        assert_eq!(parse("one").unwrap(), vec![vec!["one".to_owned()]]);
    }

    #[test]
    fn an_open_quote_and_an_empty_block_are_refused() {
        assert_eq!(parse("\"open"), Err(PasteError::BadQuote));
        assert_eq!(parse("\"closed\"x"), Err(PasteError::BadQuote));
        assert_eq!(parse(""), Err(PasteError::Empty));
    }

    #[test]
    fn a_block_over_the_limits_is_refused() {
        assert_eq!(
            parse(&"x".repeat(LIMIT_BYTES + 1)),
            Err(PasteError::TooLarge)
        );
        let many = vec!["x"; LIMIT_CELLS + 1].join("\t");
        assert_eq!(parse(&many), Err(PasteError::TooLarge));
    }
}
