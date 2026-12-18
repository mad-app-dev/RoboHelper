//! The thread that reads and writes other programs' text: it owns the clipboard and sends
//! the keystrokes, which takes waiting that the interface must not do.

use std::sync::mpsc::{channel, Sender};
use std::thread::sleep;
use std::time::{Duration, Instant};

use arboard::{Clipboard, ImageData};
use robo_core::keys::{self, modifier, KeyCode};

use crate::platform;

const POLL: Duration = Duration::from_millis(25);
#[cfg(not(target_os = "linux"))]
const COPY_TIMEOUT: Duration = Duration::from_millis(900);
/// How long to wait for the keys of a shortcut to be let go of.
const RELEASE_WAIT: Duration = Duration::from_millis(120);
/// A modifier held on purpose takes longer to let go of.
const HELD_RELEASE_WAIT: Duration = Duration::from_millis(2000);
const SETTLE: Duration = Duration::from_millis(30);
const FOCUS_WAIT: Duration = Duration::from_millis(220);
const PASTE_WAIT: Duration = Duration::from_millis(500);

pub enum Job {
    /// Read what is selected. `held` when a modifier is expected to still be down.
    Capture {
        held: bool,
        announce_empty: bool,
    },
    /// Put the text where the selection was.
    Insert {
        text: String,
        target: u64,
    },
    /// Drop the selection in the other program.
    Deselect {
        target: u64,
    },
    Copy(String),
}

pub struct Captured {
    pub text: String,
    /// The window the text was selected in.
    pub target: u64,
    pub announce_empty: bool,
}

pub fn start(report: impl Fn(Captured) + Send + 'static) -> Sender<Job> {
    let (sender, jobs) = channel::<Job>();
    let spawned = std::thread::Builder::new()
        .name("clipboard".into())
        .spawn(move || {
            // Kept for the whole run: on X11 the owner serves what it put there.
            let mut clipboard = None;
            for job in jobs {
                if clipboard.is_none() {
                    clipboard = Clipboard::new()
                        .map_err(|error| log::error!("no clipboard: {error}"))
                        .ok();
                }
                let Some(clipboard) = clipboard.as_mut() else {
                    if let Job::Capture { announce_empty, .. } = job {
                        report(Captured {
                            text: String::new(),
                            target: 0,
                            announce_empty,
                        });
                    }
                    continue;
                };
                match job {
                    Job::Capture {
                        held,
                        announce_empty,
                    } => {
                        let target = platform::foreground();
                        let text = capture(clipboard, held);
                        report(Captured {
                            text,
                            target,
                            announce_empty,
                        });
                    }
                    Job::Insert { text, target } => insert(clipboard, text, target),
                    Job::Deselect { target } => {
                        platform::activate(target);
                        sleep(FOCUS_WAIT);
                        tap(keys::ARROW_RIGHT, 0);
                    }
                    Job::Copy(text) => retry(|| clipboard.set_text(text.as_str())),
                }
            }
        });
    if let Err(error) = spawned {
        log::error!("the clipboard thread did not start: {error}");
    }
    sender
}

/// Another program may hold the clipboard for a moment.
fn retry(mut action: impl FnMut() -> Result<(), arboard::Error>) {
    for _ in 0..12 {
        match action() {
            Ok(()) => return,
            Err(arboard::Error::ClipboardOccupied) => sleep(Duration::from_millis(20)),
            Err(error) => {
                log::warn!("the clipboard refused: {error}");
                return;
            }
        }
    }
    log::warn!("the clipboard stayed busy");
}

