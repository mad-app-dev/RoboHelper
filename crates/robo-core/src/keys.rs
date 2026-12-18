//! Key codes. They are the codes the stored settings hold, mostly PC scan codes (set 1,
//! extended ones prefixed), and each platform translates its own codes into them.

/// A key, independent of the platform.
pub type KeyCode = u16;

pub const UNDEFINED: KeyCode = 0;
pub const ESCAPE: KeyCode = 0x01;
pub const C: KeyCode = 0x2E;
pub const V: KeyCode = 0x2F;
pub const Q: KeyCode = 0x10;
pub const W: KeyCode = 0x11;
pub const LEFT_CTRL: KeyCode = 0x1D;
pub const LEFT_SHIFT: KeyCode = 0x2A;
pub const RIGHT_SHIFT: KeyCode = 0x36;
pub const LEFT_ALT: KeyCode = 0x38;
pub const RIGHT_CTRL: KeyCode = 0xE01D;
pub const RIGHT_ALT: KeyCode = 0xE038;
pub const LEFT_META: KeyCode = 0x0E5B;
pub const RIGHT_META: KeyCode = 0x0E5C;
pub const ARROW_RIGHT: KeyCode = 0xE04D;

/// Bits of a modifier mask.
pub mod modifier {
    pub const SHIFT_L: u32 = 1;
    pub const CTRL_L: u32 = 2;
    pub const META_L: u32 = 4;
    pub const ALT_L: u32 = 8;
    pub const SHIFT_R: u32 = 16;
    pub const CTRL_R: u32 = 32;
    pub const META_R: u32 = 64;
    pub const ALT_R: u32 = 128;
    pub const ALL: u32 = 0xFF;
}

/// The mask bit of a modifier key, zero for any other key.
pub fn modifier_of(key: KeyCode) -> u32 {
    match key {
        LEFT_SHIFT => modifier::SHIFT_L,
        RIGHT_SHIFT => modifier::SHIFT_R,
        LEFT_CTRL => modifier::CTRL_L,
        RIGHT_CTRL => modifier::CTRL_R,
        LEFT_ALT => modifier::ALT_L,
        RIGHT_ALT => modifier::ALT_R,
        LEFT_META => modifier::META_L,
        RIGHT_META => modifier::META_R,
        _ => 0,
    }
}

