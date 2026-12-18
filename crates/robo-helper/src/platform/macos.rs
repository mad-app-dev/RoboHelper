//! macOS. Watching input, sending keys and photographing the screen each need the user's
//! permission, given in System Settings.

use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::atomic::{AtomicPtr, Ordering};

use core_foundation::base::TCFType as _;
use core_foundation::runloop::{kCFRunLoopCommonModes, CFRunLoop};
use core_graphics::event::{
    CGEvent, CGEventFlags, CGEventTap, CGEventTapLocation, CGEventTapOptions, CGEventTapPlacement,
    CGEventType, CallbackResult, EventField,
};
use core_graphics::event_source::{CGEventSource, CGEventSourceStateID};
use objc2_app_kit::{
    NSApplicationActivationOptions, NSPasteboard, NSRunningApplication, NSWorkspace,
};
use robo_core::input::RawEvent;
use robo_core::keys::{self, modifier, KeyCode};
use robo_core::region::{Rect, Screen};

#[path = "unix.rs"]
mod unix;
pub use unix::{protect, reveal, single_instance};

/// Marks the keystrokes this application sends, so its own hook passes them by.
const OWN_INPUT: i64 = 0x524F_424F;
const AGENT: &str = "app.robohelper";

/// The bits of the event flags that tell the two sides of a modifier apart.
const DEVICE_MODIFIERS: [(u64, u32); 8] = [
    (0x0000_0001, modifier::CTRL_L),
    (0x0000_0002, modifier::SHIFT_L),
    (0x0000_0004, modifier::SHIFT_R),
    (0x0000_0008, modifier::META_L),
    (0x0000_0010, modifier::META_R),
    (0x0000_0020, modifier::ALT_L),
    (0x0000_0040, modifier::ALT_R),
    (0x0000_2000, modifier::CTRL_R),
];

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGEventTapEnable(tap: *const c_void, enable: bool);
    fn CGEventSourceFlagsState(state: i32) -> u64;
    fn CGPreflightListenEventAccess() -> bool;
    fn CGRequestListenEventAccess() -> bool;
    fn CGPreflightPostEventAccess() -> bool;
    fn CGRequestPostEventAccess() -> bool;
    fn CGPreflightScreenCaptureAccess() -> bool;
    fn CGRequestScreenCaptureAccess() -> bool;
}

fn mask_of(flags: u64) -> u32 {
    DEVICE_MODIFIERS
        .iter()
        .filter(|(bit, _)| flags & bit != 0)
        .fold(0, |mask, (_, own)| mask | own)
}

pub fn held_modifiers() -> Option<u32> {
    // SAFETY: takes a state id (1: the hardware's) and returns flags.
    Some(mask_of(unsafe { CGEventSourceFlagsState(1) }))
}

fn translate(kind: CGEventType, event: &CGEvent) -> Option<RawEvent> {
    if event.get_integer_value_field(EventField::EVENT_SOURCE_USER_DATA) == OWN_INPUT {
        return None;
    }
    let location = event.location();
    let (x, y) = (location.x.round() as i32, location.y.round() as i32);
    let button = |left, down| RawEvent::Button { left, down, x, y };
    let key = |down: Option<bool>| {
        let code = event.get_integer_value_field(EventField::KEYBOARD_EVENT_KEYCODE);
        let code = keys::from_mac(code as u16);
        let held = mask_of(event.get_flags().bits());
        RawEvent::Key {
            code,
            down: down.unwrap_or(held & keys::modifier_of(code) != 0),
            held: Some(held),
        }
    };
    match kind {
        CGEventType::KeyDown => Some(key(Some(true))),
        CGEventType::KeyUp => Some(key(Some(false))),
        CGEventType::FlagsChanged => Some(key(None)),
        CGEventType::LeftMouseDown => Some(button(true, true)),
        CGEventType::LeftMouseUp => Some(button(true, false)),
        CGEventType::RightMouseDown => Some(button(false, true)),
        CGEventType::RightMouseUp => Some(button(false, false)),
        CGEventType::MouseMoved => Some(RawEvent::Move { x, y }),
        _ => None,
    }
}

/// Asks for the permissions not yet given; the system shows its own prompts.
fn request_permissions() -> bool {
    // SAFETY: these take no arguments.
    unsafe {
        if !CGPreflightScreenCaptureAccess() {
            CGRequestScreenCaptureAccess();
        }
        let post = CGPreflightPostEventAccess() || CGRequestPostEventAccess();
        let listen = CGPreflightListenEventAccess() || CGRequestListenEventAccess();
        post && listen
    }
}

