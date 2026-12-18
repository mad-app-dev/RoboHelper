//! The small windows of a request: the buttons, the extra text field, the progress,
//! notifications and errors. Each returns the size its content wants.

use egui::{Align, CentralPanel, CornerRadius, Frame, Key, Layout, Stroke, Ui, Vec2};
use robo_core::buttons::ActionButton;
use robo_core::settings::MiniButtonStyle;

use super::{widgets, Command, Shared};
use crate::theme::{self, palette};

const PADDING: i8 = 11;
const COLUMNS: usize = 4;
const GAP: f32 = 4.0;
const EXTRA_TEXT_LIMIT: usize = 500;
/// Windows rounds the corners of a window by this much; elsewhere they stay square.
const CORNER: u8 = if cfg!(windows) { 8 } else { 0 };

/// Draws the content in a padded panel and measures it.
fn panel(ui: &mut Ui, padding: i8, add: impl FnOnce(&mut Ui)) -> Vec2 {
    let frame = Frame::central_panel(ui.style()).inner_margin(padding);
    CentralPanel::default()
        .frame(frame)
        .show(ui, |ui| {
            let size = ui.vertical(add).response.rect.size();
            size + Vec2::splat(f32::from(padding) * 2.0)
        })
        .inner
}

/// The line around a window that has no title bar.
pub fn outline(ui: &Ui) {
    let border = palette(ui.ctx()).border;
    ui.painter().rect_stroke(
        ui.ctx().content_rect(),
        CornerRadius::same(CORNER),
        Stroke::new(1.0, border),
        egui::StrokeKind::Inside,
    );
}

/// Lets a window without a title bar be moved by its empty parts. Called before the
/// content, which then takes the pointer first.
pub fn drag_area(ui: &Ui, rect: egui::Rect, out: &mut Vec<Command>) {
    let response = ui.interact(rect, egui::Id::unique("drag"), egui::Sense::drag());
    if response.drag_started_by(egui::PointerButton::Primary) {
        out.push(Command::Drag);
    }
}

pub struct Mini {
    pub buttons: Vec<ActionButton>,
}

impl Mini {
    pub fn ui(&self, ui: &mut Ui, shared: &Shared, out: &mut Vec<Command>) -> Vec2 {
        if ui.input(|i| i.key_pressed(Key::Escape)) {
            out.push(Command::Close);
        }
        let style = shared.settings.mini_button_style();
        let size = panel(ui, 5, |ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(GAP);
            if style.is_list() {
                self.list(ui, shared, style, out);
            } else {
                self.grid(ui, shared, out);
            }
        });
        outline(ui);
        size
    }

    fn grid(&self, ui: &mut Ui, shared: &Shared, out: &mut Vec<Command>) {
        for (row, buttons) in self.buttons.chunks(COLUMNS).enumerate() {
            ui.horizontal(|ui| {
                for (column, button) in buttons.iter().enumerate() {
                    let mut response = widgets::icon_button(ui, &button.icon, 20.0);
                    if shared.settings.show_tooltips {
                        response = response.on_hover_text(&button.name);
                    }
                    if response.clicked() {
                        out.push(Command::Choose(row * COLUMNS + column));
                    }
                }
            });
        }
    }

    fn list(&self, ui: &mut Ui, shared: &Shared, style: MiniButtonStyle, out: &mut Vec<Command>) {
        let names: Vec<String> = self.buttons.iter().map(|b| b.name.clone()).collect();
        let icon_space = if style.shows_icon() { 24.0 } else { 0.0 };
        let width = widgets::label_width(ui, &names) + icon_space + 28.0;
        let accent = shared.look.accent();
        for (index, button) in self.buttons.iter().enumerate() {
            let response = if style.shows_icon() {
                let icon = theme::icon(&button.icon, 16.0).color(accent);
                widgets::wide_button(ui, width, (icon, button.name.clone()))
            } else {
                widgets::wide_button(ui, width, button.name.clone())
            };
            if response.clicked() {
                out.push(Command::Choose(index));
            }
        }
    }
}

pub struct AddText {
    pub text: String,
}

