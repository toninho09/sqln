//! The documents that list the keys and the commands of the code.

use sqln_core::input::{Action, KeyboardMode, Region};
use sqln_core::text;

const REGIONS: [Region; 6] = [
    Region::Global,
    Region::Editor,
    Region::Navigator,
    Region::Grid,
    Region::Diagram,
    Region::Review,
];

fn document(name: &str) -> String {
    let path = format!("{}/../../docs/{name}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{path}: {error}"))
}

/// The text of one section of a document, from its heading to the next heading of the
/// same level.
fn section<'a>(text: &'a str, heading: &str) -> &'a str {
    let start = text
        .find(heading)
        .unwrap_or_else(|| panic!("the document has no {heading:?}"));
    let body = &text[start + heading.len()..];
    let end = body.find("\n## ").unwrap_or(body.len());
    &body[..end]
}

/// The ways the document writes a key of the key map. The screen writes `Pageup`, and
/// the document `PageUp`; a Vim sequence such as `g g` is `gg` in the document.
fn written(label: &str) -> Vec<String> {
    let spelled = label
        .replace("Pageup", "PageUp")
        .replace("Pagedown", "PageDown")
        .replace("Del", "Delete");
    let mut forms = vec![format!("`{spelled}`")];
    if spelled.split(' ').all(|part| part.chars().count() == 1) {
        forms.push(format!("`{}`", spelled.replace(' ', "")));
    }
    forms
}

/// An arrow key, alone or with `Shift`: the document writes "arrows" for the four.
fn is_arrow(label: &str) -> bool {
    let last = label.rsplit([' ', '+']).next().unwrap_or_default();
    matches!(last, "Up" | "Down" | "Left" | "Right")
}

/// Each default key of the conventional and Vim modes is in `docs/KEYMAP.md`, as the
/// screen writes it. A key after the `Ctrl+W` prefix can be a row of the prefix table.
/// Arrow keys are left out, because the document writes them as "arrows".
#[test]
fn the_keymap_document_lists_each_default_key() {
    let keymap = document("KEYMAP.md");
    let prefix = section(&keymap, "## `Ctrl+W` prefix");
    let mut missing = Vec::new();
    for region in REGIONS {
        for action in Action::in_region(region) {
            for mode in [KeyboardMode::Conventional, KeyboardMode::Vim] {
                for key in action.default_keys(mode) {
                    let label = text::key_label(&key);
                    if is_arrow(&label) {
                        continue;
                    }
                    let in_prefix = label
                        .strip_prefix("Ctrl+W ")
                        .is_some_and(|rest| prefix.contains(&format!("| `{rest}`")));
                    if !in_prefix && !written(&label).iter().any(|form| keymap.contains(form)) {
                        missing.push(format!("{} ({mode:?}): `{label}`", action.name()));
                    }
                }
            }
        }
    }
    missing.dedup();
    assert!(
        missing.is_empty(),
        "KEYMAP.md lacks:\n{}",
        missing.join("\n")
    );
}

/// The words of `sqln --help` that start with `-`, such as `--read-only` or `-c`.
fn options(help: &str) -> Vec<&str> {
    let mut found: Vec<&str> = help
        .split(|c: char| c.is_whitespace() || c == ',' || c == '[' || c == ']')
        .filter(|word| word.starts_with('-') && word.len() > 1 && word != &"-")
        .map(|word| word.split('=').next().unwrap_or(word))
        .map(|word| word.trim_end_matches(['.', ')']))
        .filter(|word| {
            word.chars()
                .nth(1)
                .is_some_and(|c| c == '-' || c.is_ascii_alphabetic())
        })
        .collect();
    found.sort_unstable();
    found.dedup();
    found
}

/// Each option, each usage line, and each help topic of `sqln --help` is in
/// `docs/CLI.md`.
#[test]
fn the_cli_document_lists_each_option_and_topic() {
    let cli = document("CLI.md");
    let mut missing = Vec::new();
    for option in options(text::HELP) {
        if !cli.contains(&format!("`{option}")) && !cli.contains(&format!("{option} ")) {
            missing.push(format!("option {option}"));
        }
    }
    let usage = text::HELP
        .lines()
        .skip_while(|line| !line.starts_with("Usage:"))
        .take_while(|line| !line.trim().is_empty())
        .map(|line| line.trim_start_matches("Usage:").trim());
    for line in usage {
        if !cli.contains(line) {
            missing.push(format!("usage {line}"));
        }
    }
    for topic in text::HELP_TOPICS {
        if !cli.contains(&format!("`{topic}`")) && !cli.contains(&format!("sqln help {topic}")) {
            missing.push(format!("topic {topic}"));
        }
    }
    assert!(missing.is_empty(), "CLI.md lacks:\n{}", missing.join("\n"));
}

/// Each line of an option description that continues on the next line starts at the
/// column of the description, in `sqln --help` and in each topic.
#[test]
fn the_cli_help_keeps_the_option_descriptions_aligned() {
    for (name, help) in [
        ("--help", text::HELP),
        ("describe", text::CLI_TOPIC_DESCRIBE),
        ("execute", text::CLI_TOPIC_EXECUTE),
        ("watch", text::CLI_TOPIC_WATCH),
        ("connections", text::CLI_TOPIC_CONNECTIONS),
        ("completions", text::CLI_TOPIC_COMPLETIONS),
        ("mcp", text::CLI_TOPIC_MCP),
    ] {
        let options = help
            .lines()
            .skip_while(|line| *line != "Options:")
            .skip(1)
            .take_while(|line| line.starts_with(' '));
        for line in options {
            let indent = line.len() - line.trim_start_matches(' ').len();
            assert!(
                indent == 2 || indent == 25,
                "sqln help {name}: a line with {indent} spaces: {line:?}"
            );
        }
    }
}