pub fn start_hook(sink: impl Fn(RawEvent) + Send + Sync + 'static) -> Result<(), String> {
    if !request_permissions() {
        return Err("the permissions to watch and send input are missing".into());
    }
    let (report, installed) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .name("input-hook".into())
        .spawn(move || {
            static PORT: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
            let tap = CGEventTap::new(
                CGEventTapLocation::HID,
                CGEventTapPlacement::HeadInsertEventTap,
                CGEventTapOptions::ListenOnly,
                vec![
                    CGEventType::KeyDown,
                    CGEventType::KeyUp,
                    CGEventType::FlagsChanged,
                    CGEventType::LeftMouseDown,
                    CGEventType::LeftMouseUp,
                    CGEventType::RightMouseDown,
                    CGEventType::RightMouseUp,
                    CGEventType::MouseMoved,
                ],
                move |_, kind, event| {
                    // The system switches off a tap that was too slow.
                    if matches!(
                        kind,
                        CGEventType::TapDisabledByTimeout | CGEventType::TapDisabledByUserInput
                    ) {
                        let port = PORT.load(Ordering::Relaxed);
                        if !port.is_null() {
                            // SAFETY: the tap lives as long as this thread.
                            unsafe { CGEventTapEnable(port, true) };
                        }
                    } else if let Some(event) = translate(kind, event) {
                        sink(event);
                    }
                    CallbackResult::Keep
                },
            );
            let Ok(tap) = tap else {
                let _ = report.send(false);
                return;
            };
            let Ok(source) = tap.mach_port().create_runloop_source(0) else {
                let _ = report.send(false);
                return;
            };
            PORT.store(
                tap.mach_port().as_concrete_TypeRef() as *mut c_void,
                Ordering::Relaxed,
            );
            // SAFETY: a constant of CoreFoundation.
            CFRunLoop::get_current().add_source(&source, unsafe { kCFRunLoopCommonModes });
            tap.enable();
            let _ = report.send(true);
            CFRunLoop::run_current();
        })
        .map_err(|error| error.to_string())?;
    match installed.recv() {
        Ok(true) => Ok(()),
        _ => Err("the event tap could not be created".into()),
    }
}

fn source() -> Option<CGEventSource> {
    CGEventSource::new(CGEventSourceStateID::HIDSystemState).ok()
}

pub fn pointer() -> (i32, i32) {
    source()
        .and_then(|source| CGEvent::new(source).ok())
        .map_or((0, 0), |event| {
            let location = event.location();
            (location.x.round() as i32, location.y.round() as i32)
        })
}

/// The desktop is measured in points, the pictures in pixels.
pub fn screens() -> Result<Vec<Screen>, String> {
    let monitors = xcap::Monitor::all().map_err(|error| error.to_string())?;
    monitors
        .iter()
        .map(|monitor| {
            let read = || -> xcap::XCapResult<Screen> {
                Ok(Screen {
                    bounds: Rect::new(
                        monitor.x()?,
                        monitor.y()?,
                        monitor.width()? as i32,
                        monitor.height()? as i32,
                    ),
                    shot: monitor.capture_image()?,
                })
            };
            read().map_err(|error| error.to_string())
        })
        .collect()
}

pub fn work_area(_point: (i32, i32)) -> Option<Rect> {
    None
}

/// The process the user is working in.
pub fn foreground() -> u64 {
    NSWorkspace::sharedWorkspace()
        .frontmostApplication()
        .map_or(0, |application| {
            application.processIdentifier().max(0) as u64
        })
}

pub fn activate(process: u64) {
    let Ok(process) = i32::try_from(process) else {
        return;
    };
    if let Some(application) =
        NSRunningApplication::runningApplicationWithProcessIdentifier(process)
    {
        application.activateWithOptions(NSApplicationActivationOptions::empty());
    }
}

pub fn send_key(code: KeyCode, down: bool, modifiers: u32) {
    let (Some(key), Some(source)) = (keys::to_mac(code), source()) else {
        return;
    };
    let Ok(event) = CGEvent::new_keyboard_event(source, key, down) else {
        return;
    };
    let mut flags = CGEventFlags::empty();
    if modifiers & (modifier::META_L | modifier::META_R) != 0 {
        flags |= CGEventFlags::CGEventFlagCommand;
    }
    event.set_flags(flags);
    event.set_integer_value_field(EventField::EVENT_SOURCE_USER_DATA, OWN_INPUT);
    event.post(CGEventTapLocation::HID);
}

pub fn neutralise_menu_key() {}

pub fn clipboard_sequence() -> Option<u64> {
    u64::try_from(NSPasteboard::generalPasteboard().changeCount()).ok()
}

pub fn fullscreen_game() -> bool {
    false
}

fn agent_file() -> Option<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME")?);
    Some(home.join(format!("Library/LaunchAgents/{AGENT}.plist")))
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// The program's path, as it stands in the agent's description.
pub fn autostart_command() -> Option<String> {
    let executable = std::env::current_exe().ok()?;
    Some(escape(&executable.display().to_string()))
}

pub fn autostart_read() -> Option<String> {
    let plist = std::fs::read_to_string(agent_file()?).ok()?;
    let (_, rest) = plist.split_once("<key>ProgramArguments</key>")?;
    let (_, rest) = rest.split_once("<string>")?;
    rest.split_once("</string>")
        .map(|(path, _)| path.to_string())
}

pub fn autostart_write(command: Option<&str>) -> std::io::Result<()> {
    let file = agent_file().ok_or(std::io::ErrorKind::NotFound)?;
    match command {
        Some(command) => {
            if let Some(parent) = file.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let plist = format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
                 <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \
                 \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
                 <plist version=\"1.0\"><dict>\n\
                 <key>Label</key><string>{AGENT}</string>\n\
                 <key>ProgramArguments</key><array><string>{command}</string></array>\n\
                 <key>RunAtLoad</key><true/>\n\
                 </dict></plist>\n"
            );
            std::fs::write(file, plist)
        }
        None => match std::fs::remove_file(file) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        },
    }
}
