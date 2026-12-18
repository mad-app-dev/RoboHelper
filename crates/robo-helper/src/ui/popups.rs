//! The small windows of a request: the buttons, the extra text field, the progress,
//! notifications and errors. Each returns the size its content wants.

use egui::{Align, Button, CentralPanel, Frame, Key, Layout, RichText, Stroke, Ui, Vec2};
use robo_core::buttons::ActionButton;
use robo_core::settings::MiniButtonStyle;

use super::{Command, Shared};
use crate::theme;

const MARGIN: i8 = 8;
const ICON_BUTTON: f32 = 44.0;
const COLUMNS: usize = 4;
const EXTRA_TEXT_LIMIT: usize = 500;

/// Draws the content in a padded panel and measures it.
fn panel(ui: &mut Ui, add: impl FnOnce(&mut Ui)) -> Vec2 {
    let frame = Frame::central_panel(ui.style()).inner_margin(MARGIN);
    CentralPanel::default()
        .frame(frame)
        .show(ui, |ui| {
            let size = ui.vertical(add).response.rect.size();
            size + Vec2::splat(f32::from(MARGIN) * 2.0)
        })
        .inner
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
        let outline = Stroke::new(1.0, shared.look.accent());
        let size = panel(ui, |ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(4.0);
            if style.is_list() {
                self.list(ui, style, outline, out);
            } else {
                self.grid(ui, shared, outline, out);
            }
        });
        // A frame around the whole window, which has no title bar.
        let rect = ui.ctx().content_rect();
        ui.painter()
            .rect_stroke(rect, 0.0, outline, egui::StrokeKind::Inside);
        size
    }

    fn grid(&self, ui: &mut Ui, shared: &Shared, outline: Stroke, out: &mut Vec<Command>) {
        for (row, buttons) in self.buttons.chunks(COLUMNS).enumerate() {
            ui.horizontal(|ui| {
                for (column, button) in buttons.iter().enumerate() {
                    let widget = Button::new(theme::icon(&button.icon, 24.0))
                        .stroke(outline)
                        .min_size(Vec2::splat(ICON_BUTTON));
                    let mut response = ui.add(widget);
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

    fn list(&self, ui: &mut Ui, style: MiniButtonStyle, outline: Stroke, out: &mut Vec<Command>) {
        let font = egui::TextStyle::Button.resolve(ui.style());
        let widest = self
            .buttons
            .iter()
            .map(|button| {
                ui.painter()
                    .layout_no_wrap(button.name.clone(), font.clone(), ui.visuals().text_color())
                    .size()
                    .x
            })
            .fold(0.0, f32::max);
        let icon_space = if style.shows_icon() { 28.0 } else { 0.0 };
        let width = (widest + icon_space + 24.0).max(120.0);
        for (index, button) in self.buttons.iter().enumerate() {
            let mut text = egui::text::LayoutJob::default();
            if style.shows_icon() {
                theme::icon(&button.icon, 18.0).append_to(
                    &mut text,
                    ui.style(),
                    egui::FontSelection::Default,
                    Align::Center,
                );
                RichText::new(format!("  {}", button.name)).append_to(
                    &mut text,
                    ui.style(),
                    egui::FontSelection::Default,
                    Align::Center,
                );
            } else {
                RichText::new(&button.name).append_to(
                    &mut text,
                    ui.style(),
                    egui::FontSelection::Default,
                    Align::Center,
                );
            }
            let response = ui
                .allocate_ui_with_layout(
                    Vec2::new(width, 32.0),
                    Layout::left_to_right(Align::Center).with_main_justify(true),
                    |ui| {
                        ui.add(
                            Button::new(text)
                                .stroke(outline)
                                .min_size(Vec2::new(width, 32.0)),
                        )
                    },
                )
                .inner;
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
        panel(ui, |ui| {
            let mut send = false;
            ui.horizontal(|ui| {
                let field = ui.add(
                    egui::TextEdit::singleline(&mut self.text)
                        .char_limit(EXTRA_TEXT_LIMIT)
                        .font(egui::FontId::proportional(15.5))
                        .desired_width(420.0),
                );
                // Enter takes the focus away from a single line field.
                send |= field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                if !field.has_focus() && !send {
                    field.request_focus();
                }
                let button = Button::new(theme::icon("mdi2s-send", 20.0));
                send |= ui
                    .add(button)
                    .on_hover_text(shared.tr("addText.send"))
                    .clicked();
            });
            if send {
                out.push(Command::SendExtra(std::mem::take(&mut self.text)));
            }
        })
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
        panel(ui, |ui| {
            ui.set_width(280.0);
            ui.label(shared.tr(if self.thinking {
                "loading.thinking"
            } else {
                "loading.text"
            }));
            indeterminate_bar(ui, Vec2::new(280.0, 6.0), shared);
            ui.with_layout(Layout::top_down(Align::Max), |ui| {
                if ui.button(shared.tr("common.close")).clicked() {
                    out.push(Command::Close);
                }
            });
        })
    }
}

fn indeterminate_bar(ui: &mut Ui, size: Vec2, shared: &Shared) {
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let time = ui.input(|i| i.time) as f32;
    let span = rect.width() * 0.3;
    let left = rect.left() + (time * 0.8).fract() * (rect.width() + span) - span;
    let block = egui::Rect::from_x_y_ranges(left..=left + span, rect.y_range()).intersect(rect);
    ui.painter()
        .rect_filled(rect, 3.0, ui.visuals().widgets.inactive.bg_fill);
    ui.painter().rect_filled(block, 3.0, shared.look.accent());
    ui.ctx()
        .request_repaint_after(std::time::Duration::from_millis(33));
}

/// A passing message in the corner of the screen.
pub struct Notification {
    pub text: String,
}

impl Notification {
    pub fn ui(&self, ui: &mut Ui, shared: &Shared, out: &mut Vec<Command>) -> Vec2 {
        let size = panel(ui, |ui| {
            ui.set_max_width(300.0);
            ui.label(RichText::new(shared.tr("app.name")).strong());
            ui.add(egui::Label::new(&self.text).wrap().selectable(false));
        });
        let rect = ui.ctx().content_rect();
        ui.painter().rect_stroke(
            rect,
            0.0,
            Stroke::new(1.0, shared.look.accent()),
            egui::StrokeKind::Inside,
        );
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
        panel(ui, |ui| {
            ui.set_width(360.0);
            ui.add_space(4.0);
            ui.add(egui::Label::new(&self.text).wrap());
            ui.add_space(8.0);
            ui.with_layout(Layout::top_down(Align::Max), |ui| {
                if ui.button(shared.tr("common.ok")).clicked() {
                    out.push(Command::Close);
                }
            });
        })
    }
}
