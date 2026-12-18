use std::sync::OnceLock;

use raw_window_handle::{HasWindowHandle as _, RawWindowHandle};
use robo_core::input::RawEvent;
use robo_core::keys::{self, modifier, KeyCode};
use robo_core::region::{Rect, Screen};
use windows_sys::Win32::Foundation::{
    GetLastError, LocalFree, ERROR_ALREADY_EXISTS, LPARAM, LRESULT, POINT, WPARAM,
};
use windows_sys::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_TRANSITIONS_FORCEDISABLED};
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows_sys::Win32::Security::Cryptography::{
    CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
};
use windows_sys::Win32::System::DataExchange::GetClipboardSequenceNumber;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, MapVirtualKeyW, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT,
    KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, MAPVK_VK_TO_VSC_EX, VK_CONTROL, VK_LCONTROL, VK_LMENU,
    VK_LSHIFT, VK_LWIN, VK_RCONTROL, VK_RIGHT, VK_RMENU, VK_RSHIFT, VK_RWIN,
};
use windows_sys::Win32::UI::Shell::{SHQueryUserNotificationState, QUNS_RUNNING_D3D_FULL_SCREEN};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetCursorPos, GetForegroundWindow, GetMessageW, SetForegroundWindow,
    SetWindowsHookExW, KBDLLHOOKSTRUCT, LLKHF_EXTENDED, MSG, MSLLHOOKSTRUCT, WH_KEYBOARD_LL,
    WH_MOUSE_LL, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_RBUTTONDOWN,
    WM_RBUTTONUP, WM_SYSKEYDOWN,
};
use winit::window::Window;

/// Marks the keystrokes this application sends, so its own hook passes them by.
const OWN_INPUT: usize = 0x524F_424F;
/// Mixed into the encryption, so that the stored keys are tied to this application.
const ENTROPY: &[u8] = b"RoboHelper/service-keys/v1";
const PROTECTED: &str = "dpapi:";
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_VALUE: &str = "RoboHelper";

type Sink = Box<dyn Fn(RawEvent) + Send + Sync>;
static SINK: OnceLock<Sink> = OnceLock::new();

fn emit(event: RawEvent) {
    if let Some(sink) = SINK.get() {
        sink(event);
    }
}

const MODIFIER_KEYS: [(u16, u32); 8] = [
    (VK_LSHIFT, modifier::SHIFT_L),
    (VK_RSHIFT, modifier::SHIFT_R),
    (VK_LCONTROL, modifier::CTRL_L),
    (VK_RCONTROL, modifier::CTRL_R),
    (VK_LMENU, modifier::ALT_L),
    (VK_RMENU, modifier::ALT_R),
    (VK_LWIN, modifier::META_L),
    (VK_RWIN, modifier::META_R),
];

/// The modifiers the system says are down right now.
pub fn held_modifiers() -> Option<u32> {
    Some(
        MODIFIER_KEYS
            .iter()
            // SAFETY: takes a virtual key code and touches no memory of ours. Only the
            // high bit means "down now".
            .filter(|(key, _)| unsafe { GetAsyncKeyState(i32::from(*key)) } < 0)
            .fold(0, |mask, (_, bit)| mask | bit),
    )
}

unsafe extern "system" fn keyboard_hook(code: i32, message: WPARAM, data: LPARAM) -> LRESULT {
    if code >= 0 {
        // SAFETY: for this hook `data` points at a KBDLLHOOKSTRUCT during the call.
        let event = unsafe { &*(data as *const KBDLLHOOKSTRUCT) };
        if event.dwExtraInfo != OWN_INPUT {
            let mut scan = event.scanCode;
            let mut extended = event.flags & LLKHF_EXTENDED != 0;
            // Some programs inject a virtual key without a scan code.
            if scan == 0 {
                // SAFETY: a pure lookup.
                let mapped = unsafe { MapVirtualKeyW(event.vkCode, MAPVK_VK_TO_VSC_EX) };
                scan = mapped & 0xFF;
                extended |= mapped >> 8 == 0xE0;
            }
            let message = message as u32;
            emit(RawEvent::Key {
                code: keys::from_windows(scan, extended),
                down: message == WM_KEYDOWN || message == WM_SYSKEYDOWN,
                held: held_modifiers(),
            });
        }
    }
    // SAFETY: passes the arguments on as received.
    unsafe { CallNextHookEx(std::ptr::null_mut(), code, message, data) }
}

