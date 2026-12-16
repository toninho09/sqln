//! The connection form.

use ratatui::Frame;
use ratatui::layout::{Position, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use super::icons::connection_symbol;
use super::kit::buttons::{self, RowOptions};
use super::kit::feedback::{draw_note_rows, note_rows};
use super::kit::form::{
    browse_width, choice_value, draw_browse_button, draw_row, flag_mark, focus_style, value_start,
    value_width,
};
use super::kit::geometry::{BORDER_ROWS, FOOTER_ROWS, NOTE_ROWS, modal_width};
use super::kit::input::{self, FieldMode, FieldText, TextSpot};
use super::kit::list::{ListWindow, draw_list_window};
use super::kit::modal::{Modal, SidebarSpec, sidebar_content_width};
use super::kit::style::{self, ListRow, NoteLevel};
use super::text;
use super::theme::Theme;
use crate::connector::target::{HttpAuth, SourceKind, hide_uri_password};
use crate::filter_list::FilterList;
use crate::form::{ConnectionForm, Field, FieldStyle, FormNote, Group, SchemaList, TlsChoice};
use crate::grid::printable;
use crate::store::Scope;

/// The sidebar, the label, and the longest choice fit in this width.
const WIDTH: u16 = 76;
const LABEL_WIDTH: u16 = super::kit::form::LabelWidth::Wide.columns();
/// The rows inside the window, from its top.
const TITLE_ROW: u16 = 1;
const FIRST_FIELD_ROW: u16 = 3;
const MASK: char = '•';
const LIST_WIDTH: u16 = 60;

fn section_title(section: Group) -> &'static str {
    match section {
        Group::General => text::FORM_GENERAL,
        Group::Address => text::FORM_ADDRESS,
        Group::Credentials => text::FORM_CREDENTIALS,
        Group::Security => text::FORM_SECURITY,
        Group::Registry => text::FORM_REGISTRY,
        Group::Options => text::FORM_OPTIONS,
    }
}

/// The screen areas of the sidebar and the fields. The mouse uses them.
#[derive(Clone, Debug, Default)]
pub struct FormLayout {
    pub sections: Vec<(Group, Rect)>,
    pub fields: Vec<(Field, Rect)>,
    /// The buttons of the fields that open a window.
    pub browse: Vec<(Field, Rect)>,
    /// The rows of the list of the schemas and the index of its first row.
    pub list: (Rect, usize),
    /// The text values on screen. A click puts the cursor under the pointer.
    pub texts: Vec<(Field, TextSpot)>,
}

impl FormLayout {
    /// Puts the cursor of the focused text under a click. The form must already have the
    /// focus on the field. Returns false off a text value.
    pub fn click_text(&self, form: &mut ConnectionForm, field: Field, position: Position) -> bool {
        let index = input::click_char(&self.texts, &field, position);
        if let Some(index) = index {
            form.set_cursor(index);
        }
        index.is_some()
    }
}

