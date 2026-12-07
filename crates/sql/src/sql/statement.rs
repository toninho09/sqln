use super::Dialect;
use super::dialect::Language;
use super::lexer::{Lexer, Token, TokenKind, is_word_byte};

/// A sequence of tokens that the splitter can move forward.
trait TokenSource {
    fn next_token(&mut self) -> Option<Token>;
    fn seek(&mut self, position: usize);
    /// Returns the next token that is not a comment, and does not move forward.
    fn peek_code(&self) -> Option<Token>;
}

impl TokenSource for Lexer<'_> {
    fn next_token(&mut self) -> Option<Token> {
        self.next()
    }

    fn seek(&mut self, position: usize) {
        self.pos = position;
    }

    fn peek_code(&self) -> Option<Token> {
        self.clone().find(|token| token.kind != TokenKind::Comment)
    }
}

struct TokenSlice<'a> {
    tokens: &'a [Token],
    index: usize,
}

impl TokenSource for TokenSlice<'_> {
    fn next_token(&mut self) -> Option<Token> {
        let token = self.tokens.get(self.index).copied();
        self.index += 1;
        token
    }

    fn seek(&mut self, position: usize) {
        while self
            .tokens
            .get(self.index)
            .is_some_and(|token| token.start() < position)
        {
            self.index += 1;
        }
    }

    fn peek_code(&self) -> Option<Token> {
        self.tokens
            .get(self.index..)?
            .iter()
            .copied()
            .find(|token| token.kind != TokenKind::Comment)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Statement {
    /// Byte offset of the first token.
    pub start: usize,
    /// Byte offset after the last token, without the delimiter.
    pub end: usize,
    /// Byte offset after the delimiter, or `end` without a delimiter.
    pub end_with_delimiter: usize,
    pub terminated: bool,
}

impl Statement {
    pub fn text<'a>(&self, sql: &'a str) -> &'a str {
        &sql[self.start..self.end]
    }
}

fn is_any(word: &str, list: &[&str]) -> bool {
    list.iter().any(|item| word.eq_ignore_ascii_case(item))
}

/// Tracks `BEGIN ... END` bodies, in which a delimiter does not end the statement. In
/// CQL it tracks a `BEGIN BATCH ... APPLY BATCH` block, whose statements end with `;`.
#[derive(Default)]
struct Compound {
    words_seen: usize,
    is_create: bool,
    is_routine: bool,
    is_batch: bool,
    depth: usize,
    /// The open `CASE` blocks and expressions, which are part of `depth`.
    cases: usize,
    /// The open parentheses. A column or a parameter can have the name `begin`.
    parens: usize,
    /// The token before the current one in a routine.
    previous: Previous,
}

/// The token before a word of a routine. A block `END` comes after a statement or
/// after `BEGIN`, and a word after `.` is a name, such as `NEW.end`.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Previous {
    #[default]
    Other,
    StatementEnd,
    Dot,
    /// An operator, `,`, or a word such as `SELECT` or `SET`: a value or a name comes
    /// next, so `begin` and `end` are names.
    Value,
    /// `THEN` or `ELSE`: a block can start next, but a block or a `CASE` cannot end.
    Branch,
}

/// The words after which a value or a name comes.
const VALUE_WORDS: &[&str] = &[
    "SELECT", "SET", "WHERE", "AND", "OR", "NOT", "RETURN", "WHEN", "BY", "IN", "IS", "LIKE",
    "BETWEEN", "DECLARE", "DEFAULT", "IF", "ELSEIF", "WHILE", "UNTIL", "INTO", "CASE",
];

impl Previous {
    fn after_word(word: &str) -> Self {
        if is_any(word, VALUE_WORDS) {
            Self::Value
        } else if is_any(word, &["THEN", "ELSE"]) {
            Self::Branch
        } else {
            Self::Other
        }
    }
}

impl Compound {
    /// Returns false when no later word of the statement can change this state.
    fn reads_words(&self) -> bool {
        self.words_seen == 0 || self.is_create || self.is_batch
    }