unsafe extern "system" fn mouse_hook(code: i32, message: WPARAM, data: LPARAM) -> LRESULT {
    if code >= 0 {
        // SAFETY: for this hook `data` points at a MSLLHOOKSTRUCT during the call.
        let event = unsafe { &*(data as *const MSLLHOOKSTRUCT) };
        let (x, y) = (event.pt.x, event.pt.y);
        let button = |left, down| RawEvent::Button { left, down, x, y };
        match message as u32 {
            WM_MOUSEMOVE => emit(RawEvent::Move { x, y }),
            WM_LBUTTONDOWN => emit(button(true, true)),
            WM_LBUTTONUP => emit(button(true, false)),
            WM_RBUTTONDOWN => emit(button(false, true)),
            WM_RBUTTONUP => emit(button(false, false)),
            _ => {}
        }
    }
    // SAFETY: passes the arguments on as received.
    unsafe { CallNextHookEx(std::ptr::null_mut(), code, message, data) }
}

/// Watches the keyboard and the mouse from a thread of its own.
pub fn start_hook(sink: impl Fn(RawEvent) + Send + Sync + 'static) -> Result<(), String> {
    SINK.set(Box::new(sink))
        .map_err(|_| "the hook is already installed".to_string())?;
    let (report, installed) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .name("input-hook".into())
        .spawn(move || {
            // SAFETY: the callbacks have the required signature and live for the whole
            // process; low level hooks are called on this thread while it pumps messages.
            unsafe {
                let module = GetModuleHandleW(std::ptr::null());
                let keyboard = SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_hook), module, 0);
                let mouse = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_hook), module, 0);
                let ok = !keyboard.is_null() && !mouse.is_null();
                let _ = report.send(if ok { 0 } else { GetLastError() });
                if ok {
                    let mut message: MSG = std::mem::zeroed();
                    while GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) > 0 {}
                }
            }
        })
        .map_err(|error| error.to_string())?;
    match installed.recv() {
        Ok(0) => Ok(()),
        Ok(code) => Err(format!("error {code}")),
        Err(error) => Err(error.to_string()),
    }
}

pub fn pointer() -> (i32, i32) {
    let mut point = POINT { x: 0, y: 0 };
    // SAFETY: writes into the point passed to it.
    unsafe { GetCursorPos(&mut point) };
    (point.x, point.y)
}

/// The part of the monitor at the point that the taskbar leaves free.
pub fn work_area(point: (i32, i32)) -> Option<Rect> {
    let point = POINT {
        x: point.0,
        y: point.1,
    };
    // SAFETY: the structure is sized as declared and only written by the call.
    unsafe {
        let monitor = MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST);
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(monitor, &mut info) == 0 {
            return None;
        }
        let area = info.rcWork;
        Some(Rect::new(
            area.left,
            area.top,
            area.right - area.left,
            area.bottom - area.top,
        ))
    }
}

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

/// Turns off the animations the desktop plays when a window appears and closes.
pub fn without_animation(window: &Window) {
    let Ok(handle) = window.window_handle() else {
        return;
    };
    let RawWindowHandle::Win32(handle) = handle.as_raw() else {
        return;
    };
    let disabled: i32 = 1;
    // SAFETY: the handle belongs to a window that exists, and the value is read during
    // the call with the size given.
    unsafe {
        DwmSetWindowAttribute(
            handle.hwnd.get() as _,
            DWMWA_TRANSITIONS_FORCEDISABLED as u32,
            std::ptr::from_ref(&disabled).cast(),
            std::mem::size_of::<i32>() as u32,
        )
    };
}

/// The window the user is working in.
pub fn foreground() -> u64 {
    // SAFETY: returns a handle or null, nothing else.
    unsafe { GetForegroundWindow() as u64 }
}

pub fn activate(window: u64) {
    if window != 0 {
        // SAFETY: a stale handle is rejected by the system.
        unsafe { SetForegroundWindow(window as usize as _) };
    }
}

fn virtual_key(code: KeyCode) -> Option<(u16, bool)> {
    Some(match code {
        // Letters go as virtual keys, so that Ctrl+C means that on every layout.
        keys::C => (u16::from(b'C'), false),
        keys::V => (u16::from(b'V'), false),
        keys::ARROW_RIGHT => (VK_RIGHT, true),
        keys::LEFT_CTRL => (VK_CONTROL, false),
        keys::RIGHT_CTRL => (VK_RCONTROL, true),
        keys::LEFT_SHIFT => (VK_LSHIFT, false),
        keys::RIGHT_SHIFT => (VK_RSHIFT, false),
        keys::LEFT_ALT => (VK_LMENU, false),
        keys::RIGHT_ALT => (VK_RMENU, true),
        keys::LEFT_META => (VK_LWIN, true),
        keys::RIGHT_META => (VK_RWIN, true),
        _ => return None,
    })
}

fn send_virtual(key: u16, extended: bool, down: bool) {
    let mut flags = 0;
    if extended {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    if !down {
        flags |= KEYEVENTF_KEYUP;
    }
    let input = INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: key,
                wScan: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: OWN_INPUT,
            },
        },
    };
    // SAFETY: one initialised INPUT of the declared size.
    unsafe { SendInput(1, &input, std::mem::size_of::<INPUT>() as i32) };
}

