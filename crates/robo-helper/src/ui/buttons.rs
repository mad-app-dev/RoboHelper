//! The editor of one set of buttons.

use ai_bridge::ReasoningLevel;
use egui::{
    Align, Button, CentralPanel, Key, Layout, Modal, RichText, ScrollArea, TextEdit, Ui, Vec2,
};
use robo_core::buttons::{ActionButton, ButtonKind};
use robo_core::icons;

use super::{Command, Shared};
use crate::theme;

const FIELD_WIDTH: f32 = 380.0;
const PICKER_COLUMNS: usize = 10;
const PICKER_CELL: f32 = 36.0;

enum Dialog {
    Delete(usize),
    Warning(&'static str),
    Icons { query: String },
}

pub struct ButtonsView {
    pub kind: ButtonKind,
    buttons: Vec<ActionButton>,
    /// `None` while a new button is being filled in.
    selected: Option<usize>,
    form: ActionButton,
    /// The form as it was loaded, for telling whether it changed.
    loaded: ActionButton,
    saved: bool,
    dialog: Option<Dialog>,
}

impl ButtonsView {
    pub fn new(kind: ButtonKind, buttons: Vec<ActionButton>) -> Self {
        let mut view = Self {
            kind,
            buttons,
            selected: None,
            form: ActionButton::new(),
            loaded: ActionButton::new(),
            saved: false,
            dialog: None,
        };
        view.select(0);
        view
    }

    fn select(&mut self, index: usize) {
        let index = index.min(self.buttons.len().saturating_sub(1));
        let Some(button) = self.buttons.get(index) else {
            self.start_new();
            return;
        };
        let mut form = button.clone();
        if !icons::exists(&form.icon) {
            form.icon = icons::FALLBACK.into();
        }
        self.selected = Some(index);
        self.loaded = form.clone();
        self.form = form;
    }

    fn start_new(&mut self) {
        self.selected = None;
        self.form = ActionButton::new();
        self.loaded = ActionButton::new();
        self.saved = false;
    }

    fn changed(&self) -> bool {
        self.form != self.loaded
    }

    fn can_save(&self) -> bool {
        !self.form.name.trim().is_empty()
            && !self.form.prompt.trim().is_empty()
            && (self.selected.is_none() || self.changed())
    }

    fn commit(&mut self, select: usize, out: &mut Vec<Command>) {
        out.push(Command::SaveButtons(self.kind, self.buttons.clone()));
        self.select(select);
        self.saved = true;
    }

    fn save(&mut self, out: &mut Vec<Command>) {
        let mut button = self.form.clone();
        button.name = button.name.trim().into();
        button.prompt = button.prompt.trim().into();
        if button.name.is_empty() {
            self.dialog = Some(Dialog::Warning("buttons.nameRequired"));
            return;
        }
        if button.prompt.is_empty() {
            self.dialog = Some(Dialog::Warning("buttons.promptRequired"));
            return;
        }
        let index = match self.selected {
            Some(index) => {
                self.buttons[index] = button;
                index
            }
            None => {
                self.buttons.push(button);
                self.buttons.len() - 1
            }
        };
        self.commit(index, out);
    }

    fn move_by(&mut self, offset: isize, out: &mut Vec<Command>) {
        let Some(from) = self.selected else {
            return;
        };
        let Some(to) = from
            .checked_add_signed(offset)
            .filter(|&to| to < self.buttons.len())
        else {
            return;
        };
        let moved = self.buttons.remove(from);
        self.buttons.insert(to, moved);
        self.commit(to, out);
    }

    fn ask_to_delete(&mut self) {
        match self.selected {
            None => self.select(0),
            Some(_) if self.buttons.len() <= 1 => {
                self.dialog = Some(Dialog::Warning("buttons.lastOne"));
            }
            Some(index) => self.dialog = Some(Dialog::Delete(index)),
        }
    }

    fn delete(&mut self, index: usize, out: &mut Vec<Command>) {
        if index < self.buttons.len() && self.buttons.len() > 1 {
            self.buttons.remove(index);
            self.commit(index.saturating_sub(1), out);
        }
    }

    /// Returns the size of the content.
    pub fn ui(&mut self, ui: &mut Ui, shared: &Shared, out: &mut Vec<Command>) -> Vec2 {
        if self.dialog.is_none() && ui.input(|i| i.key_pressed(Key::Escape)) {
            out.push(Command::Close);
        }
        let size = CentralPanel::default()
            .show(ui, |ui| {
                let used = ui
                    .vertical(|ui| self.form_ui(ui, shared, out))
                    .response
                    .rect;
                used.size() + Vec2::splat(16.0)
            })
            .inner;
        self.show_dialog(ui, shared, out);
        size
    }

