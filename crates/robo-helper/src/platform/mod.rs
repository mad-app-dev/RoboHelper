//! Everything that differs between operating systems.
//!
//! Each implementation provides the same set of functions; the rest of the application
//! never asks which system it runs on beyond [`capabilities`].

use std::path::PathBuf;

#[cfg(target_os = "linux")]
#[path = "linux.rs"]
mod imp;
#[cfg(target_os = "macos")]
#[path = "macos.rs"]
mod imp;
#[cfg(windows)]
#[path = "windows.rs"]
mod imp;

/// Linux reads the selection without copying, so it has no use for this.
#[cfg(not(target_os = "linux"))]
pub use imp::clipboard_sequence;
#[cfg(target_os = "linux")]
pub use imp::portal_capture;
#[cfg(windows)]
pub use imp::without_animation;
pub use imp::{
    activate, autostart_command, autostart_read, autostart_write, foreground, fullscreen_game,
    held_modifiers, neutralise_menu_key, pointer, protect, reveal, screens, send_key,
    single_instance, start_hook, work_area,
};

/// The name of the directory the application's files are kept in.
const DIRECTORY: &str = "RoboHelper";

/// What the current session lets a program do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Capabilities {
    /// Keys and the pointer can be watched outside the application's own windows.
    pub global_input: bool,
    /// Keys can be sent to other programs.
    pub synthetic_input: bool,
    /// The screen can be photographed, so the application draws its own region selector.
    pub screen_capture: bool,
}

pub fn capabilities() -> Capabilities {
    #[cfg(target_os = "linux")]
    if imp::is_wayland() {
        return Capabilities {
            global_input: false,
            synthetic_input: false,
            screen_capture: false,
        };
    }
    Capabilities {
        global_input: true,
        synthetic_input: true,
        screen_capture: true,
    }
}

/// A command another instance passes to the running one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RemoteCommand {
    Text,
    Region,
    Settings,
}

impl RemoteCommand {
    pub fn name(self) -> &'static str {
        match self {
            RemoteCommand::Text => "text",
            RemoteCommand::Region => "region",
            RemoteCommand::Settings => "settings",
        }
    }

    pub fn by_name(name: &str) -> Option<Self> {
        [Self::Text, Self::Region, Self::Settings]
            .into_iter()
            .find(|command| command.name() == name)
    }
}

pub fn data_directory() -> PathBuf {
    let home = || std::env::var_os("HOME").map(PathBuf::from);
    let base = if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
    } else if cfg!(target_os = "macos") {
        home().map(|home| home.join("Library/Application Support"))
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .or_else(|| home().map(|home| home.join(".config")))
    };
    base.unwrap_or_else(std::env::temp_dir).join(DIRECTORY)
}
