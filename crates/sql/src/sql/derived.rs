//! The columns of a result that a statement computes from a hidden column. A mask by name
//! alone misses `SELECT email AS e`, `SELECT upper(email)`, and `SELECT e FROM (SELECT
//! email AS e ...)`. This reads the select lists of the text and follows the aliases.
//! It is best effort: a view, a `SELECT *` over a renamed column, or a function that the
//! server runs can still show a value. The mask is a guard against a slip, not a policy.

use std::collections::HashSet;

use sqln_core::mask::{ColumnMask, Derived};

use super::Dialect;
use super::dialect::Language;
use super::lexer::{Token, TokenKind, tokenize};

/// The words that end a select list at its own depth.
const LIST_END: [&str; 9] = [
    "from",
    "where",
    "union",
    "except",
    "intersect",
    "group",
    "order",
    "limit",
    "having",
];
/// The last words of an expression that are not an alias.
const NOT_ALIAS: [&str; 7] = ["end", "null", "true", "false", "asc", "desc", "unbounded"];
/// The most passes of the alias search: a chain of renames is short.
const PASSES: usize = 8;

struct Piece<'a> {
    kind: TokenKind,
    text: &'a str,
    depth: usize,
}

impl Piece<'_> {
    fn is_name(&self) -> bool {
        matches!(self.kind, TokenKind::Word | TokenKind::QuotedIdentifier)
    }

    fn is(&self, word: &str) -> bool {
        self.kind == TokenKind::Word && self.text.eq_ignore_ascii_case(word)
    }

    fn punct(&self, mark: &str) -> bool {
        self.kind == TokenKind::Punctuation && self.text == mark
    }

    /// The name without its quotes, in lower case.
    fn name(&self) -> String {
        self.text
            .trim_matches(|c| matches!(c, '"' | '`' | '[' | ']'))
            .to_lowercase()
    }
}

/// One item of a select list.
struct Item {
    tainted: bool,
    wildcard: bool,
}

/// Finds what `sql` computes from the columns that `mask` hides. Returns `None` for a
/// language without select lists, and when nothing is derived.
pub fn derived_columns(sql: &str, dialect: Dialect, mask: &ColumnMask) -> Option<Derived> {
    if !matches!(dialect.language(), Language::Sql | Language::Cql) {
        return None;
    }
    let pieces = pieces(sql, dialect);
    let lists: Vec<(usize, usize, usize)> = pieces
        .iter()
        .enumerate()
        .filter(|(_, piece)| piece.is("select"))
        .map(|(start, piece)| (start, list_end(&pieces, start), piece.depth))
        .collect();
    let mut aliases: HashSet<String> = HashSet::new();
    let mut items: Vec<(usize, Vec<Item>)> = Vec::new();
    for _ in 0..PASSES {
        let before = aliases.len();
        items = lists
            .iter()
            .map(|&(start, end, depth)| {
                (
                    depth,
                    read_list(&pieces[start + 1..end], depth, mask, &mut aliases),
                )
            })
            .collect();
        if aliases.len() == before {
            break;
        }
    }
    let outer = lists.iter().map(|list| list.2).min()?;
    let result: Vec<&Vec<Item>> = items
        .iter()
        .filter(|(depth, _)| *depth == outer)
        .map(|(_, list)| list)
        .collect();
    let wildcard = result
        .iter()
        .any(|list| list.iter().any(|item| item.wildcard));
    let positions = (!wildcard).then(|| {
        let width = result.iter().map(|list| list.len()).max().unwrap_or(0);
        (0..width)
            .map(|at| {
                result
                    .iter()
                    .any(|list| list.get(at).is_some_and(|item| item.tainted))
            })
            .collect::<Vec<bool>>()
    });
    let any_position = positions
        .as_ref()
        .is_some_and(|flags| flags.contains(&true));
    if !any_position && aliases.is_empty() {
        return None;
    }
    let mut aliases: Vec<String> = aliases.into_iter().collect();
    aliases.sort_unstable();
    Some(Derived {
        items: positions,
        aliases,
    })
}

/// The tokens of `sql` without comments, each with the depth of its parentheses.
fn pieces(sql: &str, dialect: Dialect) -> Vec<Piece<'_>> {
    let mut depth = 0usize;
    tokenize(sql, dialect)
        .into_iter()
        .filter(|token| token.kind != TokenKind::Comment)
        .map(|token: Token| {
            let text = &sql[token.start()..token.end()];
            if token.kind == TokenKind::Punctuation && text == ")" {
                depth = depth.saturating_sub(1);
            }
            let piece = Piece {
                kind: token.kind,
                text,
                depth,
            };
            if token.kind == TokenKind::Punctuation && text == "(" {
                depth += 1;
            }
            piece
        })
        .collect()
}

