//! The application settings, stored as `settings.json`.

use ai_bridge::{ProxyConfig, ProxyKind};
use serde::{Deserialize, Serialize};

use crate::hotkey::Hotkey;
use crate::i18n::Language;
use crate::keys;

pub const DEFAULT_PROXY_PORT: u16 = 1080;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Theme {
    #[default]
    Light,
    Dark,
    Darcula,
    Nord,
}

impl Theme {
    pub const ALL: [Theme; 4] = [Theme::Light, Theme::Dark, Theme::Darcula, Theme::Nord];

    pub fn id(self) -> &'static str {
        match self {
            Theme::Light => "light",
            Theme::Dark => "dark",
            Theme::Darcula => "darcula",
            Theme::Nord => "nord",
        }
    }

    pub fn by_id(id: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|theme| theme.id() == id)
            .unwrap_or_default()
    }

    pub fn is_dark(self) -> bool {
        self != Theme::Light
    }
}

/// How the mini window draws its buttons.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum MiniButtonStyle {
    IconAndText,
    #[default]
    Icon,
    Text,
}

impl MiniButtonStyle {
    pub const ALL: [MiniButtonStyle; 3] = [
        MiniButtonStyle::IconAndText,
        MiniButtonStyle::Icon,
        MiniButtonStyle::Text,
    ];

    pub fn id(self) -> &'static str {
        match self {
            MiniButtonStyle::IconAndText => "iconText",
            MiniButtonStyle::Icon => "icon",
            MiniButtonStyle::Text => "text",
        }
    }

    pub fn by_id(id: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|style| style.id().eq_ignore_ascii_case(id))
            .unwrap_or_default()
    }

    pub fn shows_icon(self) -> bool {
        self != MiniButtonStyle::Text
    }

    /// Named buttons are stacked one per line; icons alone form a grid.
    pub fn is_list(self) -> bool {
        self != MiniButtonStyle::Icon
    }
}

/// The field names are the stored format.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub language: String,
    pub theme: String,
    /// 0xRRGGBB.
    pub accent_color: u32,
    /// The colour of the tray and taskbar icon, 0xRRGGBB.
    pub tray_icon_color: u32,
    pub service_type: String,
    pub image_service_type: String,
    pub proxy_type: String,
    pub proxy_host: String,
    pub proxy_port: u32,
    pub hotkey_modifiers: u32,
    pub hotkey_key_code: u16,
    pub image_hotkey_modifiers: u32,
    pub image_hotkey_key_code: u16,
    pub pre_hotkey_modifiers: u32,
    pub show_tooltips: bool,
    pub mini_button_style: String,
    /// Open the image buttons when something is circled with the pointer.
    pub lasso_enabled: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: Language::English.code().into(),
            theme: Theme::Light.id().into(),
            accent_color: 0x2257DA,
            tray_icon_color: 0xFFFFFF,
            service_type: String::new(),
            image_service_type: String::new(),
            proxy_type: ProxyKind::Socks5.id().into(),
            proxy_host: String::new(),
            proxy_port: u32::from(DEFAULT_PROXY_PORT),
            hotkey_modifiers: Hotkey::DEFAULT_TEXT.modifiers,
            hotkey_key_code: Hotkey::DEFAULT_TEXT.key,
            image_hotkey_modifiers: Hotkey::DEFAULT_IMAGE.modifiers,
            image_hotkey_key_code: Hotkey::DEFAULT_IMAGE.key,
            pre_hotkey_modifiers: Hotkey::DEFAULT_HELD.modifiers,
            show_tooltips: true,
            mini_button_style: MiniButtonStyle::Icon.id().into(),
            lasso_enabled: true,
        }
    }
}

impl Settings {
    /// Reads the stored JSON; anything unreadable yields the defaults.
    pub fn from_json(json: &str) -> Self {
        let mut settings: Settings = serde_json::from_str(json).unwrap_or_default();
        settings.normalize();
        settings
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_else(|_| "{}".into())
    }

