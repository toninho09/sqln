//! The mouse in the windows over the screen: dialogs, lists, forms, and settings.

use super::*;
use crate::ui::kit::list::prompt_char_at;

impl App {
    pub(in crate::app) fn on_dialog_mouse(&mut self, mouse: MouseEvent) {
        if !matches!(mouse.kind, MouseEventKind::Down(MouseButton::Left)) {
            return;
        }
        let (options, row, serial) = &self.view.layout.dialog;
        // A click that arrives before the next frame can find another dialog in
        // front. The places of the drawn dialog do not apply to it.
        if self.modals.dialogs.front().map(|dialog| dialog.serial) != Some(*serial) {
            return;
        }
        let option = options
            .iter()
            .find(|(start, end, _)| {
                mouse.row == *row && mouse.column >= *start && mouse.column < *end
            })
            .map(|(_, _, index)| *index);
        let Some(index) = option else { return };
        if let Some(dialog) = self.modals.dialogs.pop_front()
            && let Some((_, action)) = dialog.options.get(index)
        {
            self.on_dialog_action(action.clone());
        }
    }

    pub(in crate::app) fn on_picker_mouse(&mut self, mouse: MouseEvent) {
        let place = self.view.layout.picker;
        let (area, first) = place.list();
        let position = Position::new(mouse.column, mouse.row);
        let inside = area.contains(position);
        let Some(picker) = &mut self.modals.picker else {
            return;
        };
        match mouse.kind {
            MouseEventKind::Down(_) if !place.window.contains(position) => {
                self.modals.picker = None;
            }
            MouseEventKind::Down(MouseButton::Left) if inside => {
                let index = first + usize::from(mouse.row - area.y);
                if index < picker.items.len() {
                    picker.cursor = index;
                    self.accept_picker();
                }
            }
            MouseEventKind::ScrollUp => picker.cursor = picker.cursor.saturating_sub(1),
            MouseEventKind::ScrollDown => {
                picker.cursor = (picker.cursor + 1).min(picker.items.len().saturating_sub(1));
            }
            _ => {}
        }
    }

    /// A click moves the cursor, and a second click opens the row. With one click, the
    /// second click of a habit would act on a row of the next folder.
    pub(in crate::app) fn on_browser_mouse(&mut self, mouse: MouseEvent) {
        let (area, first) = self.view.layout.browser;
        let position = Position::new(mouse.column, mouse.row);
        // The filter is the row above the list, as in the windows of a list.
        let on_filter =
            self.modals.browser.as_ref().and_then(|browser| {
                prompt_char_at(browser.filter(), area, position, &self.view.theme)
            });
        match mouse.kind {
            MouseEventKind::Down(MouseButton::Left) if let Some(chars) = on_filter => {
                if let Some(browser) = &mut self.modals.browser {
                    browser.set_filter_cursor(chars);
                }
            }
            MouseEventKind::Down(MouseButton::Left) if area.contains(position) => {
                let index = first + usize::from(mouse.row - area.y);
                let double = self.is_double_click(mouse);
                let Some(browser) = &mut self.modals.browser else {
                    return;
                };
                browser.point_at(index);
                if double {
                    let request = browser.open(index);
                    self.on_browser_request(request);
                }
            }
            MouseEventKind::ScrollUp => self.scroll_browser(-WHEEL_ROWS),
            MouseEventKind::ScrollDown => self.scroll_browser(WHEEL_ROWS),
            _ => {}
        }
    }

    fn scroll_browser(&mut self, rows: isize) {
        if let Some(browser) = &mut self.modals.browser {
            browser.move_by(rows);
        }
    }

    pub(in crate::app) fn on_palette_mouse(&mut self, mouse: MouseEvent) {
        let place = self.view.layout.palette;
        let (area, first) = place.list();
        let position = Position::new(mouse.column, mouse.row);
        let inside = area.contains(position);
        let Some(palette) = &mut self.modals.palette else {
            return;
        };
        let on_filter = prompt_char_at(palette.input(), area, position, &self.view.theme);
        match mouse.kind {
            MouseEventKind::Down(_) if !place.window.contains(position) => {
                self.modals.palette = None;
            }
            MouseEventKind::Down(MouseButton::Left) if let Some(chars) = on_filter => {
                palette.set_input_cursor(chars);
            }
            MouseEventKind::Down(MouseButton::Left) if inside => {
                let request = palette.choose(first + usize::from(mouse.row - area.y));
                self.on_palette_request(request);
            }
            MouseEventKind::ScrollUp => palette.move_by(-1),
            MouseEventKind::ScrollDown => palette.move_by(1),
            _ => {}
        }
    }