impl AddText {
    pub fn ui(&mut self, ui: &mut Ui, shared: &Shared, out: &mut Vec<Command>) -> Vec2 {
        if ui.input(|i| i.key_pressed(Key::Escape)) {
            out.push(Command::Close);
        }
        drag_area(ui, ui.ctx().content_rect(), out);
        let size = panel(ui, PADDING, |ui| {
            let mut send = false;
            ui.horizontal(|ui| {
                let close = shared.tr("common.close");
                if widgets::tool_button(ui, true, "mdi2c-close", close).clicked() {
                    out.push(Command::Close);
                }
                let field = ui.add(
                    widgets::field(&mut self.text)
                        .char_limit(EXTRA_TEXT_LIMIT)
                        .desired_width(420.0)
                        .min_size(Vec2::new(0.0, 28.0)),
                );
                // Enter takes the focus away from a single line field.
                send |= field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                if !field.has_focus() && !send {
                    field.request_focus();
                }
                let hint = shared.tr("addText.send");
                send |= widgets::tool_button(ui, true, "mdi2s-send", hint).clicked();
            });
            if send {
                out.push(Command::SendExtra(std::mem::take(&mut self.text)));
            }
        });
        outline(ui);
        size
    }
}

#[derive(Default)]
pub struct Loading {
    pub thinking: bool,
}

impl Loading {
    pub fn ui(&self, ui: &mut Ui, shared: &Shared, out: &mut Vec<Command>) -> Vec2 {
        if ui.input(|i| i.key_pressed(Key::Escape)) {
            out.push(Command::Close);
        }
        drag_area(ui, ui.ctx().content_rect(), out);
        let size = panel(ui, PADDING, |ui| {
            ui.set_width(280.0);
            ui.horizontal(|ui| {
                ui.label(shared.tr(if self.thinking {
                    "loading.thinking"
                } else {
                    "loading.text"
                }));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let close = shared.tr("common.close");
                    if widgets::tool_button(ui, true, "mdi2c-close", close).clicked() {
                        out.push(Command::Close);
                    }
                });
            });
            indeterminate_bar(ui, Vec2::new(280.0, 4.0));
        });
        outline(ui);
        size
    }
}

fn indeterminate_bar(ui: &mut Ui, size: Vec2) {
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let time = ui.input(|i| i.time) as f32;
    let span = rect.width() * 0.3;
    let left = rect.left() + (time * 0.8).fract() * (rect.width() + span) - span;
    let block = egui::Rect::from_x_y_ranges(left..=left + span, rect.y_range()).intersect(rect);
    let p = palette(ui.ctx());
    ui.painter().rect_filled(rect, 2.0, p.track);
    ui.painter().rect_filled(block, 2.0, p.accent);
    ui.ctx()
        .request_repaint_after(std::time::Duration::from_millis(33));
}

/// A passing message in the corner of the screen.
pub struct Notification {
    pub text: String,
}

impl Notification {
    pub fn ui(&self, ui: &mut Ui, shared: &Shared, out: &mut Vec<Command>) -> Vec2 {
        let size = panel(ui, 12, |ui| {
            ui.set_width(400.0);
            ui.horizontal(|ui| {
                ui.label(theme::icon("mdi2r-robot", 24.0).color(shared.look.accent()));
                ui.label(theme::bold(shared.tr("app.name")));
            });
            ui.add(egui::Label::new(&self.text).wrap());
        });
        outline(ui);
        if ui.input(|i| i.pointer.any_click()) {
            out.push(Command::Close);
        }
        size
    }
}

/// An error that has to be read.
pub struct Message {
    pub text: String,
}

impl Message {
    pub fn ui(&self, ui: &mut Ui, shared: &Shared, out: &mut Vec<Command>) -> Vec2 {
        if ui.input(|i| i.key_pressed(Key::Escape) || i.key_pressed(Key::Enter)) {
            out.push(Command::Close);
        }
        panel(ui, PADDING, |ui| {
            ui.set_width(360.0);
            ui.add_space(4.0);
            ui.add(egui::Label::new(&self.text).wrap());
            ui.add_space(8.0);
            ui.with_layout(Layout::top_down(Align::Max), |ui| {
                if widgets::default_button(ui, true, shared.tr("common.ok")).clicked() {
                    out.push(Command::Close);
                }
            });
        })
    }
}
