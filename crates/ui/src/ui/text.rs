//! Interface text that needs the types of the interface layers.
//! The other text is in `crate::text`.

use crate::export::{CopyFormat, ExportFormat};
use crate::generate::Template;
use crate::import::ImportFormat;
use crate::import_form::Section;
use crate::input::{Action, SuggestionKeys};
use crate::structure::SessionSignal;

pub use crate::text::*;

mod commands;
mod guide;

pub use commands::*;
pub use guide::*;

/// Lists the commands of an open suggestion list.
pub fn hint_list(keys: SuggestionKeys, (enter, tab): (HintPart, HintPart)) -> Vec<HintPart> {
    let (accept, other) = match keys {
        SuggestionKeys::Tab => ("Tab", Some(enter)),
        SuggestionKeys::Enter => ("Enter", Some(tab)),
        SuggestionKeys::Both => ("Tab/Enter", None),
    };
    let mut parts = vec![(accept, "accept"), ("Up/Down", "move")];
    parts.extend(other);
    parts.push(("Esc", "close list"));
    parts
}

pub fn suggestion_keys_name(keys: SuggestionKeys) -> &'static str {
    match keys {
        SuggestionKeys::Tab => "Tab",
        SuggestionKeys::Enter => "Enter",
        SuggestionKeys::Both => "Tab or Enter",
    }
}

pub fn explorer_side_name(side: crate::store::config::ExplorerSide) -> &'static str {
    use crate::store::config::ExplorerSide;
    match side {
        ExplorerSide::Left => "Left",
        ExplorerSide::Right => "Right",
    }
}

pub fn header_sort_name(sort: crate::store::config::HeaderSort) -> &'static str {
    use crate::store::config::HeaderSort;
    match sort {
        HeaderSort::Memory => "Memory",
        HeaderSort::Database => "Database",
    }
}

pub fn theme_name(name: &crate::store::config::ThemeName) -> &'static str {
    use crate::store::config::ThemeName;
    match name {
        ThemeName::Auto => "Auto",
        ThemeName::Astrodark => "Astrodark",
        ThemeName::Ansi => "Terminal colors",
        ThemeName::TokyoNight => "Tokyo Night",
        ThemeName::CatppuccinMocha => "Catppuccin Mocha",
        ThemeName::CatppuccinLatte => "Catppuccin Latte",
        ThemeName::Gruvbox => "Gruvbox",
        ThemeName::Nord => "Nord",
        ThemeName::Dracula => "Dracula",
        ThemeName::OneDark => "One Dark",
        ThemeName::Monokai => "Monokai",
        ThemeName::SolarizedDark => "Solarized Dark",
        ThemeName::SolarizedLight => "Solarized Light",
        ThemeName::GithubDark => "GitHub Dark",
        ThemeName::RosePine => "Rose Pine",
        ThemeName::HighContrast => "High Contrast",
        ThemeName::HighContrastLight => "High Contrast Light",
        ThemeName::Everforest => "Everforest",
        ThemeName::Kanagawa => "Kanagawa",
        ThemeName::NightOwl => "Night Owl",
        ThemeName::RosePineDawn => "Rose Pine Dawn",
        ThemeName::EverforestLight => "Everforest Light",
        ThemeName::Ember => "Ember",
        ThemeName::Custom(_) => "Custom",
    }
}

/// The name of a theme in lists. A custom theme shows its own name.
pub fn theme_label(
    name: &crate::store::config::ThemeName,
    custom: &crate::ui::theme::ThemeCatalog,
) -> String {
    match name {
        crate::store::config::ThemeName::Custom(id) => {
            crate::grid::printable(custom.name_of(id).unwrap_or(id))
        }
        name => theme_name(name).to_owned(),
    }
}

