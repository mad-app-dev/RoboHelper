//! The editor of one set of buttons.

use ai_bridge::ReasoningLevel;
use egui::{
    Align, Align2, CentralPanel, Frame, Key, Layout, Modal, RichText, ScrollArea, Sense, Stroke,
    TextEdit, TextStyle, Ui, Vec2,
};
use robo_core::buttons::{ActionButton, ButtonKind};
use robo_core::icons;

use super::{widgets, Command, Shared};
use crate::theme::{self, palette};

pub const WIDTH: f32 = 510.0;
const MARGIN: i8 = 12;
const PROMPT_HEIGHT: f32 = 164.0;
const PICKER_ROW: f32 = 28.0;

enum Dialog {
    Delete(usize),
    Warning(&'static str),
    Icons { query: String, chosen: String },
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
        let frame = Frame::central_panel(ui.style()).inner_margin(MARGIN);
        let size = CentralPanel::default()
            .frame(frame)
            .show(ui, |ui| {
                let used = ui
                    .vertical(|ui| self.form_ui(ui, shared, out))
                    .response
                    .rect;
                Vec2::new(WIDTH, used.height() + f32::from(MARGIN) * 2.0)
            })
            .inner;
        self.show_dialog(ui, shared, out);
        size
    }

    fn chooser_name(&self, index: usize) -> String {
        format!("{}: {}", index + 1, self.buttons[index].name)
    }

    fn toolbar(&mut self, ui: &mut Ui, shared: &Shared, out: &mut Vec<Command>) {
        let tr = |key: &str| shared.tr(key);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            let mut chosen = self.selected;
            let width = ui.available_width() - (widgets::ICON_BUTTON + 2.0) * 4.0 - 4.0;
            let selected = chosen.map_or_else(|| tr("buttons.new"), |i| self.chooser_name(i));
            widgets::combo(ui, "button", selected, width, |ui| {
                for index in 0..self.buttons.len() {
                    let name = self.chooser_name(index);
                    if widgets::item(ui, chosen == Some(index), &name).clicked() {
                        chosen = Some(index);
                    }
                }
            });
            if chosen != self.selected {
                if let Some(index) = chosen {
                    self.saved = false;
                    self.select(index);
                }
            }
            ui.add_space(4.0);
            let tool = |ui: &mut Ui, icon: &str, hint: String| {
                widgets::tool_button(ui, true, icon, hint).clicked()
            };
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
    }

