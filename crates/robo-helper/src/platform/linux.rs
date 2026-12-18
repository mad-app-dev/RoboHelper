//! X11. Under Wayland the same calls go to XWayland, which only sees its own windows, so
//! the features that need more are switched off there.

use std::path::PathBuf;
use std::sync::OnceLock;

use robo_core::input::RawEvent;
use robo_core::keys::{self, modifier, KeyCode};
use robo_core::region::{Rect, Screen};
use x11rb::connection::Connection;
use x11rb::protocol::randr::ConnectionExt as _;
use x11rb::protocol::xinput::{self, ConnectionExt as _, XIEventMask};
use x11rb::protocol::xproto::{
    AtomEnum, ClientMessageEvent, ConnectionExt as _, EventMask, ImageFormat, KEY_PRESS_EVENT,
    KEY_RELEASE_EVENT,
};
use x11rb::protocol::xtest::ConnectionExt as _;
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;

#[path = "unix.rs"]
mod unix;
pub use unix::{protect, reveal, single_instance};

/// X key codes are Linux input event codes shifted by this.
const X_OFFSET: u32 = 8;
/// XInput's name for "all master devices".
const ALL_MASTERS: u16 = 1;

pub fn is_wayland() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_some()
        || std::env::var("XDG_SESSION_TYPE").is_ok_and(|kind| kind == "wayland")
}

struct Display {
    connection: RustConnection,
    root: u32,
}

fn connect() -> Option<Display> {
    let (connection, screen) = x11rb::connect(None)
        .map_err(|error| log::error!("no X display: {error}"))
        .ok()?;
    let root = connection.setup().roots.get(screen)?.root;
    Some(Display { connection, root })
}

/// The connection for questions and keystrokes; the hook has its own.
fn display() -> Option<&'static Display> {
    static DISPLAY: OnceLock<Option<Display>> = OnceLock::new();
    DISPLAY.get_or_init(connect).as_ref()
}

fn modifiers_down(display: &Display) -> Option<u32> {
    let keymap = display.connection.query_keymap().ok()?.reply().ok()?.keys;
    let down = |key: KeyCode| {
        keys::to_evdev(key).is_some_and(|code| {
            let code = usize::from(code) + X_OFFSET as usize;
            keymap
                .get(code / 8)
                .is_some_and(|byte| byte & (1 << (code % 8)) != 0)
        })
    };
    Some(
        [
            keys::LEFT_SHIFT,
            keys::RIGHT_SHIFT,
            keys::LEFT_CTRL,
            keys::RIGHT_CTRL,
            keys::LEFT_ALT,
            keys::RIGHT_ALT,
            keys::LEFT_META,
            keys::RIGHT_META,
        ]
        .into_iter()
        .filter(|&key| down(key))
        .fold(0, |mask, key| mask | keys::modifier_of(key)),
    )
    .map(|mask| mask & modifier::ALL)
}

pub fn held_modifiers() -> Option<u32> {
    modifiers_down(display()?)
}

fn pointer_of(display: &Display) -> Option<(i32, i32)> {
    let reply = display
        .connection
        .query_pointer(display.root)
        .ok()?
        .reply()
        .ok()?;
    Some((reply.root_x.into(), reply.root_y.into()))
}

pub fn pointer() -> (i32, i32) {
    display().and_then(pointer_of).unwrap_or((0, 0))
}

fn watch(display: &Display, sink: &impl Fn(RawEvent)) {
    let button = |left, down| {
        let (x, y) = pointer_of(display).unwrap_or((0, 0));
        sink(RawEvent::Button { left, down, x, y });
    };
    let key = |detail: u32, down| {
        sink(RawEvent::Key {
            code: keys::from_evdev(detail.saturating_sub(X_OFFSET)),
            down,
            held: modifiers_down(display),
        });
    };
    let movement = || {
        if let Some((x, y)) = pointer_of(display) {
            sink(RawEvent::Move { x, y });
        }
    };
    // Movements arrive far more often than the pointer is worth asking for: those queued
    // together are answered once, with where the pointer ended up.
    let mut moved = false;
    loop {
        let event = match display.connection.poll_for_event() {
            Ok(Some(event)) => event,
            Ok(None) => {
                if std::mem::take(&mut moved) {
                    movement();
                    continue;
                }
                match display.connection.wait_for_event() {
                    Ok(event) => event,
                    Err(error) => {
                        log::error!("the input hook stopped: {error}");
                        return;
                    }
                }
            }
            Err(error) => {
                log::error!("the input hook stopped: {error}");
                return;
            }
        };
        if matches!(event, Event::XinputRawMotion(_)) {
            moved = true;
            continue;
        }
        // The movement came before what follows it.
        if std::mem::take(&mut moved) {
            movement();
        }
        match event {
            Event::XinputRawKeyPress(event) => key(event.detail, true),
            Event::XinputRawKeyRelease(event) => key(event.detail, false),
            // Buttons 4 and up are the wheel.
            Event::XinputRawButtonPress(event) if matches!(event.detail, 1 | 3) => {
                button(event.detail == 1, true);
            }
            Event::XinputRawButtonRelease(event) if matches!(event.detail, 1 | 3) => {
                button(event.detail == 1, false);
            }
            _ => {}
        }
    }
}

