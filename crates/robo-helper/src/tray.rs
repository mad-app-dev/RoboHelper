//! The icon in the system tray and its menu.

use crate::ui::Shared;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayCommand {
    ImageButtons,
    Buttons,
    Services,
    Settings,
    Exit,
}

/// The menu in order, with the key of each label; `None` is a separator.
const MENU: [Option<(TrayCommand, &str)>; 6] = [
    Some((TrayCommand::ImageButtons, "tray.imageButtons")),
    Some((TrayCommand::Buttons, "tray.buttons")),
    Some((TrayCommand::Services, "tray.services")),
    Some((TrayCommand::Settings, "tray.settings")),
    None,
    Some((TrayCommand::Exit, "tray.exit")),
];

#[cfg(not(target_os = "linux"))]
mod imp {
    use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem};
    use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

    use super::{Shared, TrayCommand, MENU};
    use crate::theme;

    const SIZE: u32 = 32;

    pub struct Tray {
        icon: TrayIcon,
    }

    fn icon(shared: &Shared) -> Result<Icon, String> {
        let pixels = theme::app_icon(shared.settings.tray_icon_color, SIZE);
        Icon::from_rgba(pixels, SIZE, SIZE).map_err(|error| error.to_string())
    }

    fn menu(shared: &Shared) -> Result<Menu, String> {
        let menu = Menu::new();
        for (index, entry) in MENU.iter().enumerate() {
            let added = match entry {
                Some((_, key)) => menu.append(&MenuItem::with_id(
                    MenuId::new(index.to_string()),
                    shared.tr(key),
                    true,
                    None,
                )),
                None => menu.append(&PredefinedMenuItem::separator()),
            };
            added.map_err(|error| error.to_string())?;
        }
        Ok(menu)
    }

    impl Tray {
        pub fn new(
            shared: &Shared,
            _runtime: &tokio::runtime::Handle,
            report: impl Fn(TrayCommand) + Send + Sync + 'static,
        ) -> Result<Self, String> {
            let handler = move |event: MenuEvent| {
                let chosen = event
                    .id
                    .0
                    .parse::<usize>()
                    .ok()
                    .and_then(|index| *MENU.get(index)?);
                if let Some((command, _)) = chosen {
                    report(command);
                }
            };
            MenuEvent::set_event_handler(Some(std::sync::Arc::new(handler)));
            let icon = TrayIconBuilder::new()
                .with_icon(icon(shared)?)
                .with_tooltip(shared.tr("tray.tooltip"))
                .with_menu(Box::new(menu(shared)?))
                .with_menu_on_left_click(false)
                .build()
                .map_err(|error| error.to_string())?;
            Ok(Self { icon })
        }

        /// Follows a change of language or colour.
        pub fn update(&mut self, shared: &Shared) {
            match menu(shared) {
                Ok(menu) => self.icon.set_menu(Some(Box::new(menu))),
                Err(error) => log::warn!("the tray menu could not be rebuilt: {error}"),
            }
            if let Err(error) = icon(shared).and_then(|icon| {
                self.icon
                    .set_icon(Some(icon))
                    .map_err(|error| error.to_string())
            }) {
                log::warn!("the tray icon could not be changed: {error}");
            }
        }
    }
}

#[cfg(target_os = "linux")]
#[path = "tray_linux.rs"]
mod imp;

pub use imp::Tray;