    pub(in crate::app) fn on_history_mouse(&mut self, mouse: MouseEvent) {
        let place = self.view.layout.history;
        let (area, first) = place.list();
        let position = Position::new(mouse.column, mouse.row);
        let inside = area.contains(position);
        let Some(list) = &mut self.modals.history else {
            return;
        };
        let on_filter = prompt_char_at(list.input(), area, position, &self.view.theme);
        match mouse.kind {
            MouseEventKind::Down(_) if !place.window.contains(position) => {
                self.on_history_request(ListRequest::Cancel);
            }
            MouseEventKind::Down(MouseButton::Left) if let Some(chars) = on_filter => {
                list.set_input_cursor(chars);
            }
            MouseEventKind::Down(MouseButton::Left) if inside => {
                let index = first + usize::from(mouse.row - area.y);
                if index < list.shown().len() {
                    self.on_history_request(ListRequest::Choose(index));
                }
            }
            MouseEventKind::ScrollUp => list.move_by(-1),
            MouseEventKind::ScrollDown => list.move_by(1),
            _ => {}
        }
    }

    pub(in crate::app) fn on_runs_mouse(&mut self, mouse: MouseEvent) {
        let place = self.view.layout.runs;
        let (area, first) = place.list();
        let position = Position::new(mouse.column, mouse.row);
        let inside = area.contains(position);
        let Some(window) = &mut self.modals.runs else {
            return;
        };
        let on_filter = prompt_char_at(window.input(), area, position, &self.view.theme);
        match mouse.kind {
            MouseEventKind::Down(_) if !place.window.contains(position) => {
                self.on_runs_request(crate::runs::RunsRequest::Cancel);
            }
            MouseEventKind::Down(MouseButton::Left) if let Some(chars) = on_filter => {
                window.set_input_cursor(chars);
            }
            MouseEventKind::Down(MouseButton::Left) if inside => {
                let index = first + usize::from(mouse.row - area.y);
                if index < window.shown_len() {
                    self.on_runs_request(crate::runs::RunsRequest::Choose(index));
                }
            }
            MouseEventKind::ScrollUp => window.move_by(-1),
            MouseEventKind::ScrollDown => window.move_by(1),
            _ => {}
        }
    }

    pub(in crate::app) fn on_form_mouse(&mut self, mouse: MouseEvent) {
        if self
            .modals
            .form
            .as_ref()
            .is_some_and(|form| form.schema_list.is_some())
        {
            self.on_schema_list_mouse(mouse);
            return;
        }
        if !matches!(mouse.kind, MouseEventKind::Down(MouseButton::Left)) {
            return;
        }
        let position = Position::new(mouse.column, mouse.row);
        let layout = &self.view.layout.form;
        let inside = |(_, area): &&(_, Rect)| area.contains(position);
        let section = layout
            .sections
            .iter()
            .find(|(_, area)| area.contains(position));
        if let Some((section, _)) = section {
            let section = *section;
            if let Some(form) = &mut self.modals.form {
                form.select_section(section);
            }
            return;
        }
        let button = layout.browse.iter().find(inside);
        let Some((chosen, _)) = button.or(layout.fields.iter().find(inside)) else {
            return;
        };
        let (chosen, browse) = (*chosen, button.is_some());
        let Some(form) = &mut self.modals.form else {
            return;
        };
        form.focus_on(chosen);
        if !browse
            && form.focus == chosen
            && matches!(
                chosen.style(),
                crate::form::FieldStyle::Text | crate::form::FieldStyle::Secret
            )
        {
            // A click on a text puts the cursor under the pointer.
            self.view.layout.form.click_text(form, chosen, position);
            return;
        }
        if browse {
            self.open_form_window();
            return;
        }
        let request = form.press();
        match request {
            FormRequest::Test => self.test_form(),
            FormRequest::Save => self.save_form(),
            FormRequest::Disconnect => self.disconnect_form(),
            FormRequest::Cancel => self.modals.form = None,
            FormRequest::Browse => self.open_form_window(),
            FormRequest::None => {}
        }
    }