    /// Counts the parentheses of a routine, and keeps the kind of a token that is not
    /// a word. `after_number` is true when a number comes just before, as in `1.`.
    fn on_symbol(&mut self, kind: TokenKind, text: &str, after_number: bool) {
        self.previous = Previous::Other;
        if kind != TokenKind::Punctuation {
            return;
        }
        match text {
            "(" => self.parens += 1,
            ")" => self.parens = self.parens.saturating_sub(1),
            ";" => self.previous = Previous::StatementEnd,
            "." if !after_number => self.previous = Previous::Dot,
            "," | "=" | "<" | ">" | "!" | "+" | "-" | "*" | "/" | "%" | "|" | "@" => {
                self.previous = Previous::Value;
            }
            _ => {}
        }
    }

    /// Records the end of a statement inside the body of a routine.
    fn on_inner_delimiter(&mut self) {
        self.previous = Previous::StatementEnd;
    }

    /// Returns true when the caller must skip the next word. `next` is the text of the
    /// next token that is not a comment, and `next_is_word` tells its kind.
    fn on_word(&mut self, word: &str, next: &str, next_is_word: bool, dialect: Dialect) -> bool {
        let next_word = if next_is_word { next } else { "" };
        let previous = std::mem::replace(&mut self.previous, Previous::after_word(word));
        self.words_seen += 1;
        if self.words_seen == 1 {
            self.is_create = word.eq_ignore_ascii_case("CREATE");
            if dialect.language() == Language::Cql && word.eq_ignore_ascii_case("BEGIN") {
                self.is_batch = true;
                self.depth = 1;
            }
            return false;
        }
        if self.is_batch {
            if word.eq_ignore_ascii_case("APPLY") && next_word.eq_ignore_ascii_case("BATCH") {
                self.depth = 0;
                return true;
            }
            return false;
        }
        if self.is_create && !self.is_routine {
            // A table, a view, or an index can have the name of a routine kind.
            if is_any(word, &["TABLE", "VIEW", "INDEX"]) {
                self.is_create = false;
            } else if is_any(word, &["TRIGGER", "PROCEDURE", "FUNCTION", "EVENT"]) {
                self.is_routine = true;
            }
            return false;
        }
        if !self.is_routine || self.parens > 0 || previous == Previous::Dot {
            return false;
        }
        if word.eq_ignore_ascii_case("BEGIN") {
            // A name, such as `SET begin = 1`, `SELECT begin FROM t`, or `begin.x`, is not
            // a block.
            let name = previous == Previous::Value
                || is_any(
                    next_word,
                    &["ELSE", "WHEN", "FROM", "AS", "AND", "OR", "IS"],
                )
                || (!next_is_word && next.starts_with(['=', ',', '.', ')', '<', '>', '!']));
            if !name
                && (!dialect.syntax().begin_needs_atomic
                    || next_word.eq_ignore_ascii_case("ATOMIC"))
            {
                self.depth += 1;
                self.previous = Previous::StatementEnd;
            }
        } else if word.eq_ignore_ascii_case("CASE") {
            self.depth += 1;
            self.cases += 1;
        } else if word.eq_ignore_ascii_case("END") {
            if is_any(next_word, &["IF", "LOOP", "WHILE", "REPEAT"]) {
                return true;
            }
            // `END CASE` closes a CASE statement, also after an empty `ELSE`.
            if next_word.eq_ignore_ascii_case("CASE") {
                self.cases = self.cases.saturating_sub(1);
                self.depth = self.depth.saturating_sub(1);
                return true;
            }
            // A value comes after `SELECT`, an operator, `THEN`, or `ELSE`, so that `end`
            // is a name, such as the column of `SET x = end`.
            if matches!(previous, Previous::Value | Previous::Branch) {
                return false;
            }
            let ends_case = previous != Previous::StatementEnd && self.cases > 0;
            // A block ends after a statement or after `BEGIN`. Another `end` is a name.
            if !ends_case && previous != Previous::StatementEnd {
                return false;
            }
            if ends_case {
                self.cases = self.cases.saturating_sub(1);
            }
            self.depth = self.depth.saturating_sub(1);
        }
        false
    }
}

