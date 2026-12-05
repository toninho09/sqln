//! The rules of CQL that are not in the lexer: the reads, and the page text of a table tab.
//! CQL has no `OFFSET`, so a page of a table tab is a text that only the connector reads.

use super::Dialect;
use super::classify::{first_keyword, is_any};

/// The syntax of CQL, for `sqln help cassandra`, the AI completion, and the MCP agent.
pub const GUIDE: &str = include_str!("cql/guide.md");

/// The first word of the text of a table page. It is not a CQL statement.
pub const PAGE: &str = "SQLN.PAGE";

/// The statements that only read. `LIST` reads roles, users, and permissions.
const READS: &[&str] = &["SELECT", "DESCRIBE", "DESC", "LIST"];

/// One page of a table tab: the rows to skip, the rows to send, and the `SELECT`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Page<'a> {
    pub offset: usize,
    pub count: usize,
    pub select: &'a str,
}

/// Returns the text of one page. The connector reads the rows before `offset` and drops
/// them, because CQL has no `OFFSET`. The `SELECT` starts on the next line.
pub fn page_text(select: &str, offset: usize, count: usize) -> String {
    format!("{PAGE} {offset} {count}\n{select}")
}

/// Reads the text of a page. Another text gives `None`.
pub fn parse_page(text: &str) -> Option<Page<'_>> {
    let rest = text.trim_start().strip_prefix(PAGE)?;
    let (line, select) = rest.split_once('\n')?;
    let mut numbers = line.split_ascii_whitespace();
    let offset = numbers.next()?.parse().ok()?;
    let count = numbers.next()?.parse().ok()?;
    if numbers.next().is_some() {
        return None;
    }
    Some(Page {
        offset,
        count,
        select,
    })
}

/// Returns true only for a statement that is known to read. A page reads when its
/// `SELECT` reads.
pub fn is_known_read(sql: &str) -> bool {
    let sql = parse_page(sql).map_or(sql, |page| page.select);
    first_keyword(sql, Dialect::Cassandra).is_some_and(|word| is_any(word, READS))
}

/// Returns true for a statement that a production connection confirms: it is not a known
/// read and it is not `USE`. `BEGIN` starts a `BATCH`, which writes.
pub fn changes_state(sql: &str) -> bool {
    !is_known_read(sql)
        && !first_keyword(sql, Dialect::Cassandra)
            .is_some_and(|word| word.eq_ignore_ascii_case("USE"))
}