pub fn connection_icon_name(icon: crate::store::config::ConnectionIcon) -> &'static str {
    use crate::store::config::ConnectionIcon;
    match icon {
        ConnectionIcon::Warning => "Warning",
        ConnectionIcon::Skull => "Skull",
        ConnectionIcon::Radiation => "Radiation",
        ConnectionIcon::Flag => "Flag",
        ConnectionIcon::Crown => "Crown",
        ConnectionIcon::Flask => "Flask",
        ConnectionIcon::Star => "Star",
        ConnectionIcon::Diamond => "Diamond",
        ConnectionIcon::Tools => "Tools",
        ConnectionIcon::Gear => "Gear",
        ConnectionIcon::Home => "Home",
        ConnectionIcon::Heart => "Heart",
        ConnectionIcon::Snowflake => "Snowflake",
        ConnectionIcon::Check => "Check",
    }
}
pub fn run_preview(
    preview: Result<crate::editor::RunPreview, crate::editor::RunRefusal>,
    selection: bool,
    script: bool,
) -> String {
    let target = match preview {
        Ok(preview) => {
            let kind = if selection { "Selection" } else { "Statement" };
            if preview.first_line == preview.last_line {
                format!("{kind}: Line {}", preview.first_line)
            } else {
                format!("{kind}: Lines {}–{}", preview.first_line, preview.last_line)
            }
        }
        Err(crate::editor::RunRefusal::CursorOutside) => "No statement at cursor".to_owned(),
        Err(crate::editor::RunRefusal::NoStatement) => "No statement to run".to_owned(),
        Err(crate::editor::RunRefusal::NoSubquery) => NO_SUBQUERY.to_owned(),
    };
    if script {
        format!("{target} · Script: whole script")
    } else {
        target
    }
}

pub fn shortcut_region(region: crate::input::Region) -> &'static str {
    match region {
        crate::input::Region::Global => VALUE_SCOPE_GLOBAL,
        crate::input::Region::Editor => REGION_EDITOR,
        crate::input::Region::Navigator => REGION_NAVIGATOR,
        crate::input::Region::Grid => REGION_GRID,
        crate::input::Region::Diagram => REGION_DIAGRAM,
        crate::input::Region::Review => REGION_REVIEW,
    }
}
/// Returns the row of a SQL template in its list.
pub fn template_name(template: Template) -> &'static str {
    match template {
        Template::SelectAll => "SELECT *",
        Template::SelectColumns => "SELECT with the columns",
        Template::Insert => "INSERT",
        Template::Update => "UPDATE",
        Template::Delete => "DELETE",
    }
}

/// The warning of a theme that the files no longer hold.
pub fn theme_missing(id: &str) -> String {
    format!(
        "The theme {} is missing. The default theme applies.",
        crate::grid::printable(id)
    )
}

pub fn export_format_name(format: ExportFormat) -> &'static str {
    match format {
        ExportFormat::Csv => "CSV",
        ExportFormat::Tsv => "TSV",
        ExportFormat::Json => "JSON",
        ExportFormat::JsonLines => "JSON Lines",
        ExportFormat::Markdown => "Markdown",
        ExportFormat::Parquet => "Parquet",
        ExportFormat::Xlsx => "XLSX",
        ExportFormat::SqlInsert => "SQL INSERT",
    }
}

pub fn copy_format_name(format: CopyFormat) -> &'static str {
    match format {
        CopyFormat::Csv => "CSV",
        CopyFormat::Json => "JSON",
        CopyFormat::Markdown => "Markdown table",
        CopyFormat::MarkdownWithQuery => "Markdown with the query",
        CopyFormat::SqlInsert => "SQL INSERT",
        CopyFormat::InList => "IN (...) list",
    }
}

pub fn import_format_name(format: ImportFormat) -> &'static str {
    match format {
        ImportFormat::Csv => "CSV",
        ImportFormat::Tsv => "TSV",
        ImportFormat::Json => "JSON",
        ImportFormat::JsonLines => "JSON Lines",
    }
}

