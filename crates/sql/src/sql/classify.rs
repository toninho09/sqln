//! Statement classes that change how a connector reads a result.

use super::Dialect;
use super::dialect::Language;
use super::lexer::{Token, TokenKind, tokenize};

const READ_STARTS: &[&str] = &[
    "SELECT", "WITH", "VALUES", "TABLE", "SHOW", "DESC", "DESCRIBE", "EXPLAIN",
];

/// A statement with one of these words can change data.
const WRITE_WORDS: &[&str] = &[
    "INTO", "INSERT", "UPDATE", "DELETE", "MERGE", "ANALYZE", "ANALYSE",
];

/// These words can stand before a parenthesis, and they are not function calls.
const SYNTAX_WORDS: &[&str] = &[
    "ALL",
    "AND",
    "ANY",
    "AS",
    "BETWEEN",
    "BY",
    "CASE",
    "CAST",
    "DISTINCT",
    "ELSE",
    "EXCEPT",
    "EXISTS",
    "FILTER",
    "FROM",
    "HAVING",
    "ILIKE",
    "IN",
    "INTERSECT",
    "INTERVAL",
    "JOIN",
    "LATERAL",
    "LIKE",
    "NOT",
    "ON",
    "OR",
    "OVER",
    "SELECT",
    "SOME",
    "THEN",
    "UNION",
    "USING",
    "VALUES",
    "WHEN",
    "WHERE",
    "WITHIN",
];

/// The main verbs of a statement. `WITH` comes before one of them.
pub(super) const VERBS: &[&str] = &[
    "SELECT", "INSERT", "UPDATE", "DELETE", "MERGE", "REPLACE", "VALUES", "TABLE",
];

/// The words that open a transaction.
const TRANSACTION_BEGIN: &[&str] = &["BEGIN", "START"];

/// The words that end a transaction. `ROLLBACK TO` returns to a savepoint and keeps it.
const TRANSACTION_END: &[&str] = &["COMMIT", "END", "ROLLBACK", "ABORT"];

/// The words of a savepoint, inside a transaction that stays open.
const TRANSACTION_POINT: &[&str] = &["SAVEPOINT", "RELEASE"];

/// The other statements that control the session. The question of a run skips them and
/// the transaction words.
const SESSION_WORDS: &[&str] = &["USE"];

/// What a statement does to the transaction of its session.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransactionControl {
    Begin,
    End,
}

/// Returns the change that a statement makes to the transaction of its session. A
/// savepoint, `RELEASE`, and `ROLLBACK TO` keep the transaction, so they give `None`, as
/// any other statement does.
pub fn transaction_control(sql: &str, dialect: Dialect) -> Option<TransactionControl> {
    let words = top_level_words(sql, dialect);
    let first = words.first()?;
    if is_any(first, TRANSACTION_BEGIN) {
        return Some(TransactionControl::Begin);
    }
    if !is_any(first, TRANSACTION_END) {
        return None;
    }
    // `ROLLBACK [WORK | TRANSACTION] TO [SAVEPOINT] name`.
    let to_savepoint = words
        .iter()
        .skip(1)
        .find(|word| !is_any(word, &["WORK", "TRANSACTION", "TRAN"]))
        .is_some_and(|word| word.eq_ignore_ascii_case("TO"));
    (!to_savepoint).then_some(TransactionControl::End)
}

/// Returns true for a word that starts a statement of transaction control.
fn is_transaction_word(word: &str) -> bool {
    is_any(word, TRANSACTION_BEGIN)
        || is_any(word, TRANSACTION_END)
        || is_any(word, TRANSACTION_POINT)
}

