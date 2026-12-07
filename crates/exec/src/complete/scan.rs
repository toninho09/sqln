//! The tokens of the text before the cursor, for the languages that are not SQL.

/// One word or one punctuation mark of the text before the cursor.
pub(super) struct Token {
    pub text: String,
    /// The byte where the token starts.
    pub start: usize,
    pub word: bool,
}

/// The tokens of the text before the cursor, the bracket open at it, and whether
/// whitespace ends right before it.
pub(super) struct Scan {
    pub tokens: Vec<Token>,
    pub open: Option<char>,
    pub after_space: bool,
    /// True when a string is open at the end of the text, such as `{job="ap`.
    pub unterminated: bool,
}

/// A word holds letters, digits, `_`, and `:`.
pub(super) fn word_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte == b':'
}

/// Reads the tokens before the cursor. A cursor in a comment or a string gets no tokens.
pub(super) fn scan(head: &str) -> Option<Scan> {
    let bytes = head.as_bytes();
    let mut tokens = Vec::new();
    let mut stack: Vec<char> = Vec::new();
    let mut after_space = false;
    let mut unterminated = false;
    let mut at = 0;
    while at < bytes.len() {
        let byte = bytes[at];
        match byte {
            b' ' | b'\t' | b'\r' | b'\n' => {
                at += 1;
                after_space = true;
            }
            b'#' => {
                // A comment runs to the end of the line.
                at += bytes[at..].iter().position(|byte| *byte == b'\n')?;
            }
            b'"' | b'\'' | b'`' => {
                // A string runs to its quote. A `\` hides the next byte.
                let quote = byte;
                let start = at;
                at += 1;
                loop {
                    let Some(byte) = bytes.get(at).copied() else {
                        unterminated = true;
                        break;
                    };
                    at += 1;
                    if byte == b'\\' && quote != b'`' {
                        at += 1;
                    } else if byte == quote {
                        break;
                    }
                }
                tokens.push(Token {
                    text: String::from("string"),
                    start,
                    word: false,
                });
                after_space = false;
            }
            b'(' | b'{' | b'[' | b')' | b'}' | b']' => {
                if matches!(byte, b'(' | b'{' | b'[') {
                    stack.push(byte as char);
                } else {
                    stack.pop();
                }
                tokens.push(Token {
                    text: (byte as char).to_string(),
                    start: at,
                    word: false,
                });
                at += 1;
                after_space = false;
            }
            b'=' | b'!' if matches!(bytes.get(at + 1), Some(b'=' | b'~')) => {
                tokens.push(Token {
                    text: head[at..at + 2].to_owned(),
                    start: at,
                    word: false,
                });
                at += 2;
                after_space = false;
            }
            _ if word_byte(byte) => {
                let start = at;
                while at < bytes.len() && word_byte(bytes[at]) {
                    at += 1;
                }
                tokens.push(Token {
                    text: head[start..at].to_owned(),
                    start,
                    word: true,
                });
                after_space = false;
            }
            _ => {
                let ch = head[at..].chars().next().unwrap_or('\u{fffd}');
                tokens.push(Token {
                    text: ch.to_string(),
                    start: at,
                    word: false,
                });
                at += ch.len_utf8();
                after_space = false;
            }
        }
    }
    Some(Scan {
        tokens,
        open: stack.last().copied(),
        after_space,
        unterminated,
    })
}