pub fn split(sql: &str, dialect: Dialect) -> Vec<Statement> {
    split_source(sql, dialect, &mut Lexer::new(sql, dialect))
}

/// Splits text that has its tokens already, so a key does not analyze the text twice.
/// In MySQL, `DELIMITER` changes how the text after it reads, so the text needs a new read.
pub fn split_tokens(sql: &str, dialect: Dialect, tokens: &[Token]) -> Vec<Statement> {
    if dialect.syntax().delimiter_command {
        return split(sql, dialect);
    }
    split_source(sql, dialect, &mut TokenSlice { tokens, index: 0 })
}

/// Splits Redis text. Each line with a token is one command.
fn split_lines(sql: &str, source: &mut impl TokenSource) -> Vec<Statement> {
    let mut statements: Vec<Statement> = Vec::new();
    while let Some(token) = source.next_token() {
        if token.kind == TokenKind::Comment {
            continue;
        }
        match statements.last_mut() {
            Some(last) if !sql[last.end..token.start()].contains('\n') => {
                last.end = token.end();
                last.end_with_delimiter = token.end();
            }
            _ => statements.push(Statement {
                start: token.start(),
                end: token.end(),
                end_with_delimiter: token.end(),
                terminated: false,
            }),
        }
    }
    statements
}

/// SELECT ends at a semicolon. Other Kafka commands keep their line boundaries.
fn split_kafka(sql: &str, source: &mut impl TokenSource) -> Vec<Statement> {
    let mut statements = Vec::new();
    let mut current: Option<Statement> = None;
    let mut select = false;
    while let Some(token) = source.next_token() {
        if token.kind == TokenKind::Comment {
            continue;
        }
        if !select
            && current
                .as_ref()
                .is_some_and(|last| sql[last.end..token.start()].contains('\n'))
        {
            statements.extend(current.take());
        }
        let word = &sql[token.start()..token.end()];
        if select && token.kind == TokenKind::Punctuation && word == ";" {
            if let Some(mut statement) = current.take() {
                statement.end_with_delimiter = token.end();
                statement.terminated = true;
                statements.push(statement);
            }
            select = false;
            continue;
        }
        if let Some(statement) = &mut current {
            statement.end = token.end();
            statement.end_with_delimiter = token.end();
        } else {
            select = token.kind == TokenKind::Word && word.eq_ignore_ascii_case("SELECT");
            current = Some(Statement {
                start: token.start(),
                end: token.end(),
                end_with_delimiter: token.end(),
                terminated: false,
            });
        }
    }
    statements.extend(current);
    statements
}

/// Returns the byte after the delimiter at `start`, when the text holds it there.
/// A delimiter that ends with a word character must end at a word boundary, so it
/// cannot cut an identifier that starts with the same characters.
fn delimiter_end(sql: &str, delimiter: &str, start: usize) -> Option<usize> {
    if !sql[start..].starts_with(delimiter) {
        return None;
    }
    let last = *delimiter.as_bytes().last()?;
    let end = start + delimiter.len();
    let whole_word = !is_word_byte(last)
        || sql
            .as_bytes()
            .get(end)
            .is_none_or(|byte| !is_word_byte(*byte));
    whole_word.then_some(end)
}