/// These Redis commands only read, and the question of a run skips them. A name out of
/// this list asks: the question must answer without the network, and a command of a
/// module then costs one key and no data.
const REDIS_READS: &[&str] = &[
    "BITCOUNT",
    "BITFIELD_RO",
    "BITPOS",
    "COMMAND",
    "DBSIZE",
    "DUMP",
    "ECHO",
    "EXISTS",
    "EXPIRETIME",
    "GEODIST",
    "GEOHASH",
    "GEOPOS",
    "GEORADIUSBYMEMBER_RO",
    "GEORADIUS_RO",
    "GEOSEARCH",
    "GET",
    "GETBIT",
    "GETRANGE",
    "HEXISTS",
    "HGET",
    "HGETALL",
    "HKEYS",
    "HLEN",
    "HMGET",
    "HRANDFIELD",
    "HSCAN",
    "HSTRLEN",
    "HVALS",
    "INFO",
    "KEYS",
    "LASTSAVE",
    "LCS",
    "LINDEX",
    "LLEN",
    "LPOS",
    "LRANGE",
    "MGET",
    "PEXPIRETIME",
    "PFCOUNT",
    "PING",
    "PSUBSCRIBE",
    "PTTL",
    "RANDOMKEY",
    "SCAN",
    "SCARD",
    "SDIFF",
    "SINTER",
    "SINTERCARD",
    "SISMEMBER",
    "SMEMBERS",
    "SMISMEMBER",
    "SORT_RO",
    "SRANDMEMBER",
    "SSCAN",
    "SSUBSCRIBE",
    "STRLEN",
    "SUBSCRIBE",
    "SUBSTR",
    "SUNION",
    "TIME",
    "TTL",
    "TYPE",
    "XINFO",
    "XLEN",
    "XPENDING",
    "XRANGE",
    "XREAD",
    "XREVRANGE",
    "ZCARD",
    "ZCOUNT",
    "ZDIFF",
    "ZINTER",
    "ZINTERCARD",
    "ZLEXCOUNT",
    "ZMSCORE",
    "ZRANDMEMBER",
    "ZRANGE",
    "ZRANGEBYLEX",
    "ZRANGEBYSCORE",
    "ZRANK",
    "ZREVRANGE",
    "ZREVRANGEBYLEX",
    "ZREVRANGEBYSCORE",
    "ZREVRANK",
    "ZSCAN",
    "ZSCORE",
    "ZUNION",
];

/// These Redis commands turn the connection into a stream that has no end.
const REDIS_CONTINUOUS: &[&str] = &[
    "SUBSCRIBE",
    "PSUBSCRIBE",
    "SSUBSCRIBE",
    "MONITOR",
    "SYNC",
    "PSYNC",
];

/// The Kafka commands of SQLN. Each one only reads.
const KAFKA_COMMANDS: &[&str] = &[
    "SELECT",
    "TOPICS",
    "PARTITIONS",
    "CONSUME",
    "TAIL",
    "GROUPS",
    "GROUP",
];

/// These Redis commands control the session, as `BEGIN` and `USE` do in SQL. Each command
/// of a `MULTI` block has its own line, so it counts by itself.
const REDIS_SESSION: &[&str] = &["SELECT", "MULTI", "EXEC", "DISCARD", "WATCH", "UNWATCH"];

/// A statement with one of these words stays out of the query history.
const SECRET_WORDS: &[&str] = &[
    "PASSWORD",
    "PASSWD",
    "IDENTIFIED",
    "REQUIREPASS",
    "MASTERAUTH",
];

/// A Redis command with one of these names can carry a password.
/// Redis commands that can hold a password. `MIGRATE` takes one after `AUTH` or `AUTH2`.
const SECRET_COMMANDS: &[&str] = &["AUTH", "ACL", "HELLO", "MIGRATE"];

/// The functions that the structure queries of SQLite and DuckDB call. A read-only
/// connection of libSQL or DuckDB refuses a statement with another function call.
const CATALOG_FUNCTIONS: &[&str] = &[
    "DUCKDB_COLUMNS",
    "DUCKDB_CONSTRAINTS",
    "DUCKDB_INDEXES",
    "LIST_AGGREGATE",
    "LIST_CONTAINS",
    "PRAGMA_FOREIGN_KEY_LIST",
    "PRAGMA_INDEX_INFO",
    "PRAGMA_INDEX_LIST",
    "PRAGMA_TABLE_XINFO",
];