    fn chooser_name(&self, index: usize) -> String {
        format!("{}: {}", index + 1, self.buttons[index].name)
    }

    fn form_ui(&mut self, ui: &mut Ui, shared: &Shared, out: &mut Vec<Command>) {
        let tr = |key: &str| shared.tr(key);
        let tool = |ui: &mut Ui, icon: &str, hint: String| {
            ui.add(Button::new(theme::icon(icon, 16.0)).min_size(Vec2::splat(28.0)))
                .on_hover_text(hint)
                .clicked()
        };
        ui.horizontal(|ui| {
            let mut chosen = self.selected;
            egui::ComboBox::from_id_salt("button")
                .width(FIELD_WIDTH - 40.0)
                .truncate()
                .selected_text(chosen.map_or_else(|| tr("buttons.new"), |i| self.chooser_name(i)))
                .show_ui(ui, |ui| {
                    for index in 0..self.buttons.len() {
                        ui.selectable_value(&mut chosen, Some(index), self.chooser_name(index));
                    }
                });
            if chosen != self.selected {
                if let Some(index) = chosen {
                    self.saved = false;
                    self.select(index);
                }
            }
            if tool(ui, "mdi2d-delete", tr("buttons.delete")) {
                self.ask_to_delete();
            }
            if tool(ui, "mdi2a-arrow-up", tr("buttons.up")) {
                self.move_by(-1, out);
            }
            if tool(ui, "mdi2a-arrow-down", tr("buttons.down")) {
                self.move_by(1, out);
            }
            if tool(ui, "mdi2p-plus", tr("buttons.add")) {
                self.start_new();
            }
        });
        ui.add_space(6.0);

        egui::Grid::new("button-form")
            .num_columns(2)
            .show(ui, |ui| {
                ui.label(tr("buttons.name"));
                ui.add(TextEdit::singleline(&mut self.form.name).desired_width(FIELD_WIDTH));
                ui.end_row();

                ui.label(tr("buttons.prompt"));
                ScrollArea::vertical()
                    .id_salt("prompt")
                    .max_height(170.0)
                    .min_scrolled_height(170.0)
                    .show(ui, |ui| {
                        ui.add(
                            TextEdit::multiline(&mut self.form.prompt)
                                .desired_width(FIELD_WIDTH)
                                .desired_rows(10),
                        );
                    });
                ui.end_row();

                ui.label(tr("buttons.icon"));
                ui.horizontal(|ui| {
                    let button = Button::new(theme::icon(&self.form.icon, 24.0));
                    if ui
                        .add(button)
                        .on_hover_text(tr("buttons.icon.choose"))
                        .clicked()
                    {
                        self.dialog = Some(Dialog::Icons {
                            query: String::new(),
                        });
                    }
                    ui.label(icons::display_name(&self.form.icon));
                });
                ui.end_row();
            });
        ui.checkbox(&mut self.form.ask_extra_text, tr("buttons.addText"));
        ui.add_space(8.0);
        ui.label(tr("buttons.reasoning"))
            .on_hover_text(tr("buttons.reasoning.hint"));
        ui.horizontal(|ui| {
            for level in ReasoningLevel::ALL {
                let key = match level {
                    ReasoningLevel::None => "buttons.reasoning.none",
                    ReasoningLevel::Low => "buttons.reasoning.low",
                    ReasoningLevel::Medium => "buttons.reasoning.medium",
                    ReasoningLevel::High => "buttons.reasoning.high",
                };
                ui.radio_value(&mut self.form.reasoning_level, level, tr(key));
            }
        });
        if self.changed() {
            self.saved = false;
        }
        ui.add_space(6.0);
        ui.allocate_ui_with_layout(
            Vec2::new(ui.min_rect().width(), 28.0),
            Layout::right_to_left(Align::Center),
            |ui| {
                let save = ui.add_enabled(self.can_save(), Button::new(tr("common.save")));
                if save.clicked() {
                    self.save(out);
                }
                if self.saved {
                    ui.label(RichText::new(tr("buttons.saved")).weak());
                }
            },
        );
    }

