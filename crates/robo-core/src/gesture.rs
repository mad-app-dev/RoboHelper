//! Recognising that text was probably just selected with the mouse: the left button was
//! dragged, or double clicked. The held modifier is what makes acting on it safe.

use std::time::{Duration, Instant};

/// How far a drag travels before it counts as selecting.
pub const DRAG_THRESHOLD: f64 = 12.0;
const DOUBLE_CLICK_TIME: Duration = Duration::from_millis(500);
const DOUBLE_CLICK_SLOP: f64 = 4.0;

#[derive(Debug, Default)]
pub struct SelectionGesture {
    pressed_at: Option<(f64, f64)>,
    last_press: Option<(Instant, (f64, f64))>,
    clicks: u32,
}

fn distance(a: (f64, f64), b: (f64, f64)) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

impl SelectionGesture {
    pub fn press(&mut self, at: (f64, f64), time: Instant) {
        let repeated = self.last_press.is_some_and(|(then, place)| {
            time.saturating_duration_since(then) <= DOUBLE_CLICK_TIME
                && distance(at, place) <= DOUBLE_CLICK_SLOP
        });
        self.clicks = if repeated { self.clicks + 1 } else { 1 };
        self.last_press = Some((time, at));
        self.pressed_at = Some(at);
    }

    /// Whether the release completes a selection.
    pub fn release(&mut self, at: (f64, f64)) -> bool {
        let Some(from) = self.pressed_at.take() else {
            return false;
        };
        // Exactly two: a triple click reports one, two and three, and the buttons are
        // already open by the third.
        self.clicks == 2 || distance(from, at) >= DRAG_THRESHOLD
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn click(gesture: &mut SelectionGesture, at: (f64, f64), time: Instant) -> bool {
        gesture.press(at, time);
        gesture.release(at)
    }

    #[test]
    fn a_drag_is_a_selection_and_a_click_is_not() {
        let mut gesture = SelectionGesture::default();
        let now = Instant::now();
        gesture.press((0.0, 0.0), now);
        assert!(gesture.release((12.0, 0.0)));
        gesture.press((100.0, 0.0), now);
        assert!(!gesture.release((105.0, 5.0)));
        assert!(!gesture.release((900.0, 0.0)), "no press came first");
    }

    #[test]
    fn a_double_click_counts_once() {
        let mut gesture = SelectionGesture::default();
        let now = Instant::now();
        let later = |ms| now + Duration::from_millis(ms);
        assert!(!click(&mut gesture, (10.0, 10.0), now));
        assert!(click(&mut gesture, (11.0, 10.0), later(200)));
        assert!(!click(&mut gesture, (11.0, 10.0), later(400)), "triple");
        assert!(!click(&mut gesture, (11.0, 10.0), later(2000)));
        assert!(
            !click(&mut gesture, (60.0, 10.0), later(2100)),
            "moved away"
        );
    }
}
