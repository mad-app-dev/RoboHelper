//! Colours, fonts and the icon images.

use std::sync::OnceLock;

use egui::{Color32, FontData, FontDefinitions, FontFamily, RichText, Stroke};
use robo_core::icons;
use robo_core::settings::Theme;

const ICON_FONT: &[u8] = include_bytes!("../assets/materialdesignicons-webfont.ttf");
const ICON_FAMILY: &str = "icons";
const BOLD_FAMILY: &str = "bold";

/// The system's interface font, which the original program was drawn in.
const TEXT_FONTS: &[&str] = &[
    r"C:\Windows\Fonts\segoeui.ttf",
    "/System/Library/Fonts/SFNS.ttf",
    "/System/Library/Fonts/Helvetica.ttc",
    "/usr/share/fonts/truetype/ubuntu/Ubuntu-R.ttf",
    "/usr/share/fonts/truetype/ubuntu/Ubuntu[wdth,wght].ttf",
    "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans.ttf",
    "/usr/share/fonts/TTF/DejaVuSans.ttf",
];

const BOLD_FONTS: &[&str] = &[
    r"C:\Windows\Fonts\segoeuib.ttf",
    "/usr/share/fonts/truetype/ubuntu/Ubuntu-B.ttf",
    "/usr/share/fonts/truetype/noto/NotoSans-Bold.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
];

/// Fonts of the system for scripts the interface font does not cover, first found wins.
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

struct SystemFonts {
    /// The interface font first, then those for other scripts.
    text: Vec<Vec<u8>>,
    bold: Option<Vec<u8>>,
}

fn first_of(paths: &[&str]) -> Option<Vec<u8>> {
    paths.iter().find_map(|path| std::fs::read(path).ok())
}

fn system_fonts() -> &'static SystemFonts {
    static LOADED: OnceLock<SystemFonts> = OnceLock::new();
    LOADED.get_or_init(|| {
        let text: Vec<Vec<u8>> = std::iter::once(TEXT_FONTS)
            .chain(FALLBACKS.iter().copied())
            .filter_map(first_of)
            .collect();
        if text.is_empty() {
            log::error!("no font was found for the interface");
        }
        SystemFonts {
            text,
            bold: first_of(BOLD_FONTS),
        }
    })
}

fn fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    let mut add = |name: String, bytes: &'static [u8]| {
        fonts
            .font_data
            .insert(name.clone(), FontData::from_static(bytes).into());
        name
    };
    let system = system_fonts();
    let icons = add(ICON_FAMILY.into(), ICON_FONT);
    let mut text: Vec<String> = system
        .text
        .iter()
        .enumerate()
        .map(|(index, bytes)| add(format!("system-{index}"), bytes))
        .collect();
    // A family without any font would stop the program.
    text.push(icons.clone());
    let mut bold = text.clone();
    if let Some(bytes) = &system.bold {
        bold.insert(0, add(BOLD_FAMILY.into(), bytes));
    }
    for family in [FontFamily::Proportional, FontFamily::Monospace] {
        fonts.families.insert(family, text.clone());
    }
    fonts
        .families
        .insert(FontFamily::Name(BOLD_FAMILY.into()), bold);
    fonts
        .families
        .insert(FontFamily::Name(ICON_FAMILY.into()), vec![icons]);
    fonts
}

pub fn bold(text: impl Into<String>) -> RichText {
    RichText::new(text).family(FontFamily::Name(BOLD_FAMILY.into()))
}

pub fn icon_family() -> FontFamily {
    FontFamily::Name(ICON_FAMILY.into())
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

/// The colours of a theme, those of the FlatLaf theme the original program used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    pub accent: Color32,
    pub panel: Color32,
    pub text: Color32,
    pub disabled: Color32,
    pub field: Color32,
    pub border: Color32,
    pub button: Color32,
    pub hover: Color32,
    pub pressed: Color32,
    pub tool_hover: Color32,
    /// The lines of titled groups.
    pub separator: Color32,
    /// The outline of the button Enter presses.
    pub default_border: Color32,
    pub check_fill: Color32,
    pub check_border: Color32,
    pub check_selected: Color32,
    pub check_mark: Color32,
    pub track: Color32,
    pub selection_text: Color32,
    pub popup: Color32,
    pub popup_border: Color32,
    pub arrow: Color32,
}