    /// A click adds or removes the mark of a row. The wheel moves the cursor.
    fn on_schema_list_mouse(&mut self, mouse: MouseEvent) {
        let (area, first) = self.view.layout.form.list;
        let inside = area.contains(Position::new(mouse.column, mouse.row));
        let Some(open) = self
            .modals
            .form
            .as_mut()
            .and_then(|form| form.schema_list.as_mut())
        else {
            return;
        };
        match mouse.kind {
            MouseEventKind::Down(MouseButton::Left) if inside && !open.loading => {
                open.list.toggle(first + usize::from(mouse.row - area.y));
            }
            MouseEventKind::ScrollUp => open.list.move_by(-1),
            MouseEventKind::ScrollDown => open.list.move_by(1),
            _ => {}
        }
    }

    pub(in crate::app) fn on_settings_mouse(&mut self, mouse: MouseEvent) {
        let position = Position::new(mouse.column, mouse.row);
        if matches!(
            mouse.kind,
            MouseEventKind::ScrollUp | MouseEventKind::ScrollDown
        ) {
            let settings = &self.view.layout.settings;
            let inside_commands = settings.fields.iter().any(|(field, area)| {
                *field == SettingsField::ShortcutCommands && area.contains(position)
            });
            let inside_colors = settings.fields.iter().any(|(field, area)| {
                *field == SettingsField::ThemeColors && area.contains(position)
            });
            let inside_themes = settings
                .fields
                .iter()
                .any(|(field, area)| *field == SettingsField::Themes && area.contains(position));
            if let Some(form) = &mut self.modals.settings_form {
                let delta = if mouse.kind == MouseEventKind::ScrollUp {
                    -WHEEL_ROWS
                } else {
                    WHEEL_ROWS
                };
                if inside_commands {
                    form.move_shortcut_command(delta);
                } else if inside_colors {
                    form.scroll_theme_color(delta);
                } else if inside_themes {
                    form.scroll_theme_list(delta.signum());
                }
            }
            return;
        }
        if !matches!(mouse.kind, MouseEventKind::Down(MouseButton::Left)) {
            return;
        }
        if let Some((action, _)) = self
            .view
            .layout
            .settings
            .command_rows
            .iter()
            .find(|(_, area)| area.contains(position))
        {
            if let Some(form) = &mut self.modals.settings_form {
                form.edit_shortcut(*action);
            }
            return;
        }
        if let Some((id, _)) = self
            .view
            .layout
            .settings
            .theme_rows
            .iter()
            .find(|(_, area)| area.contains(position))
        {
            if let Some(form) = &mut self.modals.settings_form {
                form.select_theme(id);
            }
            return;
        }
        if let Some((role, _)) = self
            .view
            .layout
            .settings
            .color_rows
            .iter()
            .find(|(_, area)| area.contains(position))
        {
            let role = *role;
            let cursor = click_char(&self.view.layout.settings.color_texts, &role, position);
            if let Some(form) = &mut self.modals.settings_form {
                form.focus_theme_color(role);
                if let Some(cursor) = cursor {
                    form.set_cursor(cursor);
                }
            }
            return;
        }
        let sections = &self.view.layout.settings.sections;
        if let Some(section) = sections.iter().position(|area| area.contains(position)) {
            if let Some(form) = &mut self.modals.settings_form {
                form.open_section(section);
            }
            return;
        }
        let field = self
            .view
            .layout
            .settings
            .fields
            .iter()
            .find(|(_, area)| area.contains(position));
        let Some((field, _)) = field else { return };
        let field = *field;
        let cursor = click_char(&self.view.layout.settings.texts, &field, position);
        let Some(form) = &mut self.modals.settings_form else {
            return;
        };
        form.focus_on(field);
        if let Some(cursor) = cursor
            && form.focus == field
        {
            form.set_cursor(cursor);
        }
        let request = form.press();
        match request {
            SettingsRequest::AiTest => self.test_ai_connection(),
            SettingsRequest::Save => self.save_settings(),
            SettingsRequest::Cancel => self.close_settings(),
            SettingsRequest::None => {}
        }
    }
}