/// Common functions of the two network databases that change no data.
const PURE_FUNCTIONS: &[&str] = &[
    "ABS",
    "AGE",
    "ARRAY_AGG",
    "ARRAY_LENGTH",
    "AVG",
    "BTRIM",
    "CEIL",
    "CEILING",
    "CHAR_LENGTH",
    "CHARACTER_LENGTH",
    "COALESCE",
    "CONCAT",
    "CONCAT_WS",
    "COUNT",
    "CUME_DIST",
    "CURRENT_DATE",
    "CURRENT_TIME",
    "CURRENT_TIMESTAMP",
    "DATE",
    "DATE_FORMAT",
    "DATE_PART",
    "DATE_TRUNC",
    "DAY",
    "DENSE_RANK",
    "EXP",
    "EXTRACT",
    "FIRST_VALUE",
    "FLOOR",
    "FORMAT",
    "GENERATE_SERIES",
    "GREATEST",
    "GROUP_CONCAT",
    "HOUR",
    "IF",
    "IFNULL",
    "INITCAP",
    "JSON_AGG",
    "JSON_ARRAYAGG",
    "JSON_EXTRACT",
    "JSON_OBJECTAGG",
    "JSONB_AGG",
    "LAG",
    "LAST_VALUE",
    "LEAD",
    "LEAST",
    "LEFT",
    "LENGTH",
    "LN",
    "LOCALTIME",
    "LOCALTIMESTAMP",
    "LOG",
    "LOWER",
    "LPAD",
    "LTRIM",
    "MAX",
    "MD5",
    "MIN",
    "MINUTE",
    "MOD",
    "MONTH",
    "NOW",
    "NTH_VALUE",
    "NTILE",
    "NULLIF",
    "OCTET_LENGTH",
    "PERCENT_RANK",
    "POSITION",
    "POWER",
    "RANK",
    "REGEXP_REPLACE",
    "REPEAT",
    "REPLACE",
    "REVERSE",
    "RIGHT",
    "ROUND",
    "ROW_NUMBER",
    "RPAD",
    "RTRIM",
    "SECOND",
    "SIGN",
    "SPLIT_PART",
    "SQRT",
    "STDDEV",
    "STRING_AGG",
    "STRPOS",
    "SUBSTR",
    "SUBSTRING",
    "SUM",
    "TIME",
    "TIMESTAMP",
    "TO_CHAR",
    "TO_DATE",
    "TO_NUMBER",
    "TO_TIMESTAMP",
    "TRIM",
    "TRUNC",
    "TRUNCATE",
    "UNNEST",
    "UPPER",
    "VARIANCE",
    "YEAR",
];

pub(super) fn is_any(word: &str, list: &[&str]) -> bool {
    list.iter().any(|item| word.eq_ignore_ascii_case(item))
}

/// Lists the words of the main level: outside parentheses and without comments.
pub(super) fn top_level_words(sql: &str, dialect: Dialect) -> Vec<&str> {
    let mut depth = 0_usize;
    let mut words = Vec::new();
    // A word after `.` is a part of a name, such as `system.settings`, not a keyword.
    let mut after_dot = false;
    for token in tokenize(sql, dialect) {
        let text = &sql[token.start()..token.end()];
        match token.kind {
            TokenKind::Punctuation if text == "(" => depth += 1,
            TokenKind::Punctuation if text == ")" => depth = depth.saturating_sub(1),
            TokenKind::Word if depth == 0 && !after_dot => words.push(text),
            _ => {}
        }
        if token.kind != TokenKind::Comment {
            after_dot = token.kind == TokenKind::Punctuation && text == ".";
        }
    }
    words
}

/// Returns the verb of a statement. After `WITH`, it is the first verb of the main level.
pub(super) fn main_verb<'a>(words: &[&'a str]) -> Option<&'a str> {
    let first = *words.first()?;
    if first.eq_ignore_ascii_case("WITH") {
        words.iter().copied().find(|word| is_any(word, VERBS))
    } else {
        Some(first)
    }
}

/// Returns the first word of a statement, after its comments. A statement that starts
/// with another token, such as a name in quotes, has no first word.
pub fn first_keyword(sql: &str, dialect: Dialect) -> Option<&str> {
    let tokens = tokenize(sql, dialect);
    let first = tokens
        .iter()
        .find(|token| token.kind != TokenKind::Comment)?;
    (first.kind == TokenKind::Word).then(|| &sql[first.start()..first.end()])
}

