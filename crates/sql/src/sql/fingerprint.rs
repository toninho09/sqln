//! The fingerprint of a statement: the same text without its values, so two runs of
//! one query with other literals have the same fingerprint.

use super::{Dialect, TokenKind, tokenize};

/// The normalized text keeps at most this many bytes. The hash covers the whole text.
const TEXT_LIMIT: usize = 4096;

/// A statement without comments and values, and a stable hash of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fingerprint {
    /// Words in lower case, one space between tokens, `?` in place of each number and
    /// string, and one `?` for a list of values such as `IN (1, 2, 3)`.
    pub text: String,
    /// 16 hexadecimal digits of the FNV-1a hash of the whole normalized text.
    pub hash: String,
}

/// Returns the fingerprint of `sql`. The text keeps no value, so it is safe to store.
pub fn fingerprint(sql: &str, dialect: Dialect) -> Fingerprint {
    let mut pieces: Vec<&str> = Vec::new();
    for token in tokenize(sql, dialect) {
        let text = &sql[token.start()..token.end()];
        match token.kind {
            TokenKind::Comment => {}
            TokenKind::Number | TokenKind::String => {
                if let [.., "?", ","] = pieces[..] {
                    pieces.pop();
                } else {
                    pieces.push("?");
                }
            }
            _ => pieces.push(text),
        }
    }
    let words: Vec<String> = pieces
        .iter()
        .map(|piece| {
            // Keywords and unquoted names do not depend on case. A quoted name does.
            if piece.starts_with(['"', '`', '[']) {
                (*piece).to_owned()
            } else {
                piece.to_lowercase()
            }
        })
        .collect();
    let full = words.join(" ");
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in full.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    let mut end = full.len().min(TEXT_LIMIT);
    while !full.is_char_boundary(end) {
        end -= 1;
    }
    Fingerprint {
        text: full[..end].to_owned(),
        hash: format!("{hash:016x}"),
    }
}
