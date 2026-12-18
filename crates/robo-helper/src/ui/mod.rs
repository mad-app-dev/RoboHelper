//! The windows' contents. A view draws itself and asks the application for anything that
//! reaches beyond its own window.

pub mod buttons;
mod colour;
pub mod popups;
pub mod response;
pub mod services;
pub mod settings;
pub mod widgets;

use std::path::PathBuf;

use ai_bridge::{ProviderKind, Service};
use robo_core::buttons::{ActionButton, ButtonKind};
use robo_core::i18n::I18n;
use robo_core::input::Record;
use robo_core::settings::Settings;

use crate::theme::Look;

/// What every view reads.
pub struct Shared {
    pub i18n: I18n,
    pub look: Look,
    pub settings: Settings,
}

impl Shared {
    pub fn new(settings: Settings) -> Self {
        Self {
            i18n: I18n::new(settings.language()),
            look: Look {
                theme: settings.theme(),
                accent: settings.accent_color,
            },
            settings,
        }
    }

    pub fn tr(&self, key: &str) -> String {
        self.i18n.get(key)
    }
}

/// Which shortcut of the settings is being recorded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slot {
    Text,
    Image,
    Held,
}

impl Slot {
    pub fn record(self) -> Record {
        match self {
            Slot::Held => Record::Modifier,
            Slot::Text | Slot::Image => Record::Combination,
        }
    }
}

pub enum Command {
    /// Close the window that asks.
    Close,
    /// Let the pointer move the window that asks, which has no title bar.
    Drag,
    /// A button of the mini window was pressed.
    Choose(usize),
    SendExtra(String),
    /// Copy the answer and close it.
    CopyAnswer(String),
    Replace(String),
    Deselect,
    SaveSettings {
        settings: Box<Settings>,
        /// The services whose chosen models or model list changed.
        services: Vec<Service>,
        autostart: bool,
    },
    /// Start or stop recording a shortcut.
    Record(Option<Slot>),
    Reset,
    Import(PathBuf),
    Export(PathBuf),
    LoadModels(Box<Service>, Box<Settings>),
    TestModel {
        service: Box<Service>,
        settings: Box<Settings>,
        model: String,
        images: bool,
    },
    SaveButtons(ButtonKind, Vec<ActionButton>),
    SaveService(Box<Service>),
}

/// What a test of a model found.
#[derive(Debug, Clone)]
pub struct TestOutcome {
    pub kind: ProviderKind,
    pub model: String,
    pub images: bool,
    pub result: Result<ai_bridge::Probe, ai_bridge::Error>,
}

/// The message for a failed request.
pub fn failure_text(i18n: &I18n, error: &ai_bridge::Error) -> String {
    match error.code() {
        "unauthorized" => i18n.get("error.noApiKey"),
        "blocked" => i18n.get("error.blocked"),
        "empty" => i18n.get("error.emptyResponse"),
        "noReasoning" => i18n.get("error.noReasoning"),
        "noVision" => i18n.get("error.noVision"),
        "timeout" => i18n.get("error.timeout"),
        "proxy" => i18n.get("error.proxy"),
        "unreachable" => i18n.get("error.unreachable"),
        _ => i18n.format("error.request", &[&error.to_string()]),
    }
}