/// The words after `SET` that reach past the session: a server setting, a saved
/// setting, or a password.
const SERVER_SET_WORDS: &[&str] = &["GLOBAL", "PERSIST", "PERSIST_ONLY", "PASSWORD"];

/// Returns true for one statement that only sets the session: `SET`, `RESET`, or `USE`,
/// without `GLOBAL`, `PERSIST`, or `PASSWORD`. A read-only connection runs only these
/// as its startup SQL, because the startup runs before the session turns read-only.
pub fn is_session_setup(sql: &str, dialect: Dialect) -> bool {
    let tokens = tokenize(sql, dialect);
    let mut words = tokens
        .iter()
        .filter(|token| token.kind == TokenKind::Word)
        .map(|token| &sql[token.start()..token.end()]);
    let Some(first) = words.next() else {
        return false;
    };
    let delimiters = tokens
        .iter()
        .filter(|token| {
            token.kind == TokenKind::Punctuation && &sql[token.start()..token.end()] == ";"
        })
        .count();
    let only_trailing = delimiters == 0 || (delimiters == 1 && sql.trim_end().ends_with(';'));
    only_trailing
        && is_any(first, &["SET", "RESET", "USE"])
        && !words.any(|word| is_any(word, SERVER_SET_WORDS))
}

/// Returns true for one statement that leaves state in its session for a later run: a
/// session `SET` (not `SET LOCAL`, which ends with its transaction), a `USE`, or a
/// `CREATE TEMP TABLE`. A session that returns to the pool loses this state.
pub fn keeps_session_state(sql: &str, dialect: Dialect) -> bool {
    let tokens = tokenize(sql, dialect);
    let words: Vec<&str> = tokens
        .iter()
        .filter(|token| token.kind == TokenKind::Word)
        .take(3)
        .map(|token| &sql[token.start()..token.end()])
        .collect();
    match words.as_slice() {
        [first, rest @ ..] if is_any(first, &["SET", "USE"]) => {
            is_session_setup(sql, dialect)
                && !rest
                    .first()
                    .is_some_and(|word| word.eq_ignore_ascii_case("LOCAL"))
        }
        [create, temporary, ..] if create.eq_ignore_ascii_case("CREATE") => {
            is_any(temporary, &["TEMP", "TEMPORARY"])
        }
        _ => false,
    }
}

/// Returns true for a Redis command out of the known reads. A name in quotes also asks,
/// because the server reads that name as the command.
fn redis_changes_state(sql: &str) -> bool {
    !first_keyword(sql, Dialect::Redis)
        .is_some_and(|word| is_any(word, REDIS_READS) || is_any(word, REDIS_SESSION))
}

/// Returns true only for a known Redis read, without session-control commands.
pub fn is_known_redis_read(sql: &str) -> bool {
    first_keyword(sql, Dialect::Redis).is_some_and(|word| is_any(word, REDIS_READS))
}

/// Returns true only for a known Kafka command. Each known command only reads.
pub fn is_known_kafka_read(sql: &str) -> bool {
    first_keyword(sql, Dialect::Kafka).is_some_and(|word| is_any(word, KAFKA_COMMANDS))
}

/// Returns true for a statement that sends rows until the user stops it. A source with
/// such commands adds its rule here. In Redis, `XREAD` with `BLOCK` before `STREAMS` reads
/// again after each answer. `XREADGROUP` also needs `>` for each stream. In Kafka, `TAIL`
/// waits for messages.
pub fn is_continuous(sql: &str, dialect: Dialect) -> bool {
    match dialect.language() {
        Language::Redis => is_continuous_redis(sql),
        Language::Kafka => is_continuous_kafka(sql),
        Language::Loki => dialect.sql().is_continuous(sql),
        // The agent and the connector of MongoDB find a command without an end.
        Language::Sql
        | Language::Mongodb
        | Language::Elasticsearch
        | Language::Prometheus
        | Language::Cql => false,
    }
}

