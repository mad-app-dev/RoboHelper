//! The StatusNotifierItem of Linux desktops. GNOME shows it with the AppIndicator
//! extension, which Ubuntu ships enabled.

use std::sync::Arc;

use ksni::menu::StandardItem;
use ksni::{MenuItem, TrayMethods as _};
use tokio::runtime::Handle;

use super::{Shared, TrayCommand, MENU};
use crate::theme;

const SIZE: u32 = 32;

struct Item {
    title: String,
    /// ARGB, as the protocol wants it.
    pixels: Vec<u8>,
    /// Labels in the order of the menu.
    entries: Vec<Option<(TrayCommand, String)>>,
    report: Arc<dyn Fn(TrayCommand) + Send + Sync>,
}

fn pixels(shared: &Shared) -> Vec<u8> {
    let mut pixels = theme::app_icon(shared.settings.tray_icon_color, SIZE);
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.rotate_right(1);
    }
    pixels
}

fn entries(shared: &Shared) -> Vec<Option<(TrayCommand, String)>> {
    MENU.iter()
        .map(|entry| entry.map(|(command, key)| (command, shared.tr(key))))
        .collect()
}

impl ksni::Tray for Item {
    fn id(&self) -> String {
        "robohelper".into()
    }

    fn title(&self) -> String {
        self.title.clone()
    }

    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        vec![ksni::Icon {
            width: SIZE as i32,
            height: SIZE as i32,
            data: self.pixels.clone(),
        }]
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        self.entries
            .iter()
            .map(|entry| match entry {
                Some((command, label)) => {
                    let command = *command;
                    StandardItem {
                        label: label.clone(),
                        activate: Box::new(move |item: &mut Item| (item.report)(command)),
                        ..Default::default()
                    }
                    .into()
                }
                None => MenuItem::Separator,
            })
            .collect()
    }
}

pub struct Tray {
    handle: ksni::Handle<Item>,
    runtime: Handle,
}

impl Tray {
    pub fn new(
        shared: &Shared,
        runtime: &Handle,
        report: impl Fn(TrayCommand) + Send + Sync + 'static,
    ) -> Result<Self, String> {
        let item = Item {
            title: shared.tr("tray.tooltip"),
            pixels: pixels(shared),
            entries: entries(shared),
            report: Arc::new(report),
        };
        // At login the panel that shows tray icons may start after this program does.
        let handle = runtime
            .block_on(item.assume_sni_available(true).spawn())
            .map_err(|error| error.to_string())?;
        Ok(Self {
            handle,
            runtime: runtime.clone(),
        })
    }

    pub fn update(&mut self, shared: &Shared) {
        let (title, pixels, entries) = (shared.tr("tray.tooltip"), pixels(shared), entries(shared));
        self.runtime.block_on(self.handle.update(|item| {
            item.title = title;
            item.pixels = pixels;
            item.entries = entries;
        }));
    }
}