enum Saved {
    Text(String),
    Image(ImageData<'static>),
    Nothing,
}

fn save(clipboard: &mut Clipboard) -> Saved {
    if let Ok(text) = clipboard.get_text() {
        return Saved::Text(text);
    }
    match clipboard.get_image() {
        Ok(image) => Saved::Image(image),
        Err(_) => Saved::Nothing,
    }
}

fn restore(clipboard: &mut Clipboard, saved: Saved) {
    match saved {
        Saved::Text(text) => retry(|| clipboard.set_text(text.as_str())),
        Saved::Image(image) => retry(|| {
            clipboard.set_image(ImageData {
                width: image.width,
                height: image.height,
                bytes: image.bytes.as_ref().into(),
            })
        }),
        Saved::Nothing => {}
    }
}

/// On Linux what is selected is already offered, without touching the clipboard and
/// without a Ctrl+C that a terminal would take as an interrupt.
#[cfg(target_os = "linux")]
fn capture(clipboard: &mut Clipboard, held: bool) -> String {
    use arboard::{GetExtLinux, LinuxClipboardKind};

    wait_for_release(held);
    clipboard
        .get()
        .clipboard(LinuxClipboardKind::Primary)
        .text()
        .unwrap_or_default()
}

#[cfg(not(target_os = "linux"))]
fn capture(clipboard: &mut Clipboard, held: bool) -> String {
    let saved = save(clipboard);
    release_modifiers(held);
    let before = platform::clipboard_sequence();
    let previous = match &saved {
        Saved::Text(text) => text.clone(),
        _ => String::new(),
    };
    chord(keys::C);
    let started = Instant::now();
    let mut selected = String::new();
    while started.elapsed() < COPY_TIMEOUT {
        sleep(POLL);
        // The system counts writes, which also tells apart a copy of the very text that
        // was there already.
        let written = before.map(|before| platform::clipboard_sequence() != Some(before));
        if written == Some(false) {
            continue;
        }
        match clipboard.get_text() {
            Ok(text) if !text.is_empty() && (written == Some(true) || text != previous) => {
                selected = text;
                break;
            }
            _ => {}
        }
    }
    restore(clipboard, saved);
    selected
}

fn insert(clipboard: &mut Clipboard, text: String, target: u64) {
    platform::activate(target);
    sleep(FOCUS_WAIT);
    let saved = save(clipboard);
    retry(|| clipboard.set_text(text.as_str()));
    release_modifiers(false);
    chord(keys::V);
    sleep(PASTE_WAIT);
    restore(clipboard, saved);
}

fn wait_for_release(held: bool) -> u32 {
    let limit = if held {
        HELD_RELEASE_WAIT
    } else {
        RELEASE_WAIT
    };
    let started = Instant::now();
    loop {
        let down = platform::held_modifiers().unwrap_or(0);
        if down == 0 || started.elapsed() >= limit {
            return down;
        }
        sleep(POLL);
    }
}

/// Lets go of whatever is still held, so that Ctrl+C is not Ctrl+Shift+C.
fn release_modifiers(held: bool) {
    let down = wait_for_release(held);
    if down == 0 {
        return;
    }
    platform::neutralise_menu_key();
    for (bit, key) in [
        (modifier::SHIFT_L, keys::LEFT_SHIFT),
        (modifier::SHIFT_R, keys::RIGHT_SHIFT),
        (modifier::CTRL_L, keys::LEFT_CTRL),
        (modifier::CTRL_R, keys::RIGHT_CTRL),
        (modifier::ALT_L, keys::LEFT_ALT),
        (modifier::ALT_R, keys::RIGHT_ALT),
        (modifier::META_L, keys::LEFT_META),
        (modifier::META_R, keys::RIGHT_META),
    ] {
        if down & bit != 0 {
            platform::send_key(key, false, 0);
        }
    }
    sleep(SETTLE);
}

fn tap(key: KeyCode, modifiers: u32) {
    platform::send_key(key, true, modifiers);
    platform::send_key(key, false, modifiers);
}

/// The key with the system's command modifier: Cmd on macOS, Ctrl elsewhere.
fn chord(key: KeyCode) {
    let (command, bit) = if cfg!(target_os = "macos") {
        (keys::LEFT_META, modifier::META_L)
    } else {
        (keys::LEFT_CTRL, modifier::CTRL_L)
    };
    platform::send_key(command, true, bit);
    tap(key, bit);
    platform::send_key(command, false, 0);
}