    fn form_ui(&mut self, ui: &mut Ui, shared: &Shared, out: &mut Vec<Command>) {
        let tr = |key: &str| shared.tr(key);
        ui.set_width(WIDTH - f32::from(MARGIN) * 2.0);
        self.toolbar(ui, shared, out);

        let labels = ["buttons.name", "buttons.prompt", "buttons.icon"].map(tr);
        let width = widgets::label_width(ui, &labels);
        let [name_label, prompt_label, icon_label] = labels;
        widgets::row(ui, width, &name_label, |ui| {
            let field = ui.available_width();
            ui.add(widgets::field(&mut self.form.name).desired_width(field));
        });
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(
                Vec2::new(width + 4.0, PROMPT_HEIGHT),
                Layout::top_down(Align::Min),
                |ui| {
                    ui.set_min_width(width + 4.0);
                    ui.label(prompt_label);
                },
            );
            let p = palette(ui.ctx());
            Frame::new()
                .fill(p.field)
                .stroke(Stroke::new(1.0, p.border))
                .corner_radius(3)
                .inner_margin(4)
                .show(ui, |ui| {
                    let field = ui.available_width();
                    ScrollArea::vertical()
                        .id_salt("prompt")
                        .max_height(PROMPT_HEIGHT)
                        .min_scrolled_height(PROMPT_HEIGHT)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.add(
                                TextEdit::multiline(&mut self.form.prompt)
                                    .frame(Frame::NONE)
                                    .desired_width(field)
                                    .min_size(Vec2::new(field, PROMPT_HEIGHT)),
                            );
                        });
                });
        });
        widgets::row(ui, width, &icon_label, |ui| {
            let field = ui.available_width();
            let content = (
                theme::icon(&self.form.icon, 18.0),
                icons::display_name(&self.form.icon),
            );
            if widgets::wide_button(ui, field, content)
                .on_hover_text(tr("buttons.icon.choose"))
                .clicked()
            {
                self.dialog = Some(Dialog::Icons {
                    query: String::new(),
                    chosen: self.form.icon.clone(),
                });
            }
        });
        widgets::checkbox(ui, &mut self.form.ask_extra_text, tr("buttons.addText"));
        widgets::group(ui, tr("buttons.reasoning"), |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 14.0;
                for level in ReasoningLevel::ALL {
                    let key = match level {
                        ReasoningLevel::None => "buttons.reasoning.none",
                        ReasoningLevel::Low => "buttons.reasoning.low",
                        ReasoningLevel::Medium => "buttons.reasoning.medium",
                        ReasoningLevel::High => "buttons.reasoning.high",
                    };
                    widgets::radio(ui, &mut self.form.reasoning_level, level, tr(key))
                        .on_hover_text(tr("buttons.reasoning.hint"));
                }
            });
        });
        if self.changed() {
            self.saved = false;
        }
        ui.allocate_ui_with_layout(
            Vec2::new(ui.available_width(), theme::CONTROL_HEIGHT),
            Layout::right_to_left(Align::Center),
            |ui| {
                if widgets::default_button(ui, self.can_save(), tr("common.save")).clicked() {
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
                ui.label(theme::bold(tr("buttons.title")));
                ui.label(tr(key));
                if widgets::default_button(ui, true, tr("common.ok")).clicked()
                    || ui.input(|i| i.key_pressed(Key::Escape) || i.key_pressed(Key::Enter))
                {
                    open = false;
                }
            }
            Dialog::Delete(index) => {
                ui.set_width(300.0);
                ui.label(theme::bold(tr("buttons.deleteConfirm.title")));
                let name = self.buttons.get(*index).map_or("", |b| &b.name);
                ui.label(shared.i18n.format("buttons.deleteConfirm", &[name]));
                ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                    if widgets::button(ui, tr("common.no")).clicked()
                        || ui.input(|i| i.key_pressed(Key::Escape))
                    {
                        open = false;
                    } else if widgets::default_button(ui, true, tr("common.yes")).clicked()
                        || ui.input(|i| i.key_pressed(Key::Enter))
                    {
                        delete = Some(*index);
                        open = false;
                    }
                });
            }
            Dialog::Icons { query, chosen } => {
                ui.set_width(340.0);
                ui.label(theme::bold(tr("icons.title")));
                ui.horizontal(|ui| {
                    ui.label(tr("icons.search"));
                    let field = ui.available_width();
                    ui.add(widgets::field(query).desired_width(field))
                        .request_focus();
                });
                let mut accept = icon_list(ui, query, chosen);
                accept |= ui.input(|i| i.key_pressed(Key::Enter));
                ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                    if widgets::button(ui, tr("common.cancel")).clicked()
                        || ui.input(|i| i.key_pressed(Key::Escape))
                    {
                        open = false;
                    }
                    accept |= widgets::default_button(ui, true, tr("common.ok")).clicked();
                });
                if accept && open {
                    self.form.icon.clone_from(chosen);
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

/// The icons whose names match, one to a line; `true` when one was double clicked.
fn icon_list(ui: &mut Ui, query: &str, chosen: &mut String) -> bool {
    let p = palette(ui.ctx());
    let font = TextStyle::Body.resolve(ui.style());
    let found: Vec<&str> = icons::search(query).collect();
    let mut confirmed = false;
    Frame::new()
        .fill(p.field)
        .stroke(Stroke::new(1.0, p.border))
        .inner_margin(1)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ScrollArea::vertical()
                .max_height(270.0)
                .min_scrolled_height(270.0)
                .auto_shrink([false, false])
                .show_rows(ui, PICKER_ROW, found.len(), |ui, visible| {
                    for name in &found[visible] {
                        let size = Vec2::new(ui.available_width(), PICKER_ROW);
                        let (rect, response) = ui.allocate_exact_size(size, Sense::click());
                        let marked = chosen == name;
                        if marked {
                            ui.painter().rect_filled(rect, 0.0, p.accent);
                        }
                        let colour = if marked { p.selection_text } else { p.text };
                        ui.painter().text(
                            rect.left_center() + egui::vec2(16.0, 0.0),
                            Align2::CENTER_CENTER,
                            icons::glyph(name),
                            egui::FontId::new(18.0, theme::icon_family()),
                            colour,
                        );
                        ui.painter().text(
                            rect.left_center() + egui::vec2(34.0, 0.0),
                            Align2::LEFT_CENTER,
                            icons::display_name(name),
                            font.clone(),
                            colour,
                        );
                        if response.clicked() {
                            *chosen = (*name).into();
                        }
                        confirmed |= response.double_clicked();
                    }
                });
        });
    confirmed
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