pub fn import_section_name(section: Section) -> &'static str {
    match section {
        Section::File => "File",
        Section::Format => "Format",
        Section::Columns => "Columns",
        Section::Options => "Options",
        Section::Preview => "Preview",
    }
}

pub fn keyboard_name(name: crate::store::config::KeyboardName) -> String {
    match name {
        crate::store::config::KeyboardName::Conventional => MODE_CONVENTIONAL.to_owned(),
        crate::store::config::KeyboardName::Vim => MODE_VIM.to_owned(),
    }
}

/// The note of an empty suggestion list that waits for the columns of a relation. The
/// columns of a Kafka topic are the fields of its schemas.
pub fn reading_columns(relation: &str, dialect: crate::sql::Dialect) -> String {
    if dialect.language() == crate::sql::dialect::Language::Kafka {
        format!("Reading the fields of {relation}.")
    } else {
        format!("Reading the columns of {relation}.")
    }
}

pub fn syntax_summary(report: &crate::sql::diagnostics::Report, row: usize) -> Option<String> {
    let diagnostic = report
        .diagnostics
        .iter()
        .find(|item| item.location.is_some_and(|(line, _)| line == row + 1))
        .or_else(|| report.diagnostics.first());
    diagnostic
        .map(|item| {
            let place = item
                .location
                .map_or_else(String::new, |(line, column)| format!(" L{line}:C{column}"));
            let partial = if report.note.is_some() {
                ", partial"
            } else {
                ""
            };
            format!(
                "Syntax warning ({}{partial}){place}: {}",
                report.diagnostics.len(),
                item.message
            )
        })
        .or_else(|| report.note.clone())
}

pub fn syntax_details(report: &crate::sql::diagnostics::Report) -> String {
    let mut text = format!("{SYNTAX_LIMITATION}\n\n");
    for (index, item) in report.diagnostics.iter().enumerate() {
        let place = item.location.map_or_else(
            || "Location unavailable".into(),
            |(line, column)| format!("Line {line}, column {column}"),
        );
        text.push_str(&format!("{}. {place}: {}\n\n", index + 1, item.message));
    }
    if let Some(note) = &report.note {
        text.push_str(note);
    }
    text
}

/// Writes the question before a signal. An open transaction of that session rolls back.
/// `blocking` names the session that holds a lock, in the tab of the lock waits, so the
/// user knows which side of the wait receives the signal.
pub fn session_signal_body(
    signal: SessionSignal,
    session: u64,
    user: &str,
    query: &str,
    blocking: bool,
    chain: Option<&str>,
) -> String {
    let effect = match signal {
        SessionSignal::CancelQuery => "The query stops, and the session stays open.",
        SessionSignal::EndSession => {
            "The session closes, and the database undoes its open transaction."
        }
    };
    let role = if blocking {
        "Blocking session"
    } else {
        "Session"
    };
    // A chain of more than one wait: the session of the row also waits for another one.
    let waits = chain
        .filter(|chain| chain.matches(" > ").count() > 1)
        .map(|chain| format!("\nIt is in the chain of waits {chain}."))
        .unwrap_or_default();
    format!("{role} {session} of {user}.{waits}\n{effect}\n\n{query}")
}

/// Returns the name of an access level, as the options of the access request show it.
pub fn agent_access_name(access: crate::store::config::AgentAccess) -> &'static str {
    use crate::store::config::AgentAccess;
    match access {
        AgentAccess::Propose => AGENT_ALLOW,
        AgentAccess::Direct => AGENT_ALLOW_ALL,
        AgentAccess::Full => AGENT_FULL,
    }
}
/// Returns the name of a default access in the settings.
pub fn agent_default_name(value: crate::store::config::AgentDefault) -> &'static str {
    value.access().map_or(AGENT_ASK, agent_access_name)
}
pub fn agent_endpoint(error: &std::io::Error) -> String {
    format!(
        "Agent endpoint unavailable: {}. Check the private runtime directory.",
        crate::grid::printable(&error.to_string())
    )
}