/// Presses or releases a key in whatever program is in front.
pub fn send_key(code: KeyCode, down: bool, _modifiers: u32) {
    if let Some((key, extended)) = virtual_key(code) {
        send_virtual(key, extended, down);
    }
}

/// A lone release of Alt opens the menu bar. A keystroke of an unassigned key in between
/// stops that.
pub fn neutralise_menu_key() {
    let alt = modifier::ALT_L | modifier::ALT_R;
    if held_modifiers().is_some_and(|held| held & alt != 0) {
        send_virtual(0xE8, false, true);
        send_virtual(0xE8, false, false);
    }
}

/// Changes with every write to the clipboard, even of the same text.
pub fn clipboard_sequence() -> Option<u64> {
    // SAFETY: takes no arguments.
    let number = unsafe { GetClipboardSequenceNumber() };
    (number != 0).then_some(number.into())
}

/// A game owning the whole screen uses the pointer for its camera.
pub fn fullscreen_game() -> bool {
    let mut state = 0;
    // SAFETY: writes into the integer passed to it.
    let result = unsafe { SHQueryUserNotificationState(&mut state) };
    result == 0 && state == QUNS_RUNNING_D3D_FULL_SCREEN
}

fn blob(bytes: &[u8]) -> CRYPT_INTEGER_BLOB {
    CRYPT_INTEGER_BLOB {
        cbData: bytes.len() as u32,
        pbData: bytes.as_ptr().cast_mut(),
    }
}

/// Runs one of the two DPAPI functions.
fn dpapi(input: &[u8], encrypt: bool) -> Option<Vec<u8>> {
    let data = blob(input);
    let entropy = blob(ENTROPY);
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };
    // SAFETY: the input blobs outlive the call and are only read; the output is allocated
    // by the system, copied out and freed with LocalFree.
    unsafe {
        let ok = if encrypt {
            CryptProtectData(
                &data,
                std::ptr::null(),
                &entropy,
                std::ptr::null(),
                std::ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        } else {
            CryptUnprotectData(
                &data,
                std::ptr::null_mut(),
                &entropy,
                std::ptr::null(),
                std::ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        if ok == 0 || output.pbData.is_null() {
            return None;
        }
        let bytes = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        LocalFree(output.pbData.cast());
        Some(bytes)
    }
}

/// The form a service key is stored in: encrypted for this Windows account.
pub fn protect(_service: &str, plain: &str) -> String {
    use base64::Engine as _;
    if plain.is_empty() {
        return String::new();
    }
    match dpapi(plain.as_bytes(), true) {
        Some(cipher) => format!(
            "{PROTECTED}{}",
            base64::engine::general_purpose::STANDARD.encode(cipher)
        ),
        None => {
            log::error!("a key could not be encrypted and is stored unprotected");
            plain.into()
        }
    }
}

pub fn reveal(_service: &str, stored: &str) -> String {
    use base64::Engine as _;
    let Some(encoded) = stored.strip_prefix(PROTECTED) else {
        return stored.into();
    };
    base64::engine::general_purpose::STANDARD
        .decode(encoded)
        .ok()
        .and_then(|cipher| dpapi(&cipher, false))
        .and_then(|plain| String::from_utf8(plain).ok())
        .unwrap_or_else(|| {
            log::error!("a stored key could not be decrypted and has to be entered again");
            String::new()
        })
}

/// The command that starts the application at logon.
pub fn autostart_command() -> Option<String> {
    let executable = std::env::current_exe().ok()?;
    Some(format!("\"{}\"", executable.display()))
}

/// The registered command. The registry is the source of truth: the user can remove the
/// entry with other tools.
pub fn autostart_read() -> Option<String> {
    let user = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER);
    user.open_subkey(RUN_KEY).ok()?.get_value(RUN_VALUE).ok()
}

pub fn autostart_write(command: Option<&str>) -> std::io::Result<()> {
    let user = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER);
    let (key, _) = user.create_subkey(RUN_KEY)?;
    match command {
        Some(command) => key.set_value(RUN_VALUE, &command),
        None => match key.delete_value(RUN_VALUE) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        },
    }
}

/// `false` when another instance is already running.
pub fn single_instance(
    _command: Option<super::RemoteCommand>,
    _on_command: impl Fn(super::RemoteCommand) + Send + 'static,
) -> bool {
    let name: Vec<u16> = "Local\\RoboHelperSingleInstance\0".encode_utf16().collect();
    // SAFETY: a terminated string; the handle is deliberately kept until the process ends.
    unsafe {
        let handle = CreateMutexW(std::ptr::null(), 0, name.as_ptr());
        !handle.is_null() && GetLastError() != ERROR_ALREADY_EXISTS
    }
}