/// Splits MongoDB shell text. A statement ends at `;` outside brackets, or at a line end
/// outside brackets when the next line does not start with `.`, so a method chain can
/// continue on the next line.
fn split_mongodb(sql: &str, source: &mut impl TokenSource) -> Vec<Statement> {
    let mut statements = Vec::new();
    let mut current: Option<Statement> = None;
    let mut depth = 0usize;
    while let Some(token) = source.next_token() {
        if token.kind == TokenKind::Comment {
            continue;
        }
        let text = &sql[token.start()..token.end()];
        let punctuation = token.kind == TokenKind::Punctuation;
        if depth == 0
            && !(punctuation && text == ".")
            && current
                .as_ref()
                .is_some_and(|last| sql[last.end..token.start()].contains('\n'))
        {
            statements.extend(current.take());
        }
        if punctuation && depth == 0 && text == ";" {
            if let Some(mut statement) = current.take() {
                statement.end_with_delimiter = token.end();
                statement.terminated = true;
                statements.push(statement);
            }
            continue;
        }
        if punctuation {
            match text {
                "(" | "[" | "{" => depth += 1,
                ")" | "]" | "}" => depth = depth.saturating_sub(1),
                _ => {}
            }
        }
        match &mut current {
            Some(statement) => {
                statement.end = token.end();
                statement.end_with_delimiter = token.end();
            }
            None => {
                current = Some(Statement {
                    start: token.start(),
                    end: token.end(),
                    end_with_delimiter: token.end(),
                    terminated: false,
                });
            }
        }
    }
    statements.extend(current);
    statements
}

fn split_source(sql: &str, dialect: Dialect, source: &mut impl TokenSource) -> Vec<Statement> {
    match dialect.language() {
        Language::Mongodb => return split_mongodb(sql, source),
        Language::Elasticsearch => return split_elasticsearch(sql, source),
        Language::Prometheus | Language::Loki => return split_requests(sql, source),
        Language::Kafka => return split_kafka(sql, source),
        Language::Redis => return split_lines(sql, source),
        Language::Sql | Language::Cql => {}
    }
    let mut statements = Vec::new();
    let mut delimiter = ";";
    let mut start = None;
    let mut last_end = 0;
    let mut compound = Compound::default();
    let mut after_number = false;

    while let Some(token) = source.next_token() {
        if token.kind == TokenKind::Comment {
            continue;
        }
        let word = &sql[token.start()..token.end()];

        if dialect.syntax().delimiter_command
            && start.is_none()
            && token.kind == TokenKind::Word
            && word.eq_ignore_ascii_case("DELIMITER")
        {
            let line_end = sql[token.start()..]
                .find('\n')
                .map_or(sql.len(), |at| token.start() + at);
            let value = sql[token.end()..line_end].trim();
            if !value.is_empty() {
                delimiter = value;
            }
            source.seek(line_end);
            continue;
        }

        if let Some(after) = delimiter_end(sql, delimiter, token.start()) {
            source.seek(after);
            compound.on_inner_delimiter();
            if compound.depth == 0 {
                if let Some(begin) = start.take() {
                    statements.push(Statement {
                        start: begin,
                        end: last_end,
                        end_with_delimiter: after,
                        terminated: true,
                    });
                }
                compound = Compound::default();
            }
            continue;
        }

        start.get_or_insert(token.start());
        last_end = token.end();

        let is_word = matches!(token.kind, TokenKind::Word | TokenKind::Number);
        if !is_word && compound.is_routine {
            compound.on_symbol(token.kind, word, after_number);
        }
        after_number = token.kind == TokenKind::Number;
        if is_word && compound.reads_words() {
            // The next token comes from the lexer, so a comment between two words does
            // not hide the second word.
            let next = source.peek_code();
            let next_text = next.map_or("", |token| &sql[token.start()..token.end()]);
            let next_is_word = next.is_some_and(|token| token.kind == TokenKind::Word);
            if compound.on_word(word, next_text, next_is_word, dialect)
                && let Some(next) = next
            {
                source.seek(next.end());
                last_end = next.end();
            }
        }
    }

    if let Some(begin) = start {
        statements.push(Statement {
            start: begin,
            end: last_end,
            end_with_delimiter: last_end,
            terminated: false,
        });
    }
    statements
}

