//! Turns the raw stream of keys and mouse events into what the application acts on.

use std::time::Instant;

use crate::gesture::SelectionGesture;
use crate::hotkey::Hotkey;
use crate::keys::{self, modifier_of, KeyCode};
use crate::lasso::Lasso;
use crate::region::Rect;

/// An event observed by a platform's global hook, in desktop coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RawEvent {
    Key {
        code: KeyCode,
        down: bool,
        /// The modifiers the system says are down, where it can be asked: a hook misses
        /// releases that happen on a locked screen.
        held: Option<u32>,
    },
    Button {
        left: bool,
        down: bool,
        x: i32,
        y: i32,
    },
    Move {
        x: i32,
        y: i32,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    TextHotkey,
    ImageHotkey,
    /// Text was selected with the mouse while the chosen modifiers were held.
    Selection,
    /// Something was circled with the pointer.
    Circled(Rect),
    /// A mouse button went down, for dismissing menus clicked outside of.
    Pressed(i32, i32),
    /// The shortcut asked for with [`Config::record`].
    Recorded(Hotkey),
    RecordingCancelled,
}

/// What shortcut is being recorded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Record {
    /// Modifiers and a key.
    Combination,
    /// A bare modifier to hold.
    Modifier,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Config {
    pub text: Hotkey,
    pub image: Hotkey,
    pub held: Hotkey,
    pub lasso: bool,
    pub record: Option<Record>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            text: Hotkey::DEFAULT_TEXT,
            image: Hotkey::DEFAULT_IMAGE,
            held: Hotkey::DEFAULT_HELD,
            lasso: true,
            record: None,
        }
    }
}

#[derive(Debug, Default)]
pub struct InputProcessor {
    pub config: Config,
    held: u32,
    /// The hotkey keys still down, so that auto repeat triggers once.
    triggered: Vec<KeyCode>,
    buttons_down: u32,
    gesture: SelectionGesture,
    lasso: Lasso,
}

impl InputProcessor {
    pub fn handle(&mut self, event: RawEvent, now: Instant) -> Option<Action> {
        match event {
            RawEvent::Key { code, down, held } => self.key(code, down, held),
            RawEvent::Button { left, down, x, y } => {
                let bit = if left { 1 } else { 2 };
                self.lasso.interrupt();
                if down {
                    self.buttons_down |= bit;
                    if left {
                        self.gesture.press((x.into(), y.into()), now);
                    }
                    return Some(Action::Pressed(x, y));
                }
                self.buttons_down &= !bit;
                let selected = left && self.gesture.release((x.into(), y.into()));
                (selected && self.config.held.matches_held(self.held)).then_some(Action::Selection)
            }
            RawEvent::Move { x, y } => {
                if self.config.lasso && self.buttons_down == 0 {
                    self.lasso.moved(x.into(), y.into(), now);
                }
                None
            }
        }
    }

    fn key(&mut self, code: KeyCode, down: bool, system: Option<u32>) -> Option<Action> {
        let own = modifier_of(code);
        if let Some(system) = system {
            self.held = system;
        }
        if down {
            self.held |= own;
        } else {
            self.held &= !own;
        }

        if !down {
            self.triggered.retain(|&key| key != code);
            return None;
        }
        if let Some(record) = self.config.record {
            return self.record(record, code, own);
        }
        let action = if self.config.text.matches(code, self.held) {
            Action::TextHotkey
        } else if self.config.image.matches(code, self.held) {
            Action::ImageHotkey
        } else {
            return None;
        };
        if self.triggered.contains(&code) {
            return None;
        }
        self.triggered.push(code);
        Some(action)
    }

    fn record(&mut self, record: Record, code: KeyCode, own: u32) -> Option<Action> {
        let recorded = if code == keys::ESCAPE && self.held == 0 {
            self.config.record = None;
            return Some(Action::RecordingCancelled);
        } else {
            match record {
                // The modifier is taken from the key itself: the held mask describes
                // what was down before it.
                Record::Modifier if own != 0 => Hotkey::new(own, keys::UNDEFINED),
                Record::Combination if own == 0 => Hotkey::new(self.held, code),
                _ => return None,
            }
        };
        self.config.record = None;
        self.triggered.push(code);
        Some(Action::Recorded(recorded))
    }

    /// When [`InputProcessor::poll`] has something to decide.
    pub fn deadline(&self) -> Option<Instant> {
        self.lasso.deadline()
    }