fn is_continuous_kafka(sql: &str) -> bool {
    let dialect = Dialect::Kafka;
    let tokens = tokenize(sql, dialect);
    let mut code: Vec<_> = tokens
        .iter()
        .filter(|token| token.kind != TokenKind::Comment)
        .collect();
    let is_word = |token: &&super::Token, word: &str| {
        token.kind == TokenKind::Word && sql[token.start()..token.end()].eq_ignore_ascii_case(word)
    };
    if code.first().is_some_and(|token| is_word(token, "TAIL")) {
        return true;
    }
    if code.last().is_some_and(|token| {
        token.kind == TokenKind::Punctuation && &sql[token.start()..token.end()] == ";"
    }) {
        code.pop();
    }
    code.len() >= 3
        && is_word(&code[0], "SELECT")
        && is_word(&code[code.len() - 2], "EMIT")
        && is_word(&code[code.len() - 1], "CHANGES")
}

fn is_continuous_redis(sql: &str) -> bool {
    let words = redis_words(sql);
    let Some(&(TokenKind::Word, command)) = words.first() else {
        return false;
    };
    if is_any(command, REDIS_CONTINUOUS) {
        return true;
    }
    if !is_any(command, &["XREAD", "XREADGROUP"]) {
        return false;
    }
    let mut block = false;
    let mut at = 1;
    // The group and the consumer after `GROUP` are names, so they can be `BLOCK`.
    while let Some(&(kind, word)) = words.get(at) {
        if word.eq_ignore_ascii_case("STREAMS") {
            break;
        }
        if word.eq_ignore_ascii_case("GROUP") {
            at += 2;
        } else if kind == TokenKind::Word && word.eq_ignore_ascii_case("BLOCK") {
            block = true;
        }
        at += 1;
    }
    if !block || at >= words.len() {
        return false;
    }
    if command.eq_ignore_ascii_case("XREAD") {
        return true;
    }
    // A group waits only for new entries: the server answers an id at once with the
    // entries that wait for an acknowledgement.
    let streams = &words[at + 1..];
    !streams.is_empty()
        && streams.len().is_multiple_of(2)
        && streams[streams.len() / 2..]
            .iter()
            .all(|&(_, id)| id == ">")
}

/// Splits a Redis command into its words, without comments. Tokens without a space between
/// them are one word, so an id such as `1-0` stays one word. The kind is the kind of the
/// first token.
fn redis_words(sql: &str) -> Vec<(TokenKind, &str)> {
    let mut words: Vec<(TokenKind, usize, usize)> = Vec::new();
    for token in tokenize(sql, Dialect::Redis) {
        if token.kind == TokenKind::Comment {
            continue;
        }
        match words.last_mut() {
            Some(last) if last.2 == token.start() => last.2 = token.end(),
            _ => words.push((token.kind, token.start(), token.end())),
        }
    }
    words
        .into_iter()
        .map(|(kind, start, end)| (kind, &sql[start..end]))
        .collect()
}

/// Returns true for a statement that a production connection confirms: it is not a
/// plain read and it does not control the session.
pub fn changes_state(sql: &str, dialect: Dialect) -> bool {
    match dialect.language() {
        Language::Redis => redis_changes_state(sql),
        Language::Kafka => !is_known_read(sql, dialect),
        Language::Cql
        | Language::Mongodb
        | Language::Elasticsearch
        | Language::Prometheus
        | Language::Loki => dialect.sql().changes_state(sql),
        // Each statement of a text counts: `BEGIN; DROP TABLE t` changes the data.
        // The parts cover the whole text, so a comment stays with its statement.
        Language::Sql => {
            let statements = super::statement::split(sql, dialect);
            // A text of comments has no statement, but a MySQL executable comment runs.
            if statements.is_empty() {
                return has_executable_comment(sql, &tokenize(sql, dialect), dialect);
            }
            let mut start = 0;
            statements.iter().enumerate().any(|(index, statement)| {
                let end = if index + 1 == statements.len() {
                    sql.len()
                } else {
                    statement.end_with_delimiter
                };
                let part = &sql[start..end];
                start = end;
                sql_changes_state(part, dialect)
            })
        }
    }
}

