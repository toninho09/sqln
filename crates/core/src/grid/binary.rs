//! Binary bytes with a presentation determined once, before drawing.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Binary<'a> {
    data: Data<'a>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Data<'a> {
    Text(&'a str),
    Hex(&'a [u8]),
}

impl<'a> Binary<'a> {
    pub fn new(bytes: &'a [u8]) -> Self {
        let data = match std::str::from_utf8(bytes) {
            Ok(text) if !text.contains(char::is_control) => Data::Text(text),
            _ => Data::Hex(bytes),
        };
        Self { data }
    }

    /// Returns a value that a row holds as text.
    pub(super) fn of_text(text: &'a str) -> Self {
        let data = Data::Text(text);
        Self { data }
    }

    /// Returns a value that a row holds as bytes.
    pub(super) fn of_bytes(bytes: &'a [u8]) -> Self {
        let data = Data::Hex(bytes);
        Self { data }
    }

    pub fn text(&self) -> Option<&'a str> {
        match self.data {
            Data::Text(text) => Some(text),
            Data::Hex(_) => None,
        }
    }

    pub fn bytes(&self) -> &'a [u8] {
        match self.data {
            Data::Text(text) => text.as_bytes(),
            Data::Hex(bytes) => bytes,
        }
    }
}

impl std::ops::Deref for Binary<'_> {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        self.bytes()
    }
}

/// A text that is not a hex value, with the 1-based character of the problem.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HexError {
    pub index: usize,
    pub reason: &'static str,
}

/// Reads bytes from hex text: an optional `0x` prefix, ASCII whitespace ignored, and an
/// even number of digits.
pub fn parse_hex(text: &str) -> Result<Vec<u8>, HexError> {
    let prefix = if text.starts_with("0x") || text.starts_with("0X") {
        2
    } else {
        0
    };
    let mut bytes = Vec::new();
    let mut high = None;
    let mut position = 0usize;
    for (offset, ch) in text.char_indices() {
        position += 1;
        if offset < prefix {
            continue;
        }
        if ch.is_ascii_whitespace() {
            continue;
        }
        let Some(digit) = ch.to_digit(16) else {
            return Err(HexError {
                index: position,
                reason: "not a hex digit",
            });
        };
        let digit = digit as u8;
        if let Some(high) = high.take() {
            bytes.push(high * 16 + digit);
        } else {
            high = Some(digit);
        }
    }
    if high.is_some() {
        return Err(HexError {
            index: position,
            reason: "odd number of hex digits",
        });
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::parse_hex;

    #[test]
    fn hex_reads_prefixed_text_with_spaces() {
        assert_eq!(parse_hex("0x00ff").unwrap(), vec![0x00, 0xff]);
        assert_eq!(parse_hex("0X 41 42\n").unwrap(), b"AB".to_vec());
        assert_eq!(parse_hex("").unwrap(), Vec::<u8>::new());
        assert_eq!(parse_hex("0x").unwrap(), Vec::<u8>::new());
    }

    #[test]
    fn hex_reports_an_odd_count_and_a_bad_digit() {
        let odd = parse_hex("0xabc").unwrap_err();
        assert_eq!(odd.reason, "odd number of hex digits");
        let bad = parse_hex("0xzz").unwrap_err();
        assert_eq!(bad.reason, "not a hex digit");
        assert_eq!(bad.index, 3);
    }
}
