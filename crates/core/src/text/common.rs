//! Shared text: units, counts, times, and dialogs.

/// One command of the hint bar: a key and its effect. A note has an empty key.
pub type HintPart = (&'static str, &'static str);

/// The text between two parts of a summary line.
pub const SUMMARY_GAP: &str = " · ";

pub const CLIPBOARD_UNAVAILABLE: &str = "Clipboard unavailable. Paste with the terminal.";
pub const COPY_SENT_TO_TERMINAL: &str = "Copy request sent to the terminal. No confirmation.";
pub const COPY_FAILED: &str = "Copy failed.";
pub const COPY_NO_STATEMENT: &str = "The result has no statement to copy. Use \"Markdown table\".";

pub const FIND_LABEL: &str = "Find:    ";
pub const REPLACE_LABEL: &str = "Replace: ";
/// The labels of the range bar of a Prometheus result.
pub const RANGE_LABEL: &str = "Range: ";
pub const STEP_LABEL: &str = " Step: ";
pub const LIMIT_LABEL: &str = " Limit: ";
pub const NO_MATCHES: &str = "no matches";

pub fn pool_usage(busy: usize, limit: usize) -> String {
    format!("Pool {busy}/{limit}")
}

pub fn data_usage(used_mib: usize, limit_mib: usize) -> String {
    format!("Data {used_mib}/{limit_mib} MiB")
}

pub const SMALL_TERMINAL: &str = "Small terminal";
pub const MINIMUM_SIZE: &str = "Minimum size";

pub const NO_CONNECTION: &str =
    "No database. Use Ctrl+W h and n in the navigator, or a to add a connection.";

/// A size of data in the largest unit that keeps a value of 1 or more.
pub fn byte_size(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["KiB", "MiB", "GiB", "TiB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64 / 1024.0;
    let mut unit = 0;
    // The value has one decimal, so 1023.96 shows as 1.0 of the next unit.
    while value >= 1023.95 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    format!("{value:.1} {}", UNITS[unit])
}

/// A count of the connector as a count of the screen.
pub fn wide(number: u64) -> usize {
    usize::try_from(number).unwrap_or(usize::MAX)
}
pub const BUTTON_CANCEL: &str = "Cancel";
pub const TITLE_BROWSER: &str = "Choose a file";
pub const BUTTON_BROWSE: &str = "...";
pub const BROWSER_USE_FOLDER: &str = "Use this folder";
pub const BROWSER_EMPTY: &str = "No matching items";
pub const BROWSER_BAD_PATH: &str = "A text field cannot hold this path.";

pub fn browser_unreadable(reason: &str) -> String {
    format!("Cannot read the folder: {reason}")
}
pub const COPIED: &str = "Copied.";
pub const OPTION_CANCEL: &str = "Cancel";
pub const OPTION_CONTINUE: &str = "Run";
pub const OPTION_RETRY: &str = "Try again";
pub const OPTION_REMOVE: &str = "Remove";

pub fn count(number: usize) -> String {
    let digits = number.to_string();
    let mut grouped = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    grouped
}

/// Writes a text as SQL comment lines. Each line break starts a new `-- ` line, so a
/// name or a value with a line break cannot end the comment and become SQL.
pub fn sql_comment(text: &str) -> String {
    text.replace("\r\n", "\n")
        .split(['\r', '\n'])
        .map(|line| format!("-- {line}"))
        .collect::<Vec<_>>()
        .join("\n")
}

pub(super) fn plural(number: usize, noun: &str) -> String {
    let ending = if number == 1 { "" } else { "s" };
    format!("{} {noun}{ending}", count(number))
}
