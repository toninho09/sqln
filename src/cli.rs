//! The subcommands that print and leave: the help topics, the saved connections, and
//! the completion scripts of the shells.

use serde_json::json;

use crate::connection::Source;
use crate::connector::target::OptionName;
use crate::grid::printable;
use crate::sql::Dialect;
use crate::sql::dialect::Language;
use crate::store::{Scope, Store, config};
use crate::ui::text;

/// Returns the syntax guide of a query language of SQLN.
pub fn guide(language: Language) -> Option<&'static str> {
    match language {
        Language::Sql | Language::Redis => None,
        Language::Kafka => Some(crate::connector::kafka::GUIDE),
        Language::Mongodb => Some(sqln_lang::mongodb::GUIDE),
        Language::Elasticsearch => Some(sqln_lang::elasticsearch::GUIDE),
        Language::Cql => Some(crate::sql::cql::GUIDE),
        Language::Prometheus => Some(sqln_lang::prometheus::GUIDE),
        Language::Loki => Some(sqln_lang::loki::GUIDE),
    }
}

/// Returns the text of `sqln help <topic>`. The topics are `HELP_TOPICS`.
pub fn help(topic: &str) -> Option<&'static str> {
    match topic {
        "describe" => Some(text::CLI_TOPIC_DESCRIBE),
        "execute" => Some(text::CLI_TOPIC_EXECUTE),
        "watch" => Some(text::CLI_TOPIC_WATCH),
        "connections" => Some(text::CLI_TOPIC_CONNECTIONS),
        "completions" => Some(text::CLI_TOPIC_COMPLETIONS),
        "mcp" => Some(text::CLI_TOPIC_MCP),
        "kafka" => guide(Language::Kafka),
        "mongodb" => guide(Language::Mongodb),
        "elasticsearch" => guide(Language::Elasticsearch),
        "cassandra" => guide(Language::Cql),
        "prometheus" => guide(Language::Prometheus),
        "loki" => guide(Language::Loki),
        _ => None,
    }
}

fn scope_name(scope: Scope) -> &'static str {
    match scope {
        Scope::Global => "global",
        Scope::Project => "project",
    }
}

fn kind_name(source: &Source) -> &'static str {
    match source {
        Source::Sqlite(_) => text::VALUE_SQLITE,
        Source::Duckdb(_) => text::VALUE_DUCKDB,
        Source::Network(target) => target.engine.label(),
    }
}

/// Returns the lines of `sqln connections list`: the name, the scope, and the kind of
/// each saved connection, with a tab between them. The lines hold no address.
pub fn connection_lines(store: &Store) -> Result<String, config::ConfigError> {
    let config = config::load(store).config?;
    let lines = config.connections.iter().map(|stored| {
        let scope = scope_name(stored.scope);
        let kind = kind_name(&stored.definition.source);
        format!("{}\t{scope}\t{kind}\n", printable(&stored.definition.name))
    });
    Ok(lines.collect())
}

/// Returns `sqln connections list --output json`: one array. It holds no address. The
/// JSON escapes keep each name as it is, so `--connection` finds it.
pub fn connection_json(store: &Store) -> Result<String, config::ConfigError> {
    let config = config::load(store).config?;
    let connections: Vec<_> = config
        .connections
        .iter()
        .map(|stored| {
            json!({
                "name": stored.definition.name,
                "scope": scope_name(stored.scope),
                "kind": kind_name(&stored.definition.source),
                "readOnly": stored.definition.read_only,
                "production": stored.definition.production,
            })
        })
        .collect();
    Ok(format!("{}\n", serde_json::Value::Array(connections)))
}

/// A shell with a completion script.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shell {
    Bash,
    Zsh,
    Fish,
}

impl Shell {
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "bash" => Some(Self::Bash),
            "zsh" => Some(Self::Zsh),
            "fish" => Some(Self::Fish),
            _ => None,
        }
    }

    /// Returns the completion script. The names of the connections come from
    /// `sqln connections list` at each completion.
    pub fn script(self) -> String {
        let mut flags: Vec<&str> = text::OPTIONS.to_vec();
        flags.extend(OptionName::ALL.map(OptionName::flag));
        let dialects = Dialect::ALL.map(Dialect::name).join(" ");
        let topics = text::HELP_TOPICS.join(" ");
        let commands = text::COMMANDS.join(" ");
        match self {
            Self::Bash => bash(&flags.join(" "), &dialects, &topics, &commands),
            Self::Zsh => zsh(&flags.join(" "), &dialects, &topics, &commands),
            Self::Fish => fish(&flags, &dialects, &topics, &commands),
        }
    }
}