fn label(kind: SourceKind, field: Field) -> &'static str {
    match field {
        Field::Schemas if matches!(kind, SourceKind::Postgres | SourceKind::Databricks) => {
            text::FIELD_SCHEMAS
        }
        Field::Schemas if kind == SourceKind::Cassandra => text::FIELD_KEYSPACES,
        Field::Schemas => text::FIELD_DATABASES,
        Field::Kind => text::FIELD_KIND,
        Field::Name => text::FIELD_NAME,
        Field::Folder => text::FIELD_FOLDER,
        Field::Scope => text::FIELD_SCOPE,
        Field::Entry => text::FIELD_ENTRY,
        Field::Uri => text::FIELD_URI,
        Field::Host => text::FIELD_HOST,
        Field::Srv => text::FIELD_SRV,
        Field::Port => text::FIELD_PORT,
        Field::Database if matches!(kind, SourceKind::Databricks | SourceKind::Trino) => {
            text::FIELD_CATALOG
        }
        Field::Database if kind == SourceKind::Cassandra => text::FIELD_KEYSPACE,
        Field::Database => text::FIELD_DATABASE,
        Field::User => text::FIELD_USER,
        Field::Password if matches!(kind, SourceKind::Databricks | SourceKind::Libsql) => {
            text::FIELD_TOKEN
        }
        Field::Password => text::FIELD_PASSWORD,
        Field::Credential => text::FIELD_CREDENTIAL,
        Field::Tls => text::FIELD_TLS,
        Field::CaFile => text::FIELD_CA,
        Field::ClientCertificate => text::FIELD_CLIENT_CERTIFICATE,
        Field::ClientKey => text::FIELD_CLIENT_KEY,
        Field::Sasl => text::FIELD_SASL,
        Field::RegistryUrl => text::FIELD_REGISTRY_URL,
        Field::RegistryUser => text::FIELD_REGISTRY_USER,
        Field::RegistryPassword => text::FIELD_REGISTRY_PASSWORD,
        Field::ConsumerGroup => text::FIELD_CONSUMER_GROUP,
        Field::Topics => text::FIELD_TOPICS,
        Field::MaxScan => text::FIELD_MAX_SCAN,
        Field::Warehouse => text::FIELD_WAREHOUSE,
        Field::CloudId => text::FIELD_CLOUD_ID,
        Field::ElasticAuth => text::FIELD_AUTH,
        Field::HttpAuth => text::FIELD_AUTH,
        Field::Header => text::FIELD_HEADER,
        Field::File => text::FIELD_FILE,
        Field::StorageKey => text::FIELD_STORAGE_KEY,
        Field::StorageSecret => text::FIELD_STORAGE_SECRET,
        Field::StorageRegion => text::FIELD_STORAGE_REGION,
        Field::StorageEndpoint => text::FIELD_STORAGE_ENDPOINT,
        Field::ForeignKeys => text::FIELD_FOREIGN_KEYS,
        Field::BusyTimeout => text::FIELD_BUSY,
        Field::Pool => text::FIELD_POOL,
        Field::ReadOnly => text::FIELD_READ_ONLY,
        Field::Production => text::FIELD_PRODUCTION,
        Field::MaskColumns => text::FIELD_MASK_COLUMNS,
        Field::StartupSql => text::FIELD_STARTUP_SQL,
        Field::ConnectTimeout => text::FIELD_CONNECT,
        Field::SqlTimeout => text::FIELD_SQL_TIMEOUT,
        Field::IdleTimeout => text::FIELD_IDLE_TIMEOUT,
        Field::PreConnect => text::FIELD_PRE_CONNECT,
        Field::PasswordCommand => text::FIELD_PASSWORD_COMMAND,
        Field::Theme => text::FIELD_CONNECTION_THEME,
        Field::Icon => text::FIELD_CONNECTION_ICON,
        Field::Test => text::BUTTON_TEST,
        Field::Save => text::BUTTON_SAVE,
        Field::Disconnect => text::BUTTON_DISCONNECT,
        Field::Cancel => text::BUTTON_CANCEL,
        Field::Sections => "",
    }
}

fn choice(form: &ConnectionForm, field: Field) -> &'static str {
    match field {
        Field::Kind => form.kind.label(),
        Field::ElasticAuth if form.api_key => text::VALUE_AUTH_API_KEY,
        Field::ElasticAuth => text::VALUE_AUTH_PASSWORD,
        Field::HttpAuth => match form.http_auth {
            HttpAuth::Basic => text::VALUE_AUTH_PASSWORD,
            HttpAuth::Bearer => text::VALUE_AUTH_BEARER,
            HttpAuth::Header => text::VALUE_AUTH_HEADER,
        },
        Field::Scope if form.scope == Scope::Project => text::VALUE_SCOPE_PROJECT,
        Field::Scope => text::VALUE_SCOPE_GLOBAL,
        Field::Entry if form.use_uri => text::VALUE_URI,
        Field::Entry => text::VALUE_FIELDS,
        Field::Credential if form.credential == crate::store::config::CredentialName::Vault => {
            text::VALUE_VAULT
        }
        Field::Credential => text::VALUE_SESSION,
        Field::Sasl => form.sasl.name(),
        Field::Tls => match form.tls {
            TlsChoice::Auto => text::VALUE_TLS_AUTO,
            TlsChoice::Verify => text::VALUE_TLS_VERIFY,
            TlsChoice::Off => text::VALUE_TLS_OFF,
        },
        // A custom theme has its own name, so `value_line` builds this value.
        Field::Theme => text::VALUE_DEFAULT,
        Field::Icon => form
            .icon
            .map_or(text::VALUE_DEFAULT, text::connection_icon_name),
        _ => match form.foreign_keys {
            None => text::VALUE_DEFAULT,
            Some(true) => text::VALUE_ON,
            Some(false) => text::VALUE_OFF,
        },
    }
}

/// Returns the text of a choice. A custom theme has its own name.
fn choice_text(form: &ConnectionForm, field: Field) -> String {
    if field == Field::Theme {
        form.theme.as_ref().map_or_else(
            || text::VALUE_DEFAULT.to_owned(),
            |name| text::theme_label(name, &form.themes),
        )
    } else {
        choice(form, field).to_owned()
    }
}

