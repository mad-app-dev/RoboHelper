//! The controls of the windows, drawn alike on every system.

use egui::{
    pos2, vec2, Align2, Atom, Button, Color32, CornerRadius, Frame, Margin, Rect, Response, Sense,
    Shape, Stroke, StrokeKind, TextEdit, TextStyle, Ui, Vec2, WidgetInfo,
};

use crate::theme::{self, palette, CONTROL_HEIGHT};

/// The side of a button that shows an icon only.
pub const ICON_BUTTON: f32 = 28.0;
const BOX: f32 = 15.0;

fn text_button(text: impl Into<egui::WidgetText>) -> Button<'static> {
    Button::new(text.into()).min_size(vec2(72.0, CONTROL_HEIGHT))
}

pub fn button(ui: &mut Ui, text: impl Into<egui::WidgetText>) -> Response {
    ui.add(text_button(text))
}

/// The button Enter presses, outlined in the accent colour.
pub fn default_button(ui: &mut Ui, enabled: bool, text: String) -> Response {
    let mut widget = text_button(text);
    if enabled {
        widget = widget.stroke(Stroke::new(2.0, palette(ui.ctx()).default_border));
    }
    ui.add_enabled(enabled, widget)
}

/// An icon that gets a background only under the pointer.
pub fn tool_button(ui: &mut Ui, enabled: bool, icon: &str, hint: String) -> Response {
    let hover = palette(ui.ctx()).tool_hover;
    ui.scope(|ui| {
        let widgets = &mut ui.visuals_mut().widgets;
        widgets.hovered.weak_bg_fill = hover;
        widgets.hovered.bg_stroke.color = Color32::TRANSPARENT;
        widgets.active.bg_stroke.color = Color32::TRANSPARENT;
        ui.spacing_mut().button_padding = Vec2::ZERO;
        let widget = Button::new(theme::icon(icon, 17.0))
            .min_size(Vec2::splat(ICON_BUTTON))
            .frame_when_inactive(false);
        ui.add_enabled(enabled, widget)
    })
    .inner
    .on_hover_text(hint)
}

/// A bordered button with an icon in the accent colour.
pub fn icon_button(ui: &mut Ui, icon: &str, size: f32) -> Response {
    let accent = palette(ui.ctx()).accent;
    ui.scope(|ui| {
        ui.spacing_mut().button_padding = Vec2::ZERO;
        ui.add(Button::new(theme::icon(icon, size).color(accent)).min_size(Vec2::splat(30.0)))
    })
    .inner
}

/// A button as wide as asked, its content at the left.
pub fn wide_button<'a>(ui: &mut Ui, width: f32, content: impl egui::IntoAtoms<'a>) -> Response {
    let mut atoms = content.into_atoms();
    // What takes the rest of the room pushes the content to the left.
    atoms.push_right(Atom::grow());
    ui.scope(|ui| {
        ui.spacing_mut().button_padding.x = 14.0;
        let height = CONTROL_HEIGHT.max(ui.spacing().interact_size.y);
        ui.allocate_ui_with_layout(
            vec2(width, height),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| ui.add(Button::new(atoms).min_size(vec2(width, height))),
        )
        .inner
    })
    .inner
}

/// A square of one colour, to stand in a button before its name.
pub fn swatch<'a>(colour: Color32) -> Atom<'a> {
    Atom::paint(Vec2::splat(13.0), move |ui, args| {
        let border = palette(ui.ctx()).check_border;
        ui.painter().rect(
            args.rect,
            0.0,
            colour,
            Stroke::new(1.0, border),
            StrokeKind::Inside,
        );
    })
}

/// A mark with its label: the box of a check box or the circle of a radio button.
fn marked(
    ui: &mut Ui,
    kind: egui::Role,
    chosen: bool,
    text: String,
    paint: impl FnOnce(&Ui, Rect, &Response),
) -> Response {
    let font = TextStyle::Body.resolve(ui.style());
    let colour = ui.visuals().widgets.inactive.fg_stroke.color;
    let galley = ui.painter().layout_no_wrap(text.clone(), font, colour);
    let size = vec2(BOX + 5.0 + galley.size().x, galley.size().y.max(BOX + 2.0));
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::selected(kind, enabled, chosen, &text));
    let mark = Rect::from_center_size(
        pos2(rect.left() + BOX / 2.0 + 0.5, rect.center().y),
        Vec2::splat(BOX),
    );
    paint(ui, mark, &response);
    let text_at = pos2(
        rect.left() + BOX + 5.0,
        rect.center().y - galley.size().y / 2.0,
    );
    ui.painter().galley(text_at, galley, colour);
    response
}