fn sql_changes_state(sql: &str, dialect: Dialect) -> bool {
    let words = top_level_words(sql, dialect);
    !is_plain_read(sql, dialect)
        && !words
            .first()
            .is_some_and(|word| is_any(word, SESSION_WORDS) || is_transaction_word(word))
}

/// Returns true only for a statement that is known to read: a known command of a
/// command-line source, or a plain read of SQL.
pub fn is_known_read(sql: &str, dialect: Dialect) -> bool {
    match dialect.language() {
        Language::Redis => is_known_redis_read(sql),
        Language::Kafka => is_known_kafka_read(sql),
        Language::Mongodb
        | Language::Elasticsearch
        | Language::Prometheus
        | Language::Loki
        | Language::Cql => dialect.sql().is_known_read(sql),
        Language::Sql => is_plain_read(sql, dialect),
    }
}

/// MySQL and MariaDB run the text of an executable comment, which can write.
fn has_executable_comment(sql: &str, tokens: &[Token], dialect: Dialect) -> bool {
    dialect.syntax().executable_comment
        && tokens.iter().any(|token| {
            token.kind == TokenKind::Comment
                && ["/*!", "/*M!"]
                    .iter()
                    .any(|start| sql[token.start()..token.end()].starts_with(start))
        })
}

/// Returns true when the end of the statement at the row cap can use a cancellation.
/// A cancellation undoes the writes of a statement, so an unknown function call
/// returns false: the reader then consumes the rows, and this only costs time.
pub fn is_plain_read(sql: &str, dialect: Dialect) -> bool {
    let tokens = tokenize(sql, dialect);
    if has_executable_comment(sql, &tokens, dialect) {
        return false;
    }
    let code: Vec<_> = tokens
        .iter()
        .filter(|token| token.kind != TokenKind::Comment)
        .collect();
    let word = |index: usize| {
        code.get(index)
            .map_or("", |token| &sql[token.start()..token.end()])
    };
    if code
        .first()
        .is_none_or(|token| token.kind != TokenKind::Word)
        || !is_any(word(0), READ_STARTS)
    {
        return false;
    }
    for (index, token) in code.iter().enumerate() {
        let text = word(index);
        if token.kind == TokenKind::Word && is_any(text, WRITE_WORDS) {
            return false;
        }
        // A row lock, such as `FOR SHARE` or `LOCK IN SHARE MODE`, blocks the writers.
        let next = word(index + 1);
        let locks = (text.eq_ignore_ascii_case("FOR") && is_any(next, LOCK_MODES))
            || (text.eq_ignore_ascii_case("LOCK") && next.eq_ignore_ascii_case("IN"));
        if token.kind == TokenKind::Word && locks {
            return false;
        }
        if next != "(" {
            continue;
        }
        let qualified = index > 0 && word(index - 1) == ".";
        let function = is_any(text, PURE_FUNCTIONS) || is_any(text, CATALOG_FUNCTIONS);
        let known = is_any(text, SYNTAX_WORDS) || (function && !qualified);
        let name = matches!(token.kind, TokenKind::Word | TokenKind::QuotedIdentifier);
        if name && (token.kind == TokenKind::QuotedIdentifier || !known) {
            return false;
        }
    }
    true
}

/// The words after `FOR` that lock the rows that a read returns.
const LOCK_MODES: &[&str] = &["UPDATE", "NO", "SHARE", "KEY"];

/// The statements that accept a `LIMIT` at their end.
const LIMIT_STARTS: &[&str] = &["SELECT", "WITH", "VALUES", "TABLE"];

/// A main-level word that already limits the rows, or that refuses a `LIMIT` after it.
const LIMIT_BLOCKERS: &[&str] = &["LIMIT", "OFFSET", "FETCH", "FOR", "LOCK"];

/// The main-level words that come after `LIMIT` when `Syntax::settings_after_limit` is
/// set.
const SETTINGS_WORDS: &[&str] = &["SETTINGS", "FORMAT"];