fn bash(flags: &str, dialects: &str, topics: &str, commands: &str) -> String {
    format!(
        r#"_sqln() {{
    local cur=${{COMP_WORDS[COMP_CWORD]}} prev=${{COMP_WORDS[COMP_CWORD-1]}}
    COMPREPLY=()
    case $prev in
        -c | --connection | test)
            if [[ $prev != test || ${{COMP_WORDS[1]}} == connections ]]; then
                local name
                while IFS= read -r name; do
                    [[ $name == "$cur"* ]] && COMPREPLY+=("$(printf '%q' "$name")")
                done < <(sqln connections list 2>/dev/null | cut -f1)
                return
            fi
            ;;
        --scope) COMPREPLY=($(compgen -W "global project" -- "$cur")); return ;;
        --output) COMPREPLY=($(compgen -W "csv json markdown parquet" -- "$cur")); return ;;
        --dialect) COMPREPLY=($(compgen -W "{dialects}" -- "$cur")); return ;;
        connections) COMPREPLY=($(compgen -W "list test" -- "$cur")); return ;;
        completions) COMPREPLY=($(compgen -W "bash zsh fish" -- "$cur")); return ;;
        help) COMPREPLY=($(compgen -W "{topics}" -- "$cur")); return ;;
    esac
    if [[ $cur == -* ]]; then
        COMPREPLY=($(compgen -W "{flags}" -- "$cur"))
    elif [[ $COMP_CWORD == 1 && -n $cur ]]; then
        COMPREPLY=($(compgen -W "{commands}" -- "$cur"))
    fi
}}
complete -o default -F _sqln sqln
"#
    )
}

fn zsh(flags: &str, dialects: &str, topics: &str, commands: &str) -> String {
    format!(
        r#"#compdef sqln
_sqln() {{
    case ${{words[CURRENT-1]}} in
        -c|--connection|test)
            if [[ ${{words[CURRENT-1]}} != test || ${{words[2]}} == connections ]]; then
                local -a names
                names=(${{(f)"$(sqln connections list 2>/dev/null | cut -f1)"}})
                compadd -a names
                return
            fi ;;
        --scope) compadd global project; return ;;
        --output) compadd csv json markdown parquet; return ;;
        --dialect) compadd {dialects}; return ;;
        connections) compadd list test; return ;;
        completions) compadd bash zsh fish; return ;;
        help) compadd {topics}; return ;;
    esac
    if [[ ${{words[CURRENT]}} == -* ]]; then
        compadd -- {flags}
    else
        (( CURRENT == 2 )) && compadd {commands}
        _files
    fi
}}
if [[ $funcstack[1] == _sqln ]]; then
    _sqln "$@"
else
    compdef _sqln sqln
fi
"#
    )
}

fn fish(flags: &[&str], dialects: &str, topics: &str, commands: &str) -> String {
    let names = "(sqln connections list 2>/dev/null | cut -f1)";
    let mut script = format!(
        "complete -c sqln -n __fish_use_subcommand -a '{commands}'\n\
         complete -c sqln -n '__fish_seen_subcommand_from connections' -a 'list test'\n\
         complete -c sqln -n '__fish_seen_subcommand_from connections; \
         and __fish_seen_subcommand_from test' -x -a '{names}'\n\
         complete -c sqln -n '__fish_seen_subcommand_from completions' -a 'bash zsh fish'\n\
         complete -c sqln -n '__fish_seen_subcommand_from help' -a '{topics}'\n"
    );
    for flag in flags {
        let Some(long) = flag.strip_prefix("--") else {
            continue;
        };
        let short = match long {
            "connection" => " -s c",
            "help" => " -s h",
            "version" => " -s V",
            _ => "",
        };
        let values = match long {
            "connection" => format!(" -x -a '{names}'"),
            "scope" => " -x -a 'global project'".to_owned(),
            "output" => " -x -a 'csv json markdown parquet'".to_owned(),
            "dialect" => format!(" -x -a '{dialects}'"),
            "schema" => " -x".to_owned(),
            _ => String::new(),
        };
        script.push_str(&format!("complete -c sqln{short} -l {long}{values}\n"));
    }
    script
}