/// Listens to the raw events of XInput 2, which reach the root window whoever has the
/// focus.
pub fn start_hook(sink: impl Fn(RawEvent) + Send + Sync + 'static) -> Result<(), String> {
    let display = connect().ok_or("no X display")?;
    let fail = |error: &dyn std::fmt::Display| error.to_string();
    display
        .connection
        .xinput_xi_query_version(2, 2)
        .map_err(|e| fail(&e))?
        .reply()
        .map_err(|e| fail(&e))?;
    let mask = xinput::EventMask {
        deviceid: ALL_MASTERS,
        mask: vec![
            XIEventMask::RAW_KEY_PRESS
                | XIEventMask::RAW_KEY_RELEASE
                | XIEventMask::RAW_BUTTON_PRESS
                | XIEventMask::RAW_BUTTON_RELEASE
                | XIEventMask::RAW_MOTION,
        ],
    };
    display
        .connection
        .xinput_xi_select_events(display.root, &[mask])
        .map_err(|e| fail(&e))?
        .check()
        .map_err(|e| fail(&e))?;
    std::thread::Builder::new()
        .name("input-hook".into())
        .spawn(move || watch(&display, &sink))
        .map_err(|e| fail(&e))?;
    Ok(())
}

fn monitors(display: &Display) -> Result<Vec<Rect>, String> {
    let reply = display
        .connection
        .randr_get_monitors(display.root, true)
        .map_err(|e| e.to_string())?
        .reply()
        .map_err(|e| e.to_string())?;
    Ok(reply
        .monitors
        .iter()
        .map(|m| Rect::new(m.x.into(), m.y.into(), m.width.into(), m.height.into()))
        .collect())
}

fn photograph(display: &Display, bounds: Rect) -> Result<Screen, String> {
    let (width, height) = (bounds.width as u16, bounds.height as u16);
    let reply = display
        .connection
        .get_image(
            ImageFormat::Z_PIXMAP,
            display.root,
            bounds.x as i16,
            bounds.y as i16,
            width,
            height,
            !0,
        )
        .map_err(|e| e.to_string())?
        .reply()
        .map_err(|e| e.to_string())?;
    let size = usize::from(width) * usize::from(height) * 4;
    if reply.data.len() < size {
        return Err(format!("unsupported screen depth {}", reply.depth));
    }
    // Blue, green, red and an unused byte.
    let mut pixels = Vec::with_capacity(size);
    for pixel in reply.data[..size].as_chunks::<4>().0 {
        pixels.extend_from_slice(&[pixel[2], pixel[1], pixel[0], 255]);
    }
    let shot = image::RgbaImage::from_raw(width.into(), height.into(), pixels)
        .ok_or("the picture has a wrong size")?;
    Ok(Screen { bounds, shot })
}

pub fn screens() -> Result<Vec<Screen>, String> {
    let display = display().ok_or("no X display")?;
    monitors(display)?
        .into_iter()
        .map(|bounds| photograph(display, bounds))
        .collect()
}

fn atom(display: &Display, name: &str) -> Option<u32> {
    Some(
        display
            .connection
            .intern_atom(false, name.as_bytes())
            .ok()?
            .reply()
            .ok()?
            .atom,
    )
}

fn root_values(display: &Display, name: &str) -> Option<Vec<u32>> {
    let property = atom(display, name)?;
    let reply = display
        .connection
        .get_property(false, display.root, property, AtomEnum::ANY, 0, 64)
        .ok()?
        .reply()
        .ok()?;
    let values = reply.value32()?.collect();
    Some(values)
}

/// The part of the monitor at the point that panels leave free.
pub fn work_area(point: (i32, i32)) -> Option<Rect> {
    let display = display()?;
    let monitor = monitors(display)
        .ok()?
        .into_iter()
        .find(|monitor| monitor.contains(point))?;
    // Of the first desktop; the value covers all monitors together.
    let values = root_values(display, "_NET_WORKAREA")?;
    let [x, y, width, height] = values.get(..4)? else {
        return None;
    };
    let whole = Rect::new(*x as i32, *y as i32, *width as i32, *height as i32);
    monitor.intersection(&whole)
}