/// Returns the statement with `LIMIT rows` at its end, so the server plans for few rows.
/// Only a plain read without its own limit changes: a `LIMIT` would change the effect of
/// an unknown function, as a cancellation does.
pub fn with_row_limit(sql: &str, dialect: Dialect, rows: usize) -> Option<String> {
    if dialect.is_command_line() || !is_plain_read(sql, dialect) {
        return None;
    }
    let words = top_level_words(sql, dialect);
    let accepts = words.first().is_some_and(|word| is_any(word, LIMIT_STARTS))
        && !words.iter().any(|word| {
            is_any(word, LIMIT_BLOCKERS)
                || (dialect.syntax().settings_after_limit && is_any(word, SETTINGS_WORDS))
        });
    // The new line keeps the clause out of a line comment at the end.
    accepts.then(|| format!("{}\nLIMIT {rows}", sql.trim_end()))
}

/// Returns true for a statement that can hold a secret. The check reads words, so a
/// secret inside a string does not count.
pub fn is_secret(sql: &str, dialect: Dialect) -> bool {
    let commands: &[&str] = match dialect.language() {
        Language::Mongodb | Language::Elasticsearch | Language::Prometheus | Language::Loki => {
            return dialect.sql().is_secret(sql);
        }
        Language::Redis => SECRET_COMMANDS,
        Language::Sql | Language::Kafka | Language::Cql => &[],
    };
    let tokens = tokenize(sql, dialect);
    let mut words = tokens
        .iter()
        .filter(|token| token.kind == TokenKind::Word)
        .map(|token| &sql[token.start()..token.end()]);
    let command = words.next().unwrap_or("");
    is_any(command, commands)
        || is_any(command, SECRET_WORDS)
        || words.any(|word| is_any(word, SECRET_WORDS))
}

/// Returns true for a statement that changes rows of a table: `INSERT`, `UPDATE`,
/// `DELETE`, `MERGE`, or `REPLACE`, also after `WITH`. DDL and `COPY` are not in the list.
pub fn changes_rows(sql: &str, dialect: Dialect) -> bool {
    let words = top_level_words(sql, dialect);
    main_verb(&words)
        .is_some_and(|verb| is_any(verb, &["INSERT", "UPDATE", "DELETE", "MERGE", "REPLACE"]))
}

/// Returns the row limit of a run, or `None` when the limit does not apply. A plan
/// that controls its own transaction, or that ends it by itself, is not wrapped or limited.
#[allow(clippy::too_many_arguments)]
pub fn production_row_limit(
    statements: &[String],
    dialect: Dialect,
    configured: u64,
    production: bool,
    transactions: bool,
    read_only: bool,
    manual: bool,
) -> Option<u64> {
    let applies = configured > 0 && production && transactions && !read_only && !manual;
    let writes = statements.iter().any(|sql| changes_rows(sql, dialect));
    let controls = statements
        .iter()
        .any(|sql| transaction_control(sql, dialect).is_some());
    let implicit = statements
        .iter()
        .any(|sql| commits_implicitly(sql, dialect));
    (applies && writes && !controls && !implicit).then_some(configured)
}

/// Returns true for a statement that ends an open transaction of MySQL or MariaDB by
/// itself: DDL such as `CREATE`, `ALTER`, or `DROP`, and `SET autocommit`. The rows of
/// the statements before it stay in the table. The other dialects have no such statement.
pub fn commits_implicitly(sql: &str, dialect: Dialect) -> bool {
    const DDL: [&str; 12] = [
        "CREATE", "ALTER", "DROP", "RENAME", "TRUNCATE", "COMMENT", "GRANT", "REVOKE", "LOCK",
        "FLUSH", "ANALYZE", "OPTIMIZE",
    ];
    if dialect.base() != Dialect::MySql {
        return false;
    }
    let words = top_level_words(sql, dialect);
    let ddl = main_verb(&words).is_some_and(|verb| is_any(verb, &DDL));
    let autocommit = words.first().is_some_and(|word| is_any(word, &["SET"]))
        && sql.to_ascii_lowercase().contains("autocommit");
    ddl || autocommit
}

/// Returns true for a statement that reports the number of changed rows.
pub fn counts_rows(sql: &str, dialect: Dialect) -> bool {
    let tokens = tokenize(sql, dialect);
    let first = tokens.iter().find(|token| token.kind != TokenKind::Comment);
    first.is_some_and(|token| {
        let word = &sql[token.start()..token.end()];
        is_any(
            word,
            &[
                "INSERT", "UPDATE", "DELETE", "MERGE", "REPLACE", "COPY", "WITH", "LOAD",
            ],
        )
    })
}