/// Returns the label of a field, as the form shows it.
pub fn field_label(form: &ConnectionForm, field: Field) -> &'static str {
    if field == Field::Password && form.kind == SourceKind::Elasticsearch && form.api_key {
        return text::FIELD_API_KEY;
    }
    label(form.kind, field)
}

/// Returns the title of the section that holds a field.
pub fn field_section(field: Field) -> &'static str {
    section_title(field.group())
}

/// Returns the value of a field on one line, as the form shows it. A secret field and
/// an empty field give `None`.
pub fn field_value(form: &ConnectionForm, field: Field) -> Option<String> {
    let value = match field.style() {
        FieldStyle::Secret | FieldStyle::Button => return None,
        FieldStyle::Choice => choice_text(form, field),
        FieldStyle::Flag => text::on_off(form.flag(field)).to_owned(),
        FieldStyle::Text if field == Field::Uri => {
            hide_uri_password(&printable(form.text(field)), MASK)
        }
        FieldStyle::Text => printable(form.text(field)),
    };
    Some(value).filter(|value| !value.is_empty())
}

/// Writes a text value, and it keeps the cursor inside the width. A URI hides its
/// password with one mark for each character, so its columns still name the characters.
fn text_line(
    form: &ConnectionForm,
    field: Field,
    width: usize,
    start: Position,
    theme: &Theme,
) -> (Line<'static>, Option<TextSpot>) {
    let text = match field {
        Field::Password | Field::RegistryPassword | Field::StorageSecret => {
            form.text(field).to_owned()
        }
        Field::Uri => hide_uri_password(&printable(form.text(field)), MASK),
        _ => printable(form.text(field)),
    };
    let mode = match field {
        Field::Password | Field::RegistryPassword | Field::StorageSecret => FieldMode::Masked {
            mask: MASK,
            limit: None,
        },
        Field::Uri => FieldMode::Path,
        _ => FieldMode::Text,
    };
    let (line, spot) = input::line_spot(
        FieldText {
            text: &text,
            cursor: form.cursor,
            width,
            focused: form.focus == field,
            mode,
        },
        start,
        theme,
    );
    (line, spot)
}

/// The value of a field, with the spot of a text.
fn value_line(
    form: &ConnectionForm,
    field: Field,
    width: usize,
    start: Position,
    theme: &Theme,
) -> (Line<'static>, Option<TextSpot>) {
    let style = focus_style(form.focus == field, theme);
    let line = match field.style() {
        FieldStyle::Choice => {
            let symbol = form
                .icon
                .filter(|_| field == Field::Icon)
                .map_or(String::new(), |icon| Theme::icon(connection_symbol(icon)));
            let value = choice_text(form, field);
            Line::from(Span::styled(
                choice_value(&format!("{symbol}{value}")),
                style,
            ))
        }
        FieldStyle::Flag => Line::from(Span::styled(flag_mark(form.flag(field)), style)),
        _ => {
            return text_line(form, field, width, start, theme);
        }
    };
    (line, None)
}

/// Draws one row: the focus mark, the label, and the value. It returns the area of the
/// button of a field that opens a window, and the place of a text value.
fn draw_field_row(
    frame: &mut Frame,
    area: Rect,
    form: &ConnectionForm,
    field: Field,
    theme: &Theme,
) -> (Option<Rect>, Option<(Field, TextSpot)>) {
    let focused = form.focus == field;
    let mut width = value_width(area, LABEL_WIDTH);
    if field.opens_window() {
        width = width.saturating_sub(usize::from(browse_width(theme)));
    }
    let start = Position::new(value_start(area, LABEL_WIDTH), area.y);
    let (line, text) = value_line(form, field, width.max(1), start, theme);
    let text = text.map(|spot| (field, spot));
    draw_row(
        frame,
        area,
        (field_label(form, field), LABEL_WIDTH),
        focused,
        line,
        theme,
    );
    let button = field
        .opens_window()
        .then(|| draw_browse_button(frame, area, focused, theme));
    (button, text)
}