    fn show_dialog(&mut self, ui: &mut Ui, shared: &Shared, out: &mut Vec<Command>) {
        let tr = |key: &str| shared.tr(key);
        let Some(mut dialog) = self.dialog.take() else {
            return;
        };
        let mut open = true;
        let mut delete = None;
        Modal::new(egui::Id::unique("dialog")).show(ui.ctx(), |ui| match &mut dialog {
            Dialog::Warning(key) => {
                ui.set_width(300.0);
                ui.label(RichText::new(tr("buttons.title")).strong());
                ui.label(tr(key));
                if ui.button(tr("common.ok")).clicked()
                    || ui.input(|i| i.key_pressed(Key::Escape) || i.key_pressed(Key::Enter))
                {
                    open = false;
                }
            }
            Dialog::Delete(index) => {
                ui.set_width(300.0);
                ui.label(RichText::new(tr("buttons.deleteConfirm.title")).strong());
                let name = self.buttons.get(*index).map_or("", |b| &b.name);
                ui.label(shared.i18n.format("buttons.deleteConfirm", &[name]));
                ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                    if ui.button(tr("common.no")).clicked()
                        || ui.input(|i| i.key_pressed(Key::Escape))
                    {
                        open = false;
                    } else if ui.button(tr("common.yes")).clicked()
                        || ui.input(|i| i.key_pressed(Key::Enter))
                    {
                        delete = Some(*index);
                        open = false;
                    }
                });
            }
            Dialog::Icons { query } => {
                ui.set_width(PICKER_COLUMNS as f32 * (PICKER_CELL + 4.0) + 20.0);
                ui.label(RichText::new(tr("icons.title")).strong());
                ui.horizontal(|ui| {
                    ui.label(tr("icons.search"));
                    ui.text_edit_singleline(query).request_focus();
                });
                let found: Vec<&str> = icons::search(query).collect();
                let rows = found.len().div_ceil(PICKER_COLUMNS);
                ScrollArea::vertical()
                    .max_height(300.0)
                    .min_scrolled_height(300.0)
                    .auto_shrink([false, false])
                    .show_rows(ui, PICKER_CELL, rows, |ui, visible| {
                        for row in visible {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;
                                ui.spacing_mut().button_padding = Vec2::ZERO;
                                let start = row * PICKER_COLUMNS;
                                for name in found.iter().skip(start).take(PICKER_COLUMNS) {
                                    let cell = Button::new(theme::icon(name, 22.0))
                                        .min_size(Vec2::splat(PICKER_CELL));
                                    if ui
                                        .add(cell)
                                        .on_hover_text(icons::display_name(name))
                                        .clicked()
                                    {
                                        self.form.icon = (*name).into();
                                        open = false;
                                    }
                                }
                            });
                        }
                    });
                if ui.button(tr("common.cancel")).clicked()
                    || ui.input(|i| i.key_pressed(Key::Escape))
                {
                    open = false;
                }
            }
        });
        if let Some(index) = delete {
            self.delete(index, out);
        }
        if open {
            self.dialog = Some(dialog);
        }
    }
}

#[cfg(test)]
mod tests {
    use robo_core::i18n::{I18n, Language};

    use super::*;

    fn view() -> ButtonsView {
        let i18n = I18n::new(Language::English);
        ButtonsView::new(ButtonKind::Image, ButtonKind::Image.defaults(&i18n))
    }

    fn names(view: &ButtonsView) -> Vec<&str> {
        view.buttons.iter().map(|b| b.name.as_str()).collect()
    }

    #[test]
    fn saves_an_edit_and_keeps_the_preset_key() {
        let mut view = view();
        assert!(!view.can_save());
        view.form.name = " Mine ".into();
        assert!(view.can_save());
        let mut out = Vec::new();
        view.save(&mut out);
        assert_eq!(view.buttons[0].name, "Mine");
        assert!(view.buttons[0].preset_key.is_some());
        assert_eq!(out.len(), 1);
        assert!(!view.can_save());
    }

    #[test]
    fn adds_moves_and_deletes() {
        let mut view = view();
        let mut out = Vec::new();
        view.start_new();
        assert!(!view.can_save());
        view.form.name = "New".into();
        view.form.prompt = "p".into();
        view.save(&mut out);
        assert_eq!(view.selected, Some(4));
        view.move_by(1, &mut out);
        assert_eq!(out.len(), 1, "cannot move past the end");
        view.move_by(-1, &mut out);
        assert_eq!(names(&view)[3], "New");
        view.delete(3, &mut out);
        assert_eq!(view.buttons.len(), 4);
        assert_eq!(view.selected, Some(2));
    }

    #[test]
    fn the_last_button_stays() {
        let mut view = view();
        view.buttons.truncate(1);
        view.select(0);
        view.ask_to_delete();
        assert!(matches!(view.dialog, Some(Dialog::Warning(_))));
    }
}