/// How the line of a method word starts a statement of an Elasticsearch console.
enum MethodLine {
    /// The line holds only the method and the path.
    Request,
    /// SQL, such as `DELETE FROM`, or a word without a path.
    Sql,
    /// A method and a path with other text, such as `;` or a comment. It is SQL, and its
    /// text keeps the line until this byte. Without the other text, the reader of the
    /// statement sees a request, and sends it without its body.
    Mixed { end: usize, at_start: bool },
}

/// Reads the line of the method word from `at` to `word_end`. It scans the whole line
/// only for a request or a mixed line, so many words on one line take linear time.
fn method_line(sql: &str, at: usize, word_end: usize) -> MethodLine {
    let at_start = super::lexer::starts_line(sql, at);
    let end = || sql[at..].find('\n').map_or(sql.len(), |offset| at + offset);
    if at_start && super::elasticsearch::request_line(&sql[at..end()]).is_some() {
        return MethodLine::Request;
    }
    let is_space = |c: char| c.is_ascii_whitespace() && c != '\n';
    let after = &sql[word_end..];
    if !after.starts_with(is_space) {
        return MethodLine::Sql;
    }
    let rest = after.trim_start_matches(is_space);
    let path = rest
        .find(|c: char| c.is_ascii_whitespace())
        .map_or(rest, |offset| &rest[..offset]);
    if path.is_empty() || path.eq_ignore_ascii_case("FROM") {
        return MethodLine::Sql;
    }
    MethodLine::Mixed {
        end: end(),
        at_start,
    }
}

/// Splits the text of an Elasticsearch console. A line with a method and one path starts
/// a request, and the lines after it are its body until the brackets close and a line
/// starts with another token than `{` or `[`. Any other text is SQL, which ends at `;`
/// or before the next request line.
fn split_elasticsearch(sql: &str, source: &mut impl TokenSource) -> Vec<Statement> {
    let mut statements = Vec::new();
    let mut current: Option<Statement> = None;
    let mut rest = false;
    let mut depth = 0usize;
    // The end of a mixed line. Its `;` and its comments stay in the statement, and with a
    // `;`, the statement ends at the line end.
    let mut mixed_end = 0;
    let mut mixed_closed = false;
    let mut previous: Option<usize> = None;
    while let Some(token) = source.next_token() {
        let before = previous.replace(token.start());
        if token.kind == TokenKind::Comment {
            if let Some(statement) = current.as_mut().filter(|_| token.start() < mixed_end) {
                statement.end = token.end();
                statement.end_with_delimiter = token.end();
            }
            continue;
        }
        let text = &sql[token.start()..token.end()];
        let punctuation = token.kind == TokenKind::Punctuation;
        let new_line = current
            .as_ref()
            .is_none_or(|last| sql[last.end..token.start()].contains('\n'));
        if mixed_closed && new_line {
            if let Some(mut statement) = current.take() {
                statement.terminated = true;
                statements.push(statement);
            }
            mixed_closed = false;
        }
        let line = if new_line
            && token.kind == TokenKind::Word
            && super::elasticsearch::Method::parse(text).is_some()
        {
            method_line(sql, token.start(), token.end())
        } else {
            MethodLine::Sql
        };
        if matches!(line, MethodLine::Request) {
            statements.extend(current.take());
            rest = true;
            depth = 0;
        } else if new_line
            && rest
            && depth == 0
            && current.is_some()
            && !(punctuation && matches!(text, "{" | "["))
        {
            // The body ended, so this token starts a SQL statement.
            statements.extend(current.take());
            rest = false;
        }
        let mut start = token.start();
        if current.is_none()
            && let MethodLine::Mixed { end, at_start } = line
        {
            mixed_end = end;
            mixed_closed = false;
            if !at_start && let Some(before) = before {
                // The text before the method is a comment or the `;` of the last
                // statement. It moves to this statement.
                start = before;
                if let Some(last) = statements.last_mut() {
                    last.end_with_delimiter = last.end_with_delimiter.min(start).max(last.end);
                }
            }
        }
        let ends = punctuation && depth == 0 && text == ";";
        mixed_closed |= ends && token.start() < mixed_end;
        if ends && token.start() >= mixed_end {
            mixed_closed = false;
            if let Some(mut statement) = current.take() {
                statement.end_with_delimiter = token.end();
                statement.terminated = true;
                statements.push(statement);
            }
            rest = false;
            continue;
        }
        if rest && punctuation {
            match text {
                "{" | "[" => depth += 1,
                "}" | "]" => depth = depth.saturating_sub(1),
                _ => {}
            }
        }
        match &mut current {
            Some(statement) => {
                statement.end = token.end();
                statement.end_with_delimiter = token.end();
            }
            None => {
                current = Some(Statement {
                    start,
                    end: token.end(),
                    end_with_delimiter: token.end(),
                    terminated: false,
                });
            }
        }
    }
    statements.extend(current);
    statements
}