pub fn draw_form(frame: &mut Frame, form: &ConnectionForm, theme: &Theme) -> FormLayout {
    let sections = form.sections();
    // All sections keep the size of the largest one, so the window does not move.
    let tallest = sections
        .iter()
        .map(|section| form.fields_of(*section).len())
        .max()
        .unwrap_or(0);
    let title = match &form.editing {
        None => text::TITLE_NEW_CONNECTION.to_owned(),
        Some(_) => text::edit_connection_title(&printable(form.text(Field::Name))),
    };
    let open = form.shown_section();
    let titles: Vec<&str> = sections
        .iter()
        .map(|section| section_title(*section))
        .collect();
    let index = sections
        .iter()
        .position(|section| *section == open)
        .unwrap_or(0);
    let tallest = u16::try_from(tallest).unwrap_or(u16::MAX);
    let width = modal_width(frame.area().width, WIDTH);
    // The hint of a failure takes rows below the note. The window grows only into the
    // free rows of the screen, so the fields keep their places.
    let hint = match &form.note {
        Some(FormNote::Error(failure)) => failure.hint(),
        _ => None,
    };
    let hint_rows = hint.as_deref().map_or(0, |hint| {
        note_rows(hint, sidebar_content_width(width), u16::MAX)
    });
    let height = BORDER_ROWS + FIRST_FIELD_ROW + tallest + FOOTER_ROWS;
    let extra = hint_rows.min(frame.area().height.saturating_sub(height));
    let modal = Modal::form(width, FIRST_FIELD_ROW, tallest.saturating_add(extra))
        .title(title)
        .heading_row(TITLE_ROW)
        .sidebar(SidebarSpec {
            titles: &titles,
            open: index,
            focused: form.focus == Field::Sections,
            headings: &[],
        })
        .open(frame, theme);
    let pane = modal.pane;
    let mut layout = FormLayout {
        sections: sections.into_iter().zip(modal.sidebar_rows).collect(),
        ..FormLayout::default()
    };

    let content = modal.content;
    let heading = section_title(open).to_uppercase();
    frame.render_widget(Paragraph::new(heading).style(theme.panel_title), content);
    for (y, field) in (pane.y + FIRST_FIELD_ROW..).zip(form.section_fields()) {
        let row = Rect {
            y,
            height: 1,
            ..pane
        };
        let (button, text) = draw_field_row(frame, row, form, field, theme);
        if let Some(button) = button {
            layout.browse.push((field, button));
        }
        layout.texts.extend(text);
        layout.fields.push((field, row));
    }

    let button_row = modal.button_row;
    if let Some(note) = &form.note {
        let (message, level) = match note {
            FormNote::Info(message) => (message, NoteLevel::Info),
            FormNote::Success(message) => (message, NoteLevel::Success),
            FormNote::Error(failure) => (&failure.message, NoteLevel::Error),
        };
        // The note keeps at least one row, and the hint takes the rows below it.
        let rows = NOTE_ROWS + extra;
        let hint_rows = hint_rows.min(rows.saturating_sub(1));
        if let Some(hint) = hint.as_deref().filter(|_| hint_rows > 0) {
            let style = style::note_style(NoteLevel::Hint, theme);
            draw_note_rows(frame, content, button_row, hint, style, hint_rows);
        }
        draw_note_rows(
            frame,
            content,
            button_row.saturating_sub(hint_rows),
            message,
            style::note_style(level, theme),
            (rows - hint_rows).min(NOTE_ROWS),
        );
    }
    let buttons = buttons::dialog_items(
        form.buttons()
            .into_iter()
            .map(|field| (field, field_label(form, field))),
        form.focus,
        theme,
    );
    layout.fields.extend(buttons::draw(
        frame,
        Rect {
            y: button_row,
            height: 1,
            ..content
        },
        RowOptions::DIALOG,
        &buttons,
        theme,
    ));
    if let Some(open) = &form.schema_list {
        layout.list = draw_schema_list(frame, form.kind, open, theme);
    }
    layout
}

/// Draws the list of the schemas over the form. It returns the area of the rows and the
/// index of the first row.
fn draw_schema_list(
    frame: &mut Frame,
    kind: SourceKind,
    open: &SchemaList,
    theme: &Theme,
) -> (Rect, usize) {
    let window = ListWindow {
        title: label(kind, Field::Schemas),
        empty: if open.loading {
            text::SCHEMA_LIST_READING
        } else {
            text::NO_SCHEMA_MATCH
        },
        width: LIST_WIDTH,
    };
    // The marked names wait for the names of the server.
    let waiting = FilterList::new(Vec::new(), String::clone);
    let list = if open.loading {
        &waiting
    } else {
        open.list.list()
    };
    draw_list_window(
        frame,
        &window,
        list,
        theme,
        |frame, area, name, selected| {
            let style = style::list_row_style(
                if selected {
                    ListRow::Selected
                } else {
                    ListRow::Normal
                },
                theme,
            );
            frame.buffer_mut().set_style(area, style);
            let mark = flag_mark(open.list.is_marked(name));
            let line = format!(" {mark} {}", printable(name));
            frame.render_widget(Paragraph::new(line), area);
        },
    )
    .list()
}
