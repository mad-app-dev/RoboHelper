//! Picking a colour: a square of hues and saturations beside a strip of brightness.

use egui::{
    epaint::{Hsva, Mesh},
    pos2, vec2, Color32, Rect, Sense, Shape, Stroke, Ui, Vec2,
};

const SQUARE: Vec2 = vec2(280.0, 180.0);
const STRIP: f32 = 22.0;
/// Enough columns for the hues to blend without visible steps.
const STEPS: u32 = 36;

pub fn to_hsv(rgb: u32) -> Hsva {
    let [_, r, g, b] = rgb.to_be_bytes();
    Hsva::from(Color32::from_rgb(r, g, b))
}

pub fn to_rgb(colour: Hsva) -> u32 {
    let colour = Color32::from(colour);
    u32::from_be_bytes([0, colour.r(), colour.g(), colour.b()])
}

/// The share of the way along `from`..`to` that a drag or click points at.
fn pointed(response: &egui::Response) -> Option<Vec2> {
    let at = response.interact_pointer_pos()?;
    let rect = response.rect;
    Some(vec2(
        ((at.x - rect.left()) / rect.width()).clamp(0.0, 1.0),
        ((at.y - rect.top()) / rect.height()).clamp(0.0, 1.0),
    ))
}

fn marker(ui: &Ui, at: egui::Pos2, fill: Color32) {
    ui.painter()
        .circle(at, 6.0, fill, Stroke::new(2.0, Color32::WHITE));
    ui.painter()
        .circle_stroke(at, 7.5, Stroke::new(1.0, Color32::BLACK));
}

pub fn picker(ui: &mut Ui, colour: &mut Hsva) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        let (square, response) = ui.allocate_exact_size(SQUARE, Sense::click_and_drag());
        if let Some(share) = pointed(&response) {
            colour.h = share.x.min(0.999);
            colour.s = 1.0 - share.y;
        }
        let mut mesh = Mesh::default();
        for step in 0..=STEPS {
            let hue = step as f32 / STEPS as f32;
            let x = square.left() + hue * square.width();
            let vivid = Color32::from(Hsva::new(hue, 1.0, colour.v, 1.0));
            let grey = Color32::from(Hsva::new(hue, 0.0, colour.v, 1.0));
            mesh.colored_vertex(pos2(x, square.top()), vivid);
            mesh.colored_vertex(pos2(x, square.bottom()), grey);
            if step > 0 {
                let last = step * 2 + 1;
                mesh.add_triangle(last - 3, last - 2, last - 1);
                mesh.add_triangle(last - 2, last - 1, last);
            }
        }
        ui.painter().add(Shape::mesh(mesh));
        marker(
            ui,
            pos2(
                square.left() + colour.h * square.width(),
                square.top() + (1.0 - colour.s) * square.height(),
            ),
            Color32::from(*colour),
        );

        let (strip, response) =
            ui.allocate_exact_size(vec2(STRIP, SQUARE.y), Sense::click_and_drag());
        if let Some(share) = pointed(&response) {
            colour.v = 1.0 - share.y;
        }
        let top = Color32::from(Hsva::new(colour.h, colour.s, 1.0, 1.0));
        let mut mesh = Mesh::default();
        for (point, shade) in [
            (strip.left_top(), top),
            (strip.right_top(), top),
            (strip.left_bottom(), Color32::BLACK),
            (strip.right_bottom(), Color32::BLACK),
        ] {
            mesh.colored_vertex(point, shade);
        }
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(1, 2, 3);
        ui.painter().add(Shape::mesh(mesh));
        let height = Rect::from_min_max(strip.min, strip.max).height();
        marker(
            ui,
            pos2(strip.center().x, strip.top() + (1.0 - colour.v) * height),
            Color32::from(*colour),
        );
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_colour_survives_the_way_there_and_back() {
        for rgb in [0x2257DA, 0xFFFFFF, 0x000000, 0x808080, 0x10E0A0] {
            assert_eq!(to_rgb(to_hsv(rgb)), rgb, "{rgb:06X}");
        }
    }
}
