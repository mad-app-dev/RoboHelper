//! Colours, fonts and the icon images.

use std::sync::OnceLock;

use egui::{Color32, FontData, FontDefinitions, FontFamily, RichText, Stroke};
use robo_core::icons;
use robo_core::settings::Theme;

const ICON_FONT: &[u8] = include_bytes!("../assets/materialdesignicons-webfont.ttf");
const ICON_FAMILY: &str = "icons";

/// Fonts of the system for scripts the built in ones do not cover, first found wins.
const FALLBACKS: &[&[&str]] = &[
    &[
        r"C:\Windows\Fonts\msyh.ttc",
        "/System/Library/Fonts/PingFang.ttc",
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/truetype/droid/DroidSansFallbackFull.ttf",
    ],
    &[
        r"C:\Windows\Fonts\seguisym.ttf",
        "/System/Library/Fonts/Apple Symbols.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    ],
];

fn fallbacks() -> &'static [Vec<u8>] {
    static LOADED: OnceLock<Vec<Vec<u8>>> = OnceLock::new();
    LOADED.get_or_init(|| {
        FALLBACKS
            .iter()
            .filter_map(|paths| paths.iter().find_map(|path| std::fs::read(path).ok()))
            .collect()
    })
}

fn fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    fonts
        .font_data
        .insert(ICON_FAMILY.into(), FontData::from_static(ICON_FONT).into());
    fonts.families.insert(
        FontFamily::Name(ICON_FAMILY.into()),
        vec![ICON_FAMILY.into()],
    );
    for (index, bytes) in fallbacks().iter().enumerate() {
        let name = format!("system-{index}");
        fonts
            .font_data
            .insert(name.clone(), FontData::from_static(bytes).into());
        for family in [FontFamily::Proportional, FontFamily::Monospace] {
            fonts.families.entry(family).or_default().push(name.clone());
        }
    }
    fonts
}

/// The glyph of an icon as text.
pub fn icon(name: &str, size: f32) -> RichText {
    RichText::new(icons::glyph(name))
        .family(FontFamily::Name(ICON_FAMILY.into()))
        .size(size)
}

pub fn colour(rgb: u32) -> Color32 {
    Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Look {
    pub theme: Theme,
    pub accent: u32,
}

impl Look {
    pub fn accent(&self) -> Color32 {
        colour(self.accent)
    }

    /// The colour of error messages, readable on the theme's background.
    pub fn error(&self) -> Color32 {
        if self.theme.is_dark() {
            colour(0xFF8A80)
        } else {
            colour(0xC0261F)
        }
    }

    pub fn visuals(&self) -> egui::Visuals {
        let mut visuals = if self.theme.is_dark() {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        };
        // Background, fields, widgets, text.
        let palette = match self.theme {
            Theme::Light => Some((0xF2F2F2, 0xFFFFFF, 0xFFFFFF, 0x1F1F1F)),
            Theme::Dark => None,
            Theme::Darcula => Some((0x3C3F41, 0x45494A, 0x4C5052, 0xD0D0D0)),
            Theme::Nord => Some((0x2E3440, 0x3B4252, 0x434C5E, 0xD8DEE9)),
        };
        if let Some((background, field, widget, text)) = palette {
            visuals.panel_fill = colour(background);
            visuals.window_fill = colour(background);
            visuals.extreme_bg_color = colour(field);
            visuals.widgets.inactive.weak_bg_fill = colour(widget);
            visuals.widgets.inactive.bg_fill = colour(widget);
            visuals.widgets.noninteractive.fg_stroke.color = colour(text);
            visuals.widgets.inactive.fg_stroke.color = colour(text);
        }
        if self.theme == Theme::Light {
            visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, colour(0xC4C4C4));
            visuals.widgets.inactive.weak_bg_fill = colour(0xFFFFFF);
            visuals.widgets.inactive.bg_fill = colour(0xE6E6E6);
        }
        let accent = self.accent();
        visuals.selection.bg_fill = accent.gamma_multiply(0.45);
        visuals.selection.stroke = Stroke::new(1.0, visuals.widgets.inactive.fg_stroke.color);
        visuals.hyperlink_color = accent;
        visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, accent);
        visuals.widgets.active.bg_stroke = Stroke::new(1.5, accent);
        for widget in [
            &mut visuals.widgets.noninteractive,
            &mut visuals.widgets.inactive,
            &mut visuals.widgets.hovered,
            &mut visuals.widgets.active,
            &mut visuals.widgets.open,
        ] {
            widget.corner_radius = 4.into();
        }
        visuals
    }

    /// Sets up a new window's context. `scale` enlarges the text of reading windows.
    pub fn install(&self, context: &egui::Context, scale: f32) {
        context.set_fonts(fonts());
        self.apply(context, scale);
    }

    pub fn apply(&self, context: &egui::Context, scale: f32) {
        let preference = if self.theme.is_dark() {
            egui::ThemePreference::Dark
        } else {
            egui::ThemePreference::Light
        };
        context.set_theme(preference);
        context.set_visuals(self.visuals());
        context.all_styles_mut(|style| {
            style.spacing.button_padding = egui::vec2(8.0, 4.0);
            style.spacing.item_spacing = egui::vec2(8.0, 6.0);
            style.interaction.tooltip_delay = 0.4;
            for font in style.text_styles.values_mut() {
                *font = egui::FontId::new(base_size(font.size) * scale, font.family.clone());
            }
        });
    }
}

/// egui's smaller text sizes are too small next to native interfaces.
fn base_size(size: f32) -> f32 {
    match size.round() as i32 {
        ..=9 => 11.0,
        10..=13 => 14.0,
        _ => size.clamp(14.0, 18.0),
    }
}

/// The robot in the chosen colour, on a transparent square.
pub fn app_icon(rgb: u32, size: u32) -> Vec<u8> {
    let mut pixels = vec![0; (size * size * 4) as usize];
    let Ok(font) = fontdue::Font::from_bytes(ICON_FONT, fontdue::FontSettings::default()) else {
        return pixels;
    };
    let (metrics, coverage) = font.rasterize(icons::glyph(icons::FALLBACK), size as f32);
    let left = (size as usize).saturating_sub(metrics.width) / 2;
    let top = (size as usize).saturating_sub(metrics.height) / 2;
    for row in 0..metrics.height.min(size as usize) {
        for column in 0..metrics.width.min(size as usize) {
            let at = ((top + row) * size as usize + left + column) * 4;
            pixels[at..at + 4].copy_from_slice(&[
                (rgb >> 16) as u8,
                (rgb >> 8) as u8,
                rgb as u8,
                coverage[row * metrics.width + column],
            ]);
        }
    }
    pixels
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draws_the_robot_in_the_colour() {
        let pixels = app_icon(0x102030, 32);
        assert_eq!(pixels.len(), 32 * 32 * 4);
        assert!(pixels.chunks(4).any(|p| p == [0x10, 0x20, 0x30, 255]));
        assert!(pixels.chunks(4).any(|p| p[3] == 0));
    }
}
