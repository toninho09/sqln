//! The fields of a snippet: `${1}` and `${1:text}`. `Tab` moves between the fields after
//! an insert. Other `$` text stays, because PostgreSQL uses `$1`, `$$`, and `$tag$`.

/// A field of an expanded snippet. The limits are character offsets in the expanded
/// text; `end` is exclusive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SnippetField {
    pub number: u32,
    pub start: usize,
    pub end: usize,
}

/// Replaces each field with its text and returns the fields in the order of `Tab`: by
/// number, then by place. Field `0` is the last stop, as in other editors.
pub fn expand(text: &str) -> (String, Vec<SnippetField>) {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut length = 0;
    let mut fields = Vec::new();
    let mut index = 0;
    while index < chars.len() {
        if let Some((number, body, next)) = field_at(&chars, index) {
            let start = length;
            out.extend(body);
            length += body.len();
            fields.push(SnippetField {
                number,
                start,
                end: length,
            });
            index = next;
            continue;
        }
        out.push(chars[index]);
        length += 1;
        index += 1;
    }
    fields.sort_by_key(|field| (field.number == 0, field.number, field.start));
    (out, fields)
}

/// Reads a field at `index`: its number, its text, and the index after it.
fn field_at(chars: &[char], index: usize) -> Option<(u32, &[char], usize)> {
    if chars.get(index) != Some(&'$') || chars.get(index + 1) != Some(&'{') {
        return None;
    }
    let digits = index + 2;
    let mut cursor = digits;
    while chars.get(cursor).is_some_and(char::is_ascii_digit) {
        cursor += 1;
    }
    if cursor == digits || cursor - digits > 4 {
        return None;
    }
    let number: u32 = chars[digits..cursor]
        .iter()
        .collect::<String>()
        .parse()
        .ok()?;
    match chars.get(cursor) {
        Some('}') => Some((number, &[], cursor + 1)),
        Some(':') => {
            let body = cursor + 1;
            let close = chars[body..]
                .iter()
                .take_while(|c| **c != '\n')
                .position(|c| *c == '}')?;
            Some((number, &chars[body..body + close], body + close + 1))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fields_expand_to_their_text_in_number_order() {
        let (text, fields) = expand("SELECT ${2:*} FROM ${1:orders} WHERE ${0}");
        assert_eq!(text, "SELECT * FROM orders WHERE ");
        let order: Vec<_> = fields.iter().map(|field| field.number).collect();
        assert_eq!(order, vec![1, 2, 0]);
        assert_eq!((fields[0].start, fields[0].end), (14, 20));
        assert_eq!((fields[1].start, fields[1].end), (7, 8));
        assert_eq!((fields[2].start, fields[2].end), (27, 27));
    }

    #[test]
    fn other_dollar_text_stays() {
        let source = "SELECT $1, $$body$$, $tag$x$tag$, ${a}, ${1:open";
        let (text, fields) = expand(source);
        assert_eq!(text, source);
        assert!(fields.is_empty());
    }

    #[test]
    fn offsets_count_characters() {
        let (text, fields) = expand("-- ação ${1:é}");
        assert_eq!(text, "-- ação é");
        assert_eq!((fields[0].start, fields[0].end), (8, 9));
    }
}