/// Keys that have a name, as (code, name, evdev code, macOS virtual key).
/// `u16::MAX` marks a key the platform does not have.
const NONE: u16 = u16::MAX;
#[rustfmt::skip]
const TABLE: &[(KeyCode, &str, u16, u16)] = &[
    (0x01, "Escape", 1, 53),
    (0x02, "1", 2, 18), (0x03, "2", 3, 19), (0x04, "3", 4, 20), (0x05, "4", 5, 21),
    (0x06, "5", 6, 23), (0x07, "6", 7, 22), (0x08, "7", 8, 26), (0x09, "8", 9, 28),
    (0x0A, "9", 10, 25), (0x0B, "0", 11, 29),
    (0x0C, "Minus", 12, 27), (0x0D, "Equals", 13, 24), (0x0E, "Backspace", 14, 51),
    (0x0F, "Tab", 15, 48),
    (0x10, "Q", 16, 12), (0x11, "W", 17, 13), (0x12, "E", 18, 14), (0x13, "R", 19, 15),
    (0x14, "T", 20, 17), (0x15, "Y", 21, 16), (0x16, "U", 22, 32), (0x17, "I", 23, 34),
    (0x18, "O", 24, 31), (0x19, "P", 25, 35),
    (0x1A, "[", 26, 33), (0x1B, "]", 27, 30), (0x1C, "Enter", 28, 36),
    (0x1D, "Ctrl", 29, 59),
    (0x1E, "A", 30, 0), (0x1F, "S", 31, 1), (0x20, "D", 32, 2), (0x21, "F", 33, 3),
    (0x22, "G", 34, 5), (0x23, "H", 35, 4), (0x24, "J", 36, 38), (0x25, "K", 37, 40),
    (0x26, "L", 38, 37),
    (0x27, ";", 39, 41), (0x28, "'", 40, 39), (0x29, "`", 41, 50),
    (0x2A, "Shift", 42, 56), (0x2B, "\\", 43, 42),
    (0x2C, "Z", 44, 6), (0x2D, "X", 45, 7), (0x2E, "C", 46, 8), (0x2F, "V", 47, 9),
    (0x30, "B", 48, 11), (0x31, "N", 49, 45), (0x32, "M", 50, 46),
    (0x33, ",", 51, 43), (0x34, ".", 52, 47), (0x35, "/", 53, 44),
    (0x36, "Right Shift", 54, 60),
    (0x37, "NumPad *", 55, 67), (0x38, "Alt", 56, 58), (0x39, "Space", 57, 49),
    (0x3A, "Caps Lock", 58, 57),
    (0x3B, "F1", 59, 122), (0x3C, "F2", 60, 120), (0x3D, "F3", 61, 99),
    (0x3E, "F4", 62, 118), (0x3F, "F5", 63, 96), (0x40, "F6", 64, 97),
    (0x41, "F7", 65, 98), (0x42, "F8", 66, 100), (0x43, "F9", 67, 101),
    (0x44, "F10", 68, 109),
    (0x45, "Num Lock", 69, 71), (0x46, "Scroll Lock", 70, NONE),
    (0x47, "NumPad 7", 71, 89), (0x48, "NumPad 8", 72, 91), (0x49, "NumPad 9", 73, 92),
    (0x4A, "NumPad -", 74, 78), (0x4B, "NumPad 4", 75, 86), (0x4C, "NumPad 5", 76, 87),
    (0x4D, "NumPad 6", 77, 88), (0x4E, "NumPad +", 78, 69), (0x4F, "NumPad 1", 79, 83),
    (0x50, "NumPad 2", 80, 84), (0x51, "NumPad 3", 81, 85), (0x52, "NumPad 0", 82, 82),
    (0x53, "NumPad .", 83, 65),
    (0x56, "<>", 86, 10),
    (0x57, "F11", 87, 103), (0x58, "F12", 88, 111),
    (0x5B, "F13", 183, 105), (0x5C, "F14", 184, 107), (0x5D, "F15", 185, 113),
    (0x63, "F16", 186, 106), (0x64, "F17", 187, 64), (0x65, "F18", 188, 79),
    (0x66, "F19", 189, 80), (0x67, "F20", 190, 90), (0x68, "F21", 191, NONE),
    (0x69, "F22", 192, NONE), (0x6A, "F23", 193, NONE), (0x6B, "F24", 194, NONE),
    (0x0E1C, "NumPad Enter", 96, 76), (0xE01D, "Right Ctrl", 97, 62),
    (0x0E35, "NumPad /", 98, 75), (0x0E37, "Print Screen", 99, NONE),
    (0xE038, "Right Alt", 100, 61),
    (0x0E47, "Home", 102, 115), (0xE048, "Up", 103, 126), (0x0E49, "Page Up", 104, 116),
    (0xE04B, "Left", 105, 123), (0xE04D, "Right", 106, 124), (0x0E4F, "End", 107, 119),
    (0xE050, "Down", 108, 125), (0x0E51, "Page Down", 109, 121),
    (0x0E52, "Insert", 110, 114), (0x0E53, "Delete", 111, 117),
    (0x0E45, "Pause", 119, NONE),
    (0x0E5B, "Meta", 125, 55), (0x0E5C, "Right Meta", 126, 54),
    (0x0E5D, "Menu", 127, 110),
];

/// The name shown for a key.
pub fn name(key: KeyCode) -> String {
    TABLE
        .iter()
        .find(|entry| entry.0 == key)
        .map_or_else(|| format!("Key {key:#X}"), |entry| entry.1.to_string())
}

