//! The fields and the sections of the settings.

use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    /// The sidebar. It is one place of the focus.
    Sections,
    Scope,
    Keyboard,
    PageSize,
    RowCap,
    /// The `SCAN` that a Kafka read without its own `SCAN` gets.
    MaxScan,
    /// The messages and the bytes of one batch of a Kafka read.
    BatchMessages,
    BatchBytes,
    CapInSql,
    Budget,
    ReopenTabs,
    QueryHistory,
    AuditProduction,
    BellAfter,
    ProductionRowLimit,
    FormatJson,
    ChartAutoOpen,
    ShowSystemCommands,
    PinSessions,
    SuggestionKeys,
    UndoLimit,
    Theme,
    ExplorerSide,
    HeaderSort,
    ChartNumbers,
    Themes,
    ThemeNew,
    ThemeEdit,
    ThemeDelete,
    ThemeName,
    ThemeBase,
    ThemeColors,
    ThemeDone,
    ThemeBack,
    Mcp,
    McpDefault,
    McpMax,
    McpRemember,
    AiEnabled,
    AiProfile,
    AiModel,
    AiEndpoint,
    AiSource,
    AiPath,
    AiKey,
    AiContext,
    AiOutput,
    AiTimeout,
    AiReasoning,
    AiSimultaneous,
    AiTest,
    ShortcutMode,
    ShortcutCommands,
    ShortcutBack,
    ShortcutBinding,
    ShortcutFinish,
    ShortcutRecord,
    ShortcutRemove,
    ShortcutRestore,
    ShortcutOk,
    ShortcutCancel,
    Save,
    Cancel,
}

/// One group of the sidebar.
pub struct Section {
    pub title: &'static str,
    pub fields: &'static [Field],
    /// Text below the fields. It takes no focus.
    pub help: Option<&'static str>,
}

/// The sidebar. To add a group, add a row here.
pub const SECTIONS: [Section; 7] = [
    Section {
        title: text::SECTION_GENERAL,
        fields: &[
            Field::Keyboard,
            Field::ReopenTabs,
            Field::QueryHistory,
            Field::AuditProduction,
            Field::ProductionRowLimit,
            Field::BellAfter,
            Field::PinSessions,
        ],
        help: None,
    },
    Section {
        title: text::SECTION_EDITOR,
        fields: &[Field::SuggestionKeys, Field::UndoLimit],
        help: None,
    },
    Section {
        title: text::SECTION_RESULTS,
        fields: &[
            Field::PageSize,
            Field::RowCap,
            Field::CapInSql,
            Field::MaxScan,
            Field::BatchMessages,
            Field::BatchBytes,
            Field::Budget,
            Field::FormatJson,
            Field::ChartAutoOpen,
            Field::ChartNumbers,
            Field::ShowSystemCommands,
            Field::HeaderSort,
        ],
        help: None,
    },
    Section {
        title: text::SECTION_APPEARANCE,
        fields: themes::FIELDS,
        help: Some(text::HELP_THEMES),
    },
    Section {
        title: text::SECTION_MCP,
        fields: &[
            Field::Mcp,
            Field::McpDefault,
            Field::McpMax,
            Field::McpRemember,
        ],
        help: Some(text::HELP_MCP),
    },
    Section {
        title: text::SECTION_AUTOCOMPLETE,
        fields: &[
            Field::AiEnabled,
            Field::AiProfile,
            Field::AiModel,
            Field::AiEndpoint,
            Field::AiSource,
            Field::AiPath,
            Field::AiKey,
            Field::AiContext,
            Field::AiOutput,
            Field::AiTimeout,
            Field::AiReasoning,
            Field::AiSimultaneous,
            Field::AiTest,
        ],
        help: None,
    },
    Section {
        title: text::SECTION_SHORTCUTS,
        fields: shortcuts::FIELDS,
        help: None,
    },
];

/// Lists the fields that hold a value, with the index of their section. The buttons and
/// the lists of the themes and of the shortcuts are not in the list.
pub fn value_fields() -> impl Iterator<Item = (usize, Field)> {
    SECTIONS.iter().enumerate().flat_map(|(section, item)| {
        item.fields
            .iter()
            .filter(|field| {
                !matches!(
                    field,
                    Field::Themes
                        | Field::ThemeNew
                        | Field::ThemeEdit
                        | Field::ThemeDelete
                        | Field::AiTest
                        | Field::ShortcutCommands
                        | Field::ShortcutBinding
                        | Field::ShortcutFinish
                        | Field::ShortcutRecord
                        | Field::ShortcutRemove
                        | Field::ShortcutRestore
                        | Field::ShortcutBack
                )
            })
            .map(move |field| (section, *field))
    })
}
