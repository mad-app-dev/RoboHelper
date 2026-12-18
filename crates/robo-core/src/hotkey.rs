//! A keyboard shortcut, or a bare set of modifiers to hold.

use crate::keys::{self, modifier, KeyCode};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Hotkey {
    pub modifiers: u32,
    pub key: KeyCode,
}

const DEFAULT_MODIFIERS: u32 = modifier::CTRL_L | modifier::SHIFT_L | modifier::ALT_L;

impl Hotkey {
    pub const NONE: Hotkey = Hotkey::new(0, keys::UNDEFINED);
    pub const DEFAULT_TEXT: Hotkey = Hotkey::new(DEFAULT_MODIFIERS, keys::Q);
    pub const DEFAULT_IMAGE: Hotkey = Hotkey::new(DEFAULT_MODIFIERS, keys::W);
    /// Held while selecting text with the mouse.
    pub const DEFAULT_HELD: Hotkey = Hotkey::new(modifier::CTRL_L, keys::UNDEFINED);

    pub const fn new(modifiers: u32, key: KeyCode) -> Self {
        Self { modifiers, key }
    }

    /// Has a key of its own.
    pub fn has_key(&self) -> bool {
        self.key != keys::UNDEFINED
    }

    /// Set to anything at all.
    pub fn is_assigned(&self) -> bool {
        self.has_key() || self.modifiers != 0
    }

    /// Whether pressing `key` while `held` modifiers are down triggers this shortcut.
    pub fn matches(&self, key: KeyCode, held: u32) -> bool {
        self.has_key() && key == self.key && held & modifier::ALL == self.modifiers
    }

    /// Whether exactly the modifiers to hold are down.
    pub fn matches_held(&self, held: u32) -> bool {
        if self.has_key() || self.modifiers == 0 {
            return false;
        }
        let mut held = held & modifier::ALL;
        // AltGr arrives as right Alt together with left Ctrl.
        if self.modifiers & modifier::ALT_R != 0 && held & modifier::ALT_R != 0 {
            held &= !modifier::CTRL_L;
        }
        held == self.modifiers
    }

    /// "Ctrl + Shift + Q", empty when nothing is assigned.
    pub fn describe(&self) -> String {
        let meta = if cfg!(target_os = "macos") {
            "Cmd"
        } else if cfg!(target_os = "linux") {
            "Super"
        } else {
            "Win"
        };
        let alt = if cfg!(target_os = "macos") {
            "Option"
        } else {
            "Alt"
        };
        let right = |name: &str| format!("Right {name}");
        let mut parts: Vec<String> = [
            (modifier::CTRL_L, "Ctrl".to_string()),
            (modifier::CTRL_R, right("Ctrl")),
            (modifier::SHIFT_L, "Shift".to_string()),
            (modifier::SHIFT_R, right("Shift")),
            (modifier::ALT_L, alt.to_string()),
            (modifier::ALT_R, right(alt)),
            (modifier::META_L, meta.to_string()),
            (modifier::META_R, right(meta)),
        ]
        .into_iter()
        .filter(|(bit, _)| self.modifiers & bit != 0)
        .map(|(_, name)| name)
        .collect();
        if self.has_key() {
            parts.push(keys::name(self.key));
        }
        parts.join(" + ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_the_exact_combination() {
        let hotkey = Hotkey::DEFAULT_TEXT;
        assert!(hotkey.matches(keys::Q, DEFAULT_MODIFIERS));
        assert!(!hotkey.matches(keys::W, DEFAULT_MODIFIERS));
        assert!(!hotkey.matches(keys::Q, modifier::CTRL_L));
        assert!(!hotkey.matches(keys::Q, DEFAULT_MODIFIERS | modifier::META_L));
        assert!(!Hotkey::NONE.matches(keys::UNDEFINED, 0));
    }

    #[test]
    fn a_held_modifier_is_matched_exactly_with_the_altgr_allowance() {
        let ctrl = Hotkey::DEFAULT_HELD;
        assert!(ctrl.matches_held(modifier::CTRL_L));
        assert!(!ctrl.matches_held(modifier::CTRL_L | modifier::SHIFT_L));
        assert!(!ctrl.matches_held(0));
        let altgr = Hotkey::new(modifier::ALT_R, keys::UNDEFINED);
        assert!(altgr.matches_held(modifier::ALT_R | modifier::CTRL_L));
        assert!(!Hotkey::NONE.matches_held(0));
        assert!(!Hotkey::DEFAULT_TEXT.matches_held(DEFAULT_MODIFIERS));
    }

    #[test]
    fn describes_itself() {
        assert!(Hotkey::DEFAULT_TEXT
            .describe()
            .starts_with("Ctrl + Shift + "));
        assert!(Hotkey::DEFAULT_TEXT.describe().ends_with(" + Q"));
        assert_eq!(Hotkey::DEFAULT_HELD.describe(), "Ctrl");
        assert_eq!(Hotkey::NONE.describe(), "");
        assert!(!Hotkey::NONE.is_assigned());
        assert!(Hotkey::DEFAULT_HELD.is_assigned() && !Hotkey::DEFAULT_HELD.has_key());
    }
}