    pub fn poll(&mut self, now: Instant) -> Option<Action> {
        let region = self.lasso.poll(now)?;
        self.config.lasso.then_some(Action::Circled(region))
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::keys::modifier;

    fn key(processor: &mut InputProcessor, code: KeyCode, down: bool) -> Option<Action> {
        processor.handle(
            RawEvent::Key {
                code,
                down,
                held: None,
            },
            Instant::now(),
        )
    }

    fn press_modifiers(processor: &mut InputProcessor) {
        for code in [keys::LEFT_CTRL, keys::LEFT_SHIFT, keys::LEFT_ALT] {
            assert_eq!(key(processor, code, true), None);
        }
    }

    #[test]
    fn a_hotkey_triggers_once_until_released() {
        let mut processor = InputProcessor::default();
        press_modifiers(&mut processor);
        assert_eq!(key(&mut processor, keys::Q, true), Some(Action::TextHotkey));
        assert_eq!(key(&mut processor, keys::Q, true), None, "auto repeat");
        key(&mut processor, keys::Q, false);
        assert_eq!(key(&mut processor, keys::Q, true), Some(Action::TextHotkey));
        assert_eq!(
            key(&mut processor, keys::W, true),
            Some(Action::ImageHotkey)
        );
    }

    #[test]
    fn released_modifiers_no_longer_count() {
        let mut processor = InputProcessor::default();
        press_modifiers(&mut processor);
        key(&mut processor, keys::LEFT_ALT, false);
        assert_eq!(key(&mut processor, keys::Q, true), None);
    }

    #[test]
    fn the_system_corrects_a_stale_modifier() {
        let mut processor = InputProcessor::default();
        press_modifiers(&mut processor);
        let event = RawEvent::Key {
            code: keys::Q,
            down: true,
            held: Some(0),
        };
        assert_eq!(processor.handle(event, Instant::now()), None);
    }

    fn drag(processor: &mut InputProcessor) -> Option<Action> {
        let now = Instant::now();
        let at = |down, x| RawEvent::Button {
            left: true,
            down,
            x,
            y: 0,
        };
        assert_eq!(
            processor.handle(at(true, 0), now),
            Some(Action::Pressed(0, 0))
        );
        processor.handle(at(false, 100), now)
    }

    #[test]
    fn a_drag_with_the_modifier_held_is_a_selection() {
        let mut processor = InputProcessor::default();
        assert_eq!(drag(&mut processor), None);
        key(&mut processor, keys::LEFT_CTRL, true);
        assert_eq!(drag(&mut processor), Some(Action::Selection));
        processor.config.held = Hotkey::NONE;
        assert_eq!(drag(&mut processor), None);
    }

    fn circle(processor: &mut InputProcessor) -> Option<Action> {
        let mut time = Instant::now();
        for step in 0..=72 {
            let angle = f64::from(step * 5).to_radians();
            time += Duration::from_millis(8);
            let event = RawEvent::Move {
                x: 500 + (100.0 * angle.cos()) as i32,
                y: 500 + (100.0 * angle.sin()) as i32,
            };
            assert_eq!(processor.handle(event, time), None);
        }
        let deadline = processor.deadline()?;
        processor.poll(deadline)
    }

    #[test]
    fn circling_is_reported_only_while_switched_on_and_no_button_is_held() {
        let mut processor = InputProcessor::default();
        assert!(matches!(circle(&mut processor), Some(Action::Circled(_))));

        processor.config.lasso = false;
        assert_eq!(circle(&mut processor), None);

        processor.config.lasso = true;
        processor.handle(
            RawEvent::Button {
                left: false,
                down: true,
                x: 0,
                y: 0,
            },
            Instant::now(),
        );
        assert_eq!(circle(&mut processor), None);
    }

    #[test]
    fn records_a_combination() {
        let mut processor = InputProcessor::default();
        processor.config.record = Some(Record::Combination);
        key(&mut processor, keys::LEFT_CTRL, true);
        assert_eq!(
            key(&mut processor, keys::C, true),
            Some(Action::Recorded(Hotkey::new(modifier::CTRL_L, keys::C)))
        );
        assert_eq!(processor.config.record, None);
    }

    #[test]
    fn records_a_bare_modifier_and_ignores_other_keys() {
        let mut processor = InputProcessor::default();
        processor.config.record = Some(Record::Modifier);
        assert_eq!(key(&mut processor, keys::C, true), None);
        assert_eq!(
            key(&mut processor, keys::RIGHT_ALT, true),
            Some(Action::Recorded(Hotkey::new(
                modifier::ALT_R,
                keys::UNDEFINED
            )))
        );
    }

    #[test]
    fn escape_cancels_a_recording() {
        let mut processor = InputProcessor::default();
        processor.config.record = Some(Record::Combination);
        assert_eq!(
            key(&mut processor, keys::ESCAPE, true),
            Some(Action::RecordingCancelled)
        );
    }
}
