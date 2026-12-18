//! The answer, rendered as Markdown while it arrives.

use egui::{Align, CentralPanel, Frame, Key, Layout, Margin, Panel, ScrollArea, Ui, Vec2};
use egui_commonmark::{CommonMarkCache, CommonMarkViewer};

use super::popups::{drag_area, outline};
use super::{widgets, Command, Shared};

pub const WIDTH: f32 = 642.0;
pub const MIN_HEIGHT: f32 = 80.0;
const MARGIN: i8 = 11;
/// The text stands further in than the buttons.
const TEXT_MARGIN: i8 = 16;
/// The strip with the buttons, by which the window is also moved.
const BAR_HEIGHT: f32 = 52.0;

#[derive(Default)]
pub struct Response {
    pub answer: String,
    /// The selection the answer was made from can be replaced or dropped.
    pub has_source: bool,
    cache: CommonMarkCache,
    /// Where the context menu is open.
    menu: Option<egui::Pos2>,
    /// The menu asked for the selection to be copied on the next frame.
    pub copy_selection: bool,
}

impl Response {
    pub fn new(answer: String, has_source: bool) -> Self {
        Self {
            answer,
            has_source,
            ..Self::default()
        }
    }

    /// Returns the height the whole answer would take.
    pub fn ui(&mut self, ui: &mut Ui, shared: &Shared, out: &mut Vec<Command>) -> f32 {
        if ui.input(|i| i.key_pressed(Key::Escape)) {
            out.push(Command::Close);
        }
        let screen = ui.ctx().content_rect();
        let bar = egui::Rect::from_min_size(screen.min, Vec2::new(screen.width(), BAR_HEIGHT));
        drag_area(ui, bar, out);
        let frame = Frame::central_panel(ui.style()).inner_margin(MARGIN);
        let bar = Panel::top("tools")
            .frame(frame)
            .show_separator_line(false)
            .show(ui, |ui| self.tools(ui, shared, out));
        let bar_height = bar.response.rect.height();

        let frame = Frame::central_panel(ui.style()).inner_margin(Margin {
            left: TEXT_MARGIN,
            right: TEXT_MARGIN,
            top: 0,
            bottom: MARGIN,
        });
        let content = CentralPanel::default().frame(frame).show(ui, |ui| {
            ScrollArea::vertical()
                .auto_shrink([false, false])
                .stick_to_bottom(true)
                .show(ui, |ui| {
                    CommonMarkViewer::new().show(ui, &mut self.cache, &self.answer);
                })
                .content_size
                .y
        });
        self.context_menu(ui, shared);
        outline(ui);
        bar_height + content.inner + f32::from(MARGIN) + 8.0
    }

    fn tools(&mut self, ui: &mut Ui, shared: &Shared, out: &mut Vec<Command>) {
        let tool = |ui: &mut Ui, icon: &str, hint: String| {
            widgets::icon_button(ui, icon, 18.0)
                .on_hover_text(hint)
                .clicked()
        };
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            if self.has_source && tool(ui, "mdi2s-selection-off", shared.tr("response.deselect")) {
                out.push(Command::Deselect);
            }
            if tool(ui, "mdi2c-content-copy", shared.tr("response.copy")) {
                out.push(Command::CopyAnswer(self.answer.clone()));
            }
            if self.has_source && tool(ui, "mdi2s-swap-horizontal", shared.tr("response.replace")) {
                out.push(Command::Replace(self.answer.clone()));
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if tool(ui, "mdi2c-close", shared.tr("common.close")) {
                    out.push(Command::Close);
                }
            });
        });
    }

    fn context_menu(&mut self, ui: &mut Ui, shared: &Shared) {
        let (secondary, primary, position) = ui.input(|i| {
            (
                i.pointer.secondary_clicked(),
                i.pointer.primary_clicked(),
                i.pointer.interact_pos(),
            )
        });
        if secondary {
            self.menu = position;
            return;
        }
        let Some(at) = self.menu else {
            return;
        };
        let area = egui::Area::new(egui::Id::unique("copy-menu"))
            .fixed_pos(at)
            .order(egui::Order::Foreground)
            .show(ui.ctx(), |ui| {
                Frame::menu(ui.style())
                    .show(ui, |ui| ui.button(shared.tr("response.copy")).clicked())
                    .inner
            });
        if area.inner {
            self.copy_selection = true;
            ui.ctx().request_repaint();
        }
        if area.inner || primary {
            self.menu = None;
        }
    }
}
