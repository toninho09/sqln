//! The subcommands that print and leave: the saved connections and the completion
//! scripts of the shells.

use crate::connection::Source;
use crate::connector::target::OptionName;
use crate::grid::printable;
use crate::sql::Dialect;
use crate::store::{Scope, Store, config};
use crate::ui::text;

/// Returns the lines of `sqln connections list`: the name, the scope, and the kind of
/// each saved connection, with a tab between them. The lines hold no address.
pub fn connection_lines(store: &Store) -> Result<String, config::ConfigError> {
    let config = config::load(store).config?;
    let lines = config.connections.iter().map(|stored| {
        let scope = match stored.scope {
            Scope::Global => "global",
            Scope::Project => "project",
        };
        let kind = match &stored.definition.source {
            Source::Sqlite(_) => text::VALUE_SQLITE,
            Source::Duckdb(_) => text::VALUE_DUCKDB,
            Source::Network(target) => target.engine.label(),
        };
        format!("{}\t{scope}\t{kind}\n", printable(&stored.definition.name))
    });
    Ok(lines.collect())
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
        match self {
            Self::Bash => bash(&flags.join(" "), &dialects),
            Self::Zsh => zsh(&flags.join(" "), &dialects),
            Self::Fish => fish(&flags, &dialects),
        }
    }
}

fn bash(flags: &str, dialects: &str) -> String {
    format!(
        r#"_sqln() {{
    local cur=${{COMP_WORDS[COMP_CWORD]}} prev=${{COMP_WORDS[COMP_CWORD-1]}}
    COMPREPLY=()
    case $prev in
        -c | --connection)
            local name
            while IFS= read -r name; do
                [[ $name == "$cur"* ]] && COMPREPLY+=("$(printf '%q' "$name")")
            done < <(sqln connections list 2>/dev/null | cut -f1)
            return
            ;;
        --scope) COMPREPLY=($(compgen -W "global project" -- "$cur")); return ;;
        --output) COMPREPLY=($(compgen -W "csv json" -- "$cur")); return ;;
        --dialect) COMPREPLY=($(compgen -W "{dialects}" -- "$cur")); return ;;
        connections) COMPREPLY=($(compgen -W "list" -- "$cur")); return ;;
        completions) COMPREPLY=($(compgen -W "bash zsh fish" -- "$cur")); return ;;
    esac
    if [[ $cur == -* ]]; then
        COMPREPLY=($(compgen -W "{flags}" -- "$cur"))
    elif [[ $COMP_CWORD == 1 && -n $cur ]]; then
        COMPREPLY=($(compgen -W "mcp connections completions" -- "$cur"))
    fi
}}
complete -o default -F _sqln sqln
"#
    )
}

fn zsh(flags: &str, dialects: &str) -> String {
    format!(
        r#"#compdef sqln
_sqln() {{
    case ${{words[CURRENT-1]}} in
        -c|--connection)
            local -a names
            names=(${{(f)"$(sqln connections list 2>/dev/null | cut -f1)"}})
            compadd -a names
            return ;;
        --scope) compadd global project; return ;;
        --output) compadd csv json; return ;;
        --dialect) compadd {dialects}; return ;;
        connections) compadd list; return ;;
        completions) compadd bash zsh fish; return ;;
    esac
    if [[ ${{words[CURRENT]}} == -* ]]; then
        compadd -- {flags}
    else
        (( CURRENT == 2 )) && compadd mcp connections completions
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

fn fish(flags: &[&str], dialects: &str) -> String {
    let mut script = String::from(
        "complete -c sqln -n __fish_use_subcommand -a 'mcp connections completions'\n\
         complete -c sqln -n '__fish_seen_subcommand_from connections' -a list\n\
         complete -c sqln -n '__fish_seen_subcommand_from completions' -a 'bash zsh fish'\n",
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
            "connection" => " -x -a '(sqln connections list 2>/dev/null | cut -f1)'".to_owned(),
            "scope" => " -x -a 'global project'".to_owned(),
            "output" => " -x -a 'csv json'".to_owned(),
            "dialect" => format!(" -x -a '{dialects}'"),
            _ => String::new(),
        };
        script.push_str(&format!("complete -c sqln{short} -l {long}{values}\n"));
    }
    script
}