pub fn checkbox(ui: &mut Ui, checked: &mut bool, text: String) -> Response {
    let value = *checked;
    let mut response = marked(
        ui,
        egui::Role::CheckBox,
        value,
        text,
        |ui, mark, response| {
            let p = palette(ui.ctx());
            let border = if response.has_focus() || response.hovered() {
                p.accent
            } else if value {
                p.check_selected
            } else {
                p.check_border
            };
            ui.painter().rect(
                mark,
                CornerRadius::same(2),
                p.check_fill,
                Stroke::new(1.0, border),
                StrokeKind::Inside,
            );
            if value {
                let at = |x: f32, y: f32| mark.min + vec2(x, y) * BOX;
                ui.painter().add(Shape::line(
                    vec![at(0.22, 0.52), at(0.42, 0.72), at(0.78, 0.3)],
                    Stroke::new(1.8, p.check_mark),
                ));
            }
        },
    );
    if response.clicked() {
        *checked = !value;
        response.mark_changed();
    }
    response
}

pub fn radio<T: PartialEq>(ui: &mut Ui, current: &mut T, value: T, text: String) -> Response {
    let chosen = *current == value;
    let mut response = marked(
        ui,
        egui::Role::RadioButton,
        chosen,
        text,
        |ui, mark, response| {
            let p = palette(ui.ctx());
            let border = if response.has_focus() || response.hovered() {
                p.accent
            } else if chosen {
                p.check_selected
            } else {
                p.check_border
            };
            let radius = BOX / 2.0 - 0.5;
            ui.painter().circle(
                mark.center(),
                radius,
                p.check_fill,
                Stroke::new(1.0, border),
            );
            if chosen {
                ui.painter().circle_filled(mark.center(), 4.0, p.check_mark);
            }
        },
    );
    if response.clicked() && !chosen {
        *current = value;
        response.mark_changed();
    }
    response
}

/// A list to choose one entry from, of a fixed width.
pub fn combo(
    ui: &mut Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    selected: String,
    width: f32,
    items: impl FnOnce(&mut Ui),
) -> Response {
    let p = palette(ui.ctx());
    ui.scope(|ui| {
        // A chooser looks like a field rather than a button.
        let widgets = &mut ui.visuals_mut().widgets;
        for widget in [
            &mut widgets.inactive,
            &mut widgets.hovered,
            &mut widgets.active,
            &mut widgets.open,
        ] {
            widget.weak_bg_fill = p.field;
        }
        // In a room of its own: a long name is cut off instead of widening the chooser.
        ui.allocate_ui_with_layout(
            vec2(width, CONTROL_HEIGHT),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_max_width(width);
                egui::ComboBox::from_id_salt(id)
                    .width(width)
                    .truncate()
                    .icon(move |ui, rect, _, _| {
                        let c = rect.center();
                        ui.painter().add(Shape::line(
                            vec![
                                c + vec2(-4.0, -2.0),
                                c + vec2(0.0, 2.0),
                                c + vec2(4.0, -2.0),
                            ],
                            Stroke::new(1.0, p.arrow),
                        ));
                    })
                    .selected_text(selected)
                    .show_ui(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        items(ui);
                    })
                    .response
            },
        )
        .inner
    })
    .inner
}

/// One row of an opened list.
pub fn item(ui: &mut Ui, chosen: bool, text: &str) -> Response {
    let p = palette(ui.ctx());
    let font = TextStyle::Body.resolve(ui.style());
    let natural = ui
        .painter()
        .layout_no_wrap(text.into(), font.clone(), p.text)
        .size()
        .x;
    let width = ui.available_width().max(natural + 16.0);
    let (rect, response) = ui.allocate_exact_size(vec2(width, CONTROL_HEIGHT), Sense::click());
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::selected(egui::Role::ListBoxOption, enabled, chosen, text));
    let marked = chosen || response.hovered() || response.has_focus();
    if marked {
        ui.painter().rect_filled(rect, 0.0, p.accent);
    }
    ui.painter().text(
        rect.left_center() + vec2(8.0, 0.0),
        Align2::LEFT_CENTER,
        text,
        font,
        if marked { p.selection_text } else { p.text },
    );
    response
}