pub fn foreground() -> u64 {
    display()
        .and_then(|display| root_values(display, "_NET_ACTIVE_WINDOW"))
        .and_then(|values| values.first().copied())
        .map_or(0, u64::from)
}

pub fn activate(window: u64) {
    let (Some(display), Ok(window)) = (display(), u32::try_from(window)) else {
        return;
    };
    let Some(active) = atom(display, "_NET_ACTIVE_WINDOW") else {
        return;
    };
    if window == 0 {
        return;
    }
    // Source 2: a request on the user's behalf, which window managers honour.
    let event = ClientMessageEvent::new(32, window, active, [2, 0, 0, 0, 0]);
    let mask = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY;
    let _ = display
        .connection
        .send_event(false, display.root, mask, event);
    let _ = display.connection.flush();
}

pub fn send_key(code: KeyCode, down: bool, _modifiers: u32) {
    let (Some(display), Some(evdev)) = (display(), keys::to_evdev(code)) else {
        return;
    };
    let kind = if down {
        KEY_PRESS_EVENT
    } else {
        KEY_RELEASE_EVENT
    };
    let keycode = evdev.saturating_add(X_OFFSET as u8);
    let _ = display
        .connection
        .xtest_fake_input(kind, keycode, 0, x11rb::NONE, 0, 0, 0);
    let _ = display.connection.flush();
}

pub fn neutralise_menu_key() {}

pub fn fullscreen_game() -> bool {
    false
}

/// Lets the user choose a region with the desktop's own tool; the only way to photograph
/// the screen under Wayland. `None` when it was cancelled or failed.
pub async fn portal_capture() -> Option<Vec<u8>> {
    use ashpd::desktop::screenshot::Screenshot;

    let request = Screenshot::request().interactive(true).send().await;
    let shot = request
        .and_then(|request| request.response())
        .map_err(|error| log::info!("no screenshot: {error}"))
        .ok()?;
    let address = url_path(shot.uri().as_str())?;
    let picture = image::open(&address)
        .map_err(|error| log::error!("the screenshot could not be read: {error}"))
        .ok()?;
    // The portal leaves the file for the program to deal with.
    let _ = std::fs::remove_file(&address);
    robo_core::region::encode_png(&picture.to_rgba8()).ok()
}

/// The path of a `file://` address.
fn url_path(address: &str) -> Option<PathBuf> {
    let encoded = address.strip_prefix("file://")?.as_bytes();
    let mut bytes = Vec::with_capacity(encoded.len());
    let mut at = 0;
    while at < encoded.len() {
        let escaped = (encoded[at] == b'%')
            .then(|| encoded.get(at + 1..at + 3))
            .flatten()
            .and_then(|hex| std::str::from_utf8(hex).ok())
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        match escaped {
            Some(byte) => {
                bytes.push(byte);
                at += 3;
            }
            None => {
                bytes.push(encoded[at]);
                at += 1;
            }
        }
    }
    use std::os::unix::ffi::OsStringExt as _;
    Some(std::ffi::OsString::from_vec(bytes).into())
}

fn autostart_file() -> Option<PathBuf> {
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))?;
    Some(config.join("autostart/robohelper.desktop"))
}

pub fn autostart_command() -> Option<String> {
    let executable = std::env::current_exe().ok()?;
    let escaped = executable
        .display()
        .to_string()
        .replace('\\', "\\\\")
        .replace('"', "\\\"");
    Some(format!("\"{escaped}\""))
}

pub fn autostart_read() -> Option<String> {
    let entry = std::fs::read_to_string(autostart_file()?).ok()?;
    entry
        .lines()
        .find_map(|line| line.strip_prefix("Exec="))
        .map(str::to_string)
}

pub fn autostart_write(command: Option<&str>) -> std::io::Result<()> {
    let file = autostart_file().ok_or(std::io::ErrorKind::NotFound)?;
    match command {
        Some(command) => {
            if let Some(parent) = file.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let entry = format!(
                "[Desktop Entry]\nType=Application\nName=RoboHelper\nExec={command}\n\
                 Terminal=false\nX-GNOME-Autostart-enabled=true\n"
            );
            std::fs::write(file, entry)
        }
        None => match std::fs::remove_file(file) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_file_addresses() {
        assert_eq!(
            url_path("file:///tmp/a%20b%2.png"),
            Some(PathBuf::from("/tmp/a b%2.png"))
        );
        assert_eq!(url_path("https://example"), None);
    }
}