/// The index where the select list that starts at `select` ends.
fn list_end(pieces: &[Piece], select: usize) -> usize {
    let depth = pieces[select].depth;
    pieces[select + 1..]
        .iter()
        .position(|piece| {
            piece.depth < depth
                || (piece.depth == depth
                    && (piece.punct(";") || LIST_END.iter().any(|word| piece.is(word))))
        })
        .map_or(pieces.len(), |at| select + 1 + at)
}

/// Reads the items of one select list, and adds the aliases that carry a hidden column.
fn read_list(
    list: &[Piece],
    depth: usize,
    mask: &ColumnMask,
    aliases: &mut HashSet<String>,
) -> Vec<Item> {
    let list = match list.first() {
        Some(first) if first.is("distinct") || first.is("all") => &list[1..],
        _ => list,
    };
    list.split(|piece| piece.depth == depth && piece.punct(","))
        .filter(|item| !item.is_empty())
        .map(|item| {
            let (body, alias) = split_alias(item);
            let wildcard = item.last().is_some_and(|last| last.punct("*"));
            let tainted = body.iter().enumerate().any(|(at, piece)| {
                let call = body.get(at + 1).is_some_and(|next| next.punct("("));
                piece.is_name()
                    && !call
                    && (mask.hides(&piece.name()) || aliases.contains(&piece.name()))
            });
            if let (true, Some(alias)) = (tainted, alias) {
                aliases.insert(alias);
            }
            Item { tainted, wildcard }
        })
        .collect()
}

/// Splits an item into its expression and its alias.
fn split_alias<'a, 'b>(item: &'b [Piece<'a>]) -> (&'b [Piece<'a>], Option<String>) {
    let [.., before, last] = item else {
        return (item, None);
    };
    if !last.is_name() {
        return (item, None);
    }
    if before.is("as") {
        return (&item[..item.len() - 2], Some(last.name()));
    }
    let implicit = (before.is_name() || before.punct(")"))
        && !NOT_ALIAS.iter().any(|word| last.is(word))
        && !(before.kind == TokenKind::Word && is_operator_word(before.text));
    if implicit {
        (&item[..item.len() - 1], Some(last.name()))
    } else {
        (item, None)
    }
}

/// A word that continues an expression, so the word after it is not an alias.
fn is_operator_word(word: &str) -> bool {
    [
        "and", "or", "not", "is", "in", "like", "between", "when", "then", "else", "case",
    ]
    .iter()
    .any(|operator| word.eq_ignore_ascii_case(operator))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn derive(sql: &str) -> Option<Derived> {
        let mask = ColumnMask::new(["email", "*_token"]).unwrap();
        derived_columns(sql, Dialect::Postgres, &mask)
    }

    fn positions(sql: &str) -> Vec<bool> {
        derive(sql)
            .and_then(|derived| derived.items)
            .unwrap_or_default()
    }

    #[test]
    fn an_alias_and_an_expression_of_a_hidden_column_are_flagged_by_position() {
        assert_eq!(
            positions("SELECT id, email AS e, upper(u.email), name FROM u"),
            [false, true, true, false]
        );
        assert_eq!(positions("SELECT id, email e FROM u"), [false, true]);
        assert_eq!(positions("SELECT \"Email\" AS \"x\" FROM u"), [true]);
        assert_eq!(
            positions("SELECT api_token::text, id FROM u"),
            [true, false]
        );
    }

    #[test]
    fn a_statement_without_a_hidden_column_derives_nothing() {
        assert_eq!(derive("SELECT id, name FROM u WHERE email = 'a'"), None);
        assert_eq!(derive("SELECT count(*) FROM u"), None);
        // The name of a function is not a column.
        assert_eq!(derive("SELECT email(1) FROM u"), None);
    }

    #[test]
    fn an_alias_is_followed_through_a_subquery_and_a_cte() {
        let sub = derive("SELECT * FROM (SELECT email AS e, id FROM u) t").unwrap();
        assert_eq!(sub.items, None);
        assert_eq!(sub.aliases, ["e"]);
        let cte = derive("WITH x AS (SELECT email AS e FROM u) SELECT e AS f, 1 FROM x").unwrap();
        assert_eq!(cte.items, Some(vec![true, false]));
        assert!(cte.aliases.contains(&"f".to_owned()));
        let outer_first = derive("SELECT e FROM (SELECT email e FROM u) t").unwrap();
        assert_eq!(outer_first.items, Some(vec![true]));
    }

    #[test]
    fn each_branch_of_a_union_counts() {
        assert_eq!(
            positions("SELECT id, name FROM a UNION ALL SELECT id, email FROM b"),
            [false, true]
        );
    }

    #[test]
    fn a_case_expression_is_not_an_alias_and_the_hidden_column_inside_is_found() {
        assert_eq!(
            positions("SELECT CASE WHEN email IS NULL THEN 0 ELSE 1 END, id FROM u"),
            [true, false]
        );
    }

    #[test]
    fn a_language_without_a_select_list_derives_nothing() {
        let mask = ColumnMask::new(["email"]).unwrap();
        assert_eq!(derived_columns("GET email", Dialect::Redis, &mask), None);
    }
}