/// Chooses one of a few values.
pub fn choose<T: PartialEq + Copy>(
    ui: &mut Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    selected: &mut T,
    choices: &[T],
    width: f32,
    name: impl Fn(T) -> String,
) {
    combo(ui, id, name(*selected), width, |ui| {
        for &choice in choices {
            if item(ui, *selected == choice, &name(choice)).clicked() {
                *selected = choice;
            }
        }
    });
}

/// A single line field of the height of the other controls.
pub fn field(text: &mut String) -> TextEdit<'_> {
    TextEdit::singleline(text)
        .margin(Margin::symmetric(6, 2))
        .min_size(vec2(0.0, CONTROL_HEIGHT))
        .align(egui::Align2::LEFT_CENTER)
}

/// A framed block with its title standing on the top line.
pub fn group(ui: &mut Ui, title: String, add: impl FnOnce(&mut Ui)) {
    let p = palette(ui.ctx());
    let font = TextStyle::Body.resolve(ui.style());
    let title = ui.painter().layout_no_wrap(title, font, p.text);
    let half = (title.size().y / 2.0).round();
    ui.add_space(half - 2.0);
    let frame = Frame::new()
        .stroke(Stroke::new(1.0, p.separator))
        .inner_margin(Margin {
            left: 10,
            right: 10,
            top: 11,
            bottom: 7,
        });
    let framed = frame
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui);
        })
        .response
        .rect;
    let at = framed.left_top() + vec2(8.0, -half);
    let behind = Rect::from_min_size(at - vec2(3.0, 0.0), title.size() + vec2(6.0, 0.0));
    ui.painter().rect_filled(behind, 0.0, p.panel);
    ui.painter().galley(at, title, p.text);
}

/// An explanation, in the colour of what is switched off.
pub fn hint(ui: &mut Ui, text: &str) {
    let colour = palette(ui.ctx()).disabled;
    ui.add(egui::Label::new(egui::RichText::new(text).color(colour)).wrap());
}

/// The width of the widest of these labels, for a column they line up in.
pub fn label_width(ui: &Ui, labels: &[String]) -> f32 {
    let font = TextStyle::Body.resolve(ui.style());
    labels
        .iter()
        .map(|label| {
            ui.painter()
                .layout_no_wrap(label.clone(), font.clone(), Color32::BLACK)
                .size()
                .x
        })
        .fold(0.0, f32::max)
        .ceil()
}

/// A label in a column of this width, followed by what `add` puts after it.
pub fn row<R>(ui: &mut Ui, width: f32, label: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            vec2(width + 4.0, CONTROL_HEIGHT),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_min_width(width + 4.0);
                ui.label(label);
            },
        );
        add(ui)
    })
    .inner
}

#[cfg(test)]
mod tests {
    use robo_core::settings::Theme;

    use super::*;
    use crate::theme::Look;

    /// Nothing may move while a chooser is pointed at, held down or open. Frame margins
    /// are whole numbers, so a state with another border width shifts what is below.
    #[test]
    fn a_chooser_keeps_its_size_in_every_state() {
        for theme in Theme::ALL {
            let look = Look {
                theme,
                accent: 0x2257DA,
            };
            let context = egui::Context::default();
            // Large text, so that the minimum sizes cannot hide a difference.
            look.install(&context, 2.0);
            let mut chosen = 0;
            let mut frame = |events: Vec<egui::Event>| {
                let mut chooser = Rect::NOTHING;
                let mut below = Rect::NOTHING;
                let input = egui::RawInput {
                    events,
                    ..Default::default()
                };
                let mut output = context.run_ui(input, |ui| {
                    let name = |n: i32| n.to_string();
                    chooser = ui
                        .scope(|ui| choose(ui, "kind", &mut chosen, &[0, 1], 120.0, name))
                        .response
                        .rect;
                    below = button(ui, "below").rect;
                });
                // Nothing paints here, which egui would otherwise complain about.
                output.textures_delta.clear();
                (chooser, below)
            };
            frame(Vec::new());
            let closed = frame(Vec::new());
            assert_eq!(closed.0.width(), 120.0, "{theme:?}");
            let at = closed.0.center();
            let press = |pressed| egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            let steps = [
                vec![egui::Event::PointerMoved(at)],
                Vec::new(),
                vec![press(true)],
                Vec::new(),
                vec![press(false)],
                Vec::new(),
            ];
            for (step, events) in steps.into_iter().enumerate() {
                assert_eq!(frame(events), closed, "{theme:?}, step {step}");
            }
            assert!(egui::Popup::is_any_open(&context), "{theme:?}");
        }
    }
}