/// Splits the text of a console of a metrics or a logs language, such as the
/// Prometheus console and the Loki console. A blank line separates statements, except
/// inside the brackets of a REST body. A line with a method and one path starts a
/// request. A comment at the start of a statement stays with it.
fn split_requests(sql: &str, source: &mut impl TokenSource) -> Vec<Statement> {
    let mut statements = Vec::new();
    let mut current: Option<Statement> = None;
    // True while the current statement holds a token that is not a comment.
    let mut code = false;
    let mut rest = false;
    let mut depth = 0usize;
    while let Some(token) = source.next_token() {
        let gap = current
            .as_ref()
            .map_or("", |last| &sql[last.end..token.start()]);
        let blank_line = has_blank_line(gap);
        let new_line = gap.contains('\n');
        if token.kind == TokenKind::Comment {
            let ends = blank_line && code && (!rest || depth == 0);
            if let Some(statement) = current.as_mut().filter(|_| !ends) {
                statement.end = token.end();
                statement.end_with_delimiter = token.end();
            } else {
                // The blank line ends the statement before the comment.
                if let Some(mut statement) = current.take() {
                    statement.terminated = true;
                    statements.push(statement);
                }
                code = false;
                rest = false;
                current = Some(Statement {
                    start: token.start(),
                    end: token.end(),
                    end_with_delimiter: token.end(),
                    terminated: false,
                });
            }
            continue;
        }
        let text = &sql[token.start()..token.end()];
        let punctuation = token.kind == TokenKind::Punctuation;
        if blank_line && code && (!rest || depth == 0) {
            if let Some(mut statement) = current.take() {
                statement.terminated = true;
                statements.push(statement);
            }
            rest = false;
            code = false;
        }
        let line = if (new_line || current.is_none()) && token.kind == TokenKind::Word {
            method_line(sql, token.start(), token.end())
        } else {
            MethodLine::Sql
        };
        if matches!(line, MethodLine::Request) {
            // The comment at the start of the request stays with it.
            if code {
                statements.extend(current.take());
            }
            rest = true;
            depth = 0;
        }
        if rest && punctuation {
            match text {
                "{" | "[" => depth += 1,
                "}" | "]" => depth = depth.saturating_sub(1),
                _ => {}
            }
        }
        code = true;
        match &mut current {
            Some(statement) => {
                statement.end = token.end();
                statement.end_with_delimiter = token.end();
            }
            None => {
                current = Some(Statement {
                    start: token.start(),
                    end: token.end(),
                    end_with_delimiter: token.end(),
                    terminated: false,
                });
            }
        }
    }
    statements.extend(current);
    statements
}

/// Returns true when the text between two tokens holds a blank line: two line ends
/// with only spaces between them. The text between two tokens holds only spaces.
fn has_blank_line(gap: &str) -> bool {
    gap.match_indices('\n').nth(1).is_some()
}

/// Returns the statement under the cursor.
/// Blank lines and comments between statements return `None`.
pub fn statement_at(sql: &str, dialect: Dialect, cursor: usize) -> Option<Statement> {
    split(sql, dialect)
        .into_iter()
        .find(|statement| cursor >= statement.start && cursor <= statement.end_with_delimiter)
}