impl Palette {
    pub fn of(theme: Theme, accent: Color32) -> Self {
        let c = colour;
        let light = Self {
            accent,
            panel: c(0xF2F2F2),
            text: c(0x000000),
            disabled: c(0x808080),
            field: c(0xFFFFFF),
            border: c(0xC2C2C2),
            button: c(0xFFFFFF),
            hover: c(0xF7F7F7),
            pressed: c(0xE6E6E6),
            tool_hover: c(0xE0E0E0),
            separator: c(0xCECECE),
            default_border: accent,
            check_fill: c(0xFFFFFF),
            check_border: c(0xAFAFAF),
            check_selected: accent,
            check_mark: accent,
            track: c(0xD1D1D1),
            selection_text: c(0xFFFFFF),
            popup: c(0xFFFFFF),
            popup_border: c(0xAEAEAE),
            arrow: c(0x666666),
        };
        let dark = Self {
            panel: c(0x3C3F41),
            text: c(0xDDDDDD),
            disabled: c(0xA6A6A6),
            field: c(0x46494B),
            border: c(0x616365),
            button: c(0x4E5052),
            hover: c(0x55585A),
            pressed: c(0x5D5F62),
            tool_hover: c(0x505355),
            separator: c(0x595C5E),
            check_fill: c(0x46494B),
            check_border: c(0x696B6D),
            check_selected: c(0x87898A),
            check_mark: c(0xC7C7C7),
            track: c(0x505456),
            selection_text: c(0xEEEEEE),
            popup: c(0x303234),
            popup_border: c(0x5D6061),
            arrow: c(0xB7B7B7),
            ..light
        };
        match theme {
            Theme::Light => light,
            Theme::Dark | Theme::Darcula => dark,
            Theme::Nord => Self {
                panel: c(0x2E3440),
                text: c(0xECEFF4),
                disabled: c(0x616E88),
                field: c(0x3B4252),
                border: c(0x4C566A),
                button: c(0x4C566A),
                hover: c(0x525D73),
                pressed: c(0x59647C),
                tool_hover: c(0x4E586D),
                separator: c(0x4C566A),
                default_border: c(0x88C0D0),
                check_fill: c(0x4C566A),
                check_border: c(0x4C566A),
                check_selected: c(0x4C566A),
                check_mark: c(0x88C0D0),
                track: c(0x4C566A),
                selection_text: c(0x2E3440),
                popup: c(0x323846),
                popup_border: c(0x3B4252),
                arrow: c(0x616E88),
                ..dark
            },
        }
    }
}

fn palette_id() -> egui::Id {
    egui::Id::unique("palette")
}

/// The palette of the window being drawn.
pub fn palette(context: &egui::Context) -> Palette {
    context
        .data(|data| data.get_temp(palette_id()))
        .unwrap_or_else(|| Palette::of(Theme::Light, colour(0x2257DA)))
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
        let p = Palette::of(self.theme, self.accent());
        let mut visuals = if self.theme.is_dark() {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        };
        visuals.panel_fill = p.panel;
        visuals.window_fill = p.popup;
        visuals.window_stroke = Stroke::new(1.0, p.popup_border);
        visuals.extreme_bg_color = p.field;
        visuals.text_edit_bg_color = Some(p.field);
        visuals.weak_text_color = Some(p.disabled);
        visuals.hyperlink_color = p.accent;
        // Outlines the focused text field.
        visuals.selection.bg_fill = p.accent.gamma_multiply(0.35);
        visuals.selection.stroke = Stroke::new(1.0, p.accent);
        let widgets = &mut visuals.widgets;
        for (widget, fill, border) in [
            (&mut widgets.noninteractive, p.panel, p.separator),
            (&mut widgets.inactive, p.button, p.border),
            (&mut widgets.hovered, p.hover, p.border),
            (&mut widgets.active, p.pressed, p.accent),
            (&mut widgets.open, p.hover, p.accent),
        ] {
            widget.weak_bg_fill = fill;
            widget.bg_fill = fill;
            // Every state takes the same room, or what follows a widget would move when
            // it is pointed at or opened.
            widget.bg_stroke = Stroke::new(1.0, border);
            widget.expansion = 0.0;
            widget.fg_stroke = Stroke::new(1.0, p.text);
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
        let palette = Palette::of(self.theme, self.accent());
        context.data_mut(|data| data.insert_temp(palette_id(), palette));
        context.all_styles_mut(|style| {
            style.spacing.button_padding = egui::vec2(8.0, 2.0);
            style.spacing.item_spacing = egui::vec2(6.0, 8.0);
            style.spacing.interact_size = egui::vec2(40.0, CONTROL_HEIGHT);
            style.interaction.tooltip_delay = 0.4;
            style.interaction.selectable_labels = false;
            for font in style.text_styles.values_mut() {
                *font = egui::FontId::new(TEXT_SIZE * scale, font.family.clone());
            }
        });
    }
}

/// The height of buttons, fields and choosers.
pub const CONTROL_HEIGHT: f32 = 22.0;
/// The size of the original's text.
pub const TEXT_SIZE: f32 = 12.0;

/// The robot in the chosen colour, on a transparent square.
pub fn app_icon(rgb: u32, size: u32) -> Vec<u8> {
    let mut pixels = vec![0; (size * size * 4) as usize];
    // The font holds thousands of icons and every window asks for this one: read once.
    static FONT: OnceLock<Option<fontdue::Font>> = OnceLock::new();
    let read = || fontdue::Font::from_bytes(ICON_FONT, fontdue::FontSettings::default()).ok();
    let Some(font) = FONT.get_or_init(read) else {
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