/// From a Linux input event code (an X11 key code minus 8).
pub fn from_evdev(code: u32) -> KeyCode {
    TABLE
        .iter()
        .find(|entry| u32::from(entry.2) == code)
        .map_or(UNDEFINED, |entry| entry.0)
}

/// The Linux input event code of a key.
pub fn to_evdev(key: KeyCode) -> Option<u8> {
    TABLE
        .iter()
        .find(|entry| entry.0 == key)
        .and_then(|entry| u8::try_from(entry.2).ok())
}

/// From a macOS virtual key code.
pub fn from_mac(code: u16) -> KeyCode {
    TABLE
        .iter()
        .find(|entry| entry.3 == code && code != NONE)
        .map_or(UNDEFINED, |entry| entry.0)
}

/// The macOS virtual key code of a key.
pub fn to_mac(key: KeyCode) -> Option<u16> {
    TABLE
        .iter()
        .find(|entry| entry.0 == key)
        .map(|entry| entry.3)
        .filter(|&code| code != NONE)
}

/// From a Windows scan code and its "extended" flag.
pub fn from_windows(scan: u32, extended: bool) -> KeyCode {
    let scan = scan as u16 & 0xFF;
    if !extended {
        // Where the scan code is not the stored one.
        return match scan {
            // Pause reports the scan code of Num Lock without the flag.
            0x45 => 0x0E45,
            // Print Screen with Alt held.
            0x54 => 0x0E37,
            // F13 to F24.
            0x64..=0x66 => scan - 0x09,
            0x67..=0x6E => scan - 0x04,
            0x76 => 0x6B,
            _ => scan,
        };
    }
    match scan {
        0x1D => RIGHT_CTRL,
        0x38 => RIGHT_ALT,
        0x48 => 0xE048,
        0x4B => 0xE04B,
        0x4D => ARROW_RIGHT,
        0x50 => 0xE050,
        0x45 => 0x45,
        // Some layouts and injectors flag the right Shift as extended.
        0x36 => RIGHT_SHIFT,
        _ => 0x0E00 | scan,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_and_platform_codes_are_unique() {
        for (at, entry) in TABLE.iter().enumerate() {
            for other in &TABLE[at + 1..] {
                assert_ne!(entry.0, other.0, "{}", entry.1);
                assert_ne!(entry.2, other.2, "{}", entry.1);
                assert!(entry.3 == NONE || entry.3 != other.3, "{}", entry.1);
            }
        }
    }

    #[test]
    fn every_platform_reads_the_same_keys() {
        assert_eq!(from_evdev(16), Q);
        assert_eq!(from_mac(12), Q);
        assert_eq!(from_windows(0x10, false), Q);
        assert_eq!(from_evdev(97), RIGHT_CTRL);
        assert_eq!(from_windows(0x1D, true), RIGHT_CTRL);
        assert_eq!(from_windows(0x52, true), 0x0E52);
        assert_eq!(from_windows(0x52, false), 0x52);
        assert_eq!(from_evdev(9999), UNDEFINED);
        assert_eq!(to_evdev(C), Some(46));
        assert_eq!(to_mac(V), Some(9));
        assert_eq!(to_mac(0x46), None);
    }

    #[test]
    fn windows_scan_codes_become_the_stored_codes() {
        let scans = (0x64..=0x6E).chain([0x76]);
        for (scan, number) in scans.zip(13..) {
            assert_eq!(name(from_windows(scan, false)), format!("F{number}"));
        }
        assert_eq!(name(from_windows(0x45, false)), "Pause");
        assert_eq!(name(from_windows(0x45, true)), "Num Lock");
        assert_eq!(name(from_windows(0x54, false)), "Print Screen");
        assert_eq!(from_evdev(185), from_windows(0x66, false));
        assert_eq!(from_mac(113), from_windows(0x66, false));
    }

    #[test]
    fn names_keys() {
        assert_eq!(name(Q), "Q");
        assert_eq!(name(0x7F), "Key 0x7F");
    }
}
