//! The texts that list the languages that are not SQL follow `Dialect::language`.

use sqln_core::text;
use sqln_sql::sql::Dialect;
use sqln_sql::sql::dialect::Language;

fn document(name: &str) -> String {
    let path = format!("{}/../../docs/{name}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{path}: {error}"))
}

/// The dialects whose language is not SQL, by name.
fn languages() -> Vec<&'static str> {
    let mut names: Vec<&str> = Dialect::ALL
        .into_iter()
        .filter(|dialect| dialect.language() != Language::Sql)
        .map(Dialect::name)
        .collect();
    names.dedup();
    names
}

/// The texts that name the languages without transactions or with a syntax guide name
/// each one. A new language that is not SQL fails here until each text names it.
#[test]
fn the_texts_name_each_language_that_is_not_sql() {
    let cli = document("CLI.md").to_lowercase();
    let help: String = text::HELP.split_whitespace().collect::<Vec<_>>().join(" ");
    let help = help.to_lowercase();
    let refusal = text::SINGLE_TRANSACTION_UNSUPPORTED.to_lowercase();
    let instructions = text::MCP_INSTRUCTIONS.to_lowercase();
    let single = cli
        .lines()
        .find(|line| line.starts_with("`--single-transaction` opens"))
        .expect("CLI.md explains --single-transaction")
        .to_owned();
    let mut missing = Vec::new();
    for name in languages() {
        if !refusal.contains(name) {
            missing.push(format!("{name}: the refusal of --single-transaction"));
        }
        if !single.contains(name) {
            missing.push(format!("{name}: --single-transaction in CLI.md"));
        }
        let option = help
            .split("--single-transaction run")
            .nth(1)
            .unwrap_or_default();
        let option = option.split(" --").next().unwrap_or_default();
        if !option.contains(name) {
            missing.push(format!("{name}: --single-transaction in sqln --help"));
        }
        if text::HELP_TOPICS.contains(&name) {
            if !instructions.contains(&format!("syntax.{name}")) {
                missing.push(format!("{name}: syntax.<name> in the MCP instructions"));
            }
            if !cli.contains(&format!("sqln help {name}")) {
                missing.push(format!("{name}: sqln help {name} in CLI.md"));
            }
        }
    }
    assert!(missing.is_empty(), "missing names:\n{}", missing.join("\n"));
}