    /// Repairs what a hand edited file may hold.
    pub fn normalize(&mut self) {
        self.language = self.language().code().into();
        self.theme = self.theme().id().into();
        self.proxy_type = self.proxy_kind().id().into();
        if !(1..=65535).contains(&self.proxy_port) {
            self.proxy_port = u32::from(DEFAULT_PROXY_PORT);
        }
        self.mini_button_style = self.mini_button_style().id().into();
        self.accent_color &= 0xFF_FFFF;
        self.tray_icon_color &= 0xFF_FFFF;
    }

    pub fn language(&self) -> Language {
        Language::by_code(&self.language)
    }

    pub fn theme(&self) -> Theme {
        Theme::by_id(&self.theme)
    }

    pub fn proxy_kind(&self) -> ProxyKind {
        ProxyKind::by_id(&self.proxy_type)
    }

    pub fn mini_button_style(&self) -> MiniButtonStyle {
        MiniButtonStyle::by_id(&self.mini_button_style)
    }

    /// The proxy to use for a service that does or does not want one.
    pub fn proxy_for(&self, wanted: bool) -> Option<ProxyConfig> {
        let host = self.proxy_host.trim();
        if !wanted || host.is_empty() {
            return None;
        }
        Some(ProxyConfig {
            kind: self.proxy_kind(),
            host: host.into(),
            port: u16::try_from(self.proxy_port).unwrap_or(DEFAULT_PROXY_PORT),
        })
    }

    pub fn hotkey(&self) -> Hotkey {
        Hotkey::new(self.hotkey_modifiers, self.hotkey_key_code)
    }

    pub fn set_hotkey(&mut self, hotkey: Hotkey) {
        self.hotkey_modifiers = hotkey.modifiers;
        self.hotkey_key_code = hotkey.key;
    }

    pub fn image_hotkey(&self) -> Hotkey {
        Hotkey::new(self.image_hotkey_modifiers, self.image_hotkey_key_code)
    }

    pub fn set_image_hotkey(&mut self, hotkey: Hotkey) {
        self.image_hotkey_modifiers = hotkey.modifiers;
        self.image_hotkey_key_code = hotkey.key;
    }

    /// The modifiers held while selecting text with the mouse.
    pub fn held_hotkey(&self) -> Hotkey {
        Hotkey::new(self.pre_hotkey_modifiers, keys::UNDEFINED)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_or_broken_file_gives_the_defaults() {
        for json in ["", "{}", "[]", "nonsense"] {
            assert_eq!(Settings::from_json(json), Settings::default(), "{json}");
        }
    }

    #[test]
    fn circling_is_on_unless_switched_off() {
        assert!(Settings::from_json(r#"{"language":"ru"}"#).lasso_enabled);
        assert!(!Settings::from_json(r#"{"lassoEnabled":false}"#).lasso_enabled);
    }

    #[test]
    fn repairs_values_out_of_range() {
        let settings = Settings::from_json(
            r#"{"language":"xx","theme":"pink","proxyType":"ftp","proxyPort":70000,
                "miniButtonStyle":"TEXT","accentColor":4294967295}"#,
        );
        assert_eq!(settings.language, "en");
        assert_eq!(settings.theme, "light");
        assert_eq!(settings.proxy_type, "socks5");
        assert_eq!(settings.proxy_port, 1080);
        assert_eq!(settings.mini_button_style, "text");
        assert_eq!(settings.accent_color, 0xFFFFFF);
    }

    #[test]
    fn reads_the_stored_names() {
        let json = r#"{"serviceType":"groq","hotkeyModifiers":2,"hotkeyKeyCode":30,
            "preHotkeyModifiers":0,"trayIconColor":255}"#;
        let settings = Settings::from_json(json);
        assert_eq!(settings.service_type, "groq");
        assert_eq!(settings.hotkey(), Hotkey::new(2, 30));
        assert!(!settings.held_hotkey().is_assigned());
        assert_eq!(settings.tray_icon_color, 255);
        assert_eq!(Settings::from_json(&settings.to_json()), settings);
    }

    #[test]
    fn a_proxy_needs_both_the_wish_and_the_address() {
        let mut settings = Settings::default();
        assert_eq!(settings.proxy_for(true), None);
        settings.proxy_host = " proxy.example ".into();
        assert_eq!(settings.proxy_for(false), None);
        let proxy = settings.proxy_for(true).unwrap();
        assert_eq!(proxy.url(), "socks5h://proxy.example:1080");
    }
}