/// Returns true for a statement that changes rows or files and has no result of its
/// own, which DuckDB answers with one `Count` row. A `RETURNING` clause gives the
/// statement a result of its own, and the caller reads it as a stream.
pub fn changes_without_result(sql: &str, dialect: Dialect) -> bool {
    let words = top_level_words(sql, dialect);
    main_verb(&words).is_some_and(|verb| {
        is_any(
            verb,
            &[
                "INSERT", "UPDATE", "DELETE", "MERGE", "REPLACE", "COPY", "LOAD",
            ],
        )
    }) && !words
        .iter()
        .any(|word| word.eq_ignore_ascii_case("RETURNING"))
}

/// Returns true for `DEALLOCATE` and `DISCARD ALL`. These statements can remove the
/// prepared statements of the driver from the server.
pub fn removes_prepared_statements(sql: &str, dialect: Dialect) -> bool {
    let tokens = tokenize(sql, dialect);
    let mut words = tokens
        .iter()
        .filter(|token| token.kind == TokenKind::Word)
        .map(|token| &sql[token.start()..token.end()]);
    match words.next() {
        Some(word) if word.eq_ignore_ascii_case("DEALLOCATE") => true,
        Some(word) if word.eq_ignore_ascii_case("DISCARD") => words
            .next()
            .is_some_and(|word| word.eq_ignore_ascii_case("ALL")),
        _ => false,
    }
}

/// The side of a `COPY` that talks to the client.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CopyDirection {
    /// `COPY ... TO STDOUT`: the server sends the rows. It only reads.
    Out,
    /// `COPY ... FROM STDIN`: the client sends the rows. It writes the table.
    In,
}

/// A `COPY` that uses the connection as its channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CopyStdio {
    pub direction: CopyDirection,
    /// The format is `binary`. A grid shows only text, so only `In` accepts it.
    pub binary: bool,
    /// The rows come from a table and not from a query in parentheses, so the statement
    /// changes no data.
    pub table: bool,
}

/// Reads a `COPY` that uses `STDIN` or `STDOUT`. The protocol of these statements has
/// no place in a grid, so the connector runs them apart.
pub fn copy_stdio(sql: &str, dialect: Dialect) -> Option<CopyStdio> {
    let tokens = tokenize(sql, dialect);
    let text = |token: &Token| &sql[token.start()..token.end()];
    let mut code = tokens
        .iter()
        .filter(|token| token.kind != TokenKind::Comment);
    let first = text(code.next()?);
    if !first.eq_ignore_ascii_case("COPY") {
        return None;
    }
    // A query in parentheses stands for the table, and a word is a name or a keyword.
    let table = code.next().is_none_or(|token| text(token) != "(");
    // The channel is outside the column list, the query, and the options. The options
    // follow the channel, and `binary` is the format only outside the lists of the
    // options, so a column named `binary` does not count.
    let mut depth = 0_usize;
    let mut direction = None;
    let mut binary = false;
    let mut previous = "";
    for token in tokens
        .iter()
        .filter(|token| token.kind != TokenKind::Comment)
    {
        let piece = text(token);
        match piece {
            "(" => depth += 1,
            ")" => depth = depth.saturating_sub(1),
            _ if token.kind == TokenKind::Word => {
                let from =
                    previous.eq_ignore_ascii_case("FROM") && piece.eq_ignore_ascii_case("STDIN");
                let to =
                    previous.eq_ignore_ascii_case("TO") && piece.eq_ignore_ascii_case("STDOUT");
                if depth == 0 && direction.is_none() {
                    if from {
                        direction = Some(CopyDirection::In);
                    } else if to {
                        direction = Some(CopyDirection::Out);
                    }
                } else if direction.is_some() && depth <= 1 && piece.eq_ignore_ascii_case("BINARY")
                {
                    binary = true;
                }
            }
            _ => {}
        }
        previous = piece;
    }
    direction.map(|direction| CopyStdio {
        direction,
        binary,
        table,
    })
}
