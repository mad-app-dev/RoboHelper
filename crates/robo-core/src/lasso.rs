//! Recognising that the user circled something with the mouse pointer.
//!
//! The pointer is followed while no button is held. A *stroke* is a movement without
//! pauses; when it ends, its last part is checked for a loop, round or square, that may be
//! open by up to [`GAP_DEGREES`]. The answer is the loop's bounding box widened by
//! [`MARGIN`], so that everything circled lands in the picture.

use std::time::{Duration, Instant};

use crate::region::Rect;

/// How much of the full turn a loop may leave open.
pub const GAP_DEGREES: f64 = 20.0;
/// Added on every side, as a share of that side.
pub const MARGIN: f64 = 0.05;
/// A pause this long ends a stroke.
pub const PAUSE: Duration = Duration::from_millis(250);

/// The smallest loop: narrower than this is a jitter rather than a circle.
const MIN_SHORT_SIDE: f64 = 30.0;
const MIN_LONG_SIDE: f64 = 60.0;
/// Loops are drawn in one go; a slower one is the pointer wandering about.
const MAX_LOOP_TIME: Duration = Duration::from_millis(3_000);
/// How long a stroke is remembered.
const MEMORY: Duration = Duration::from_millis(4_000);
/// Points closer than this to the previous one add nothing.
const STEP: f64 = 4.0;
const MAX_POINTS: usize = 600;
/// A loop may overshoot its start by this much and still count as one.
const MAX_SWEEP_DEGREES: f64 = 450.0;
/// Turning back and forth is allowed this much beyond the net turn.
const WOBBLE: f64 = 1.3;
/// How far apart the loop's two ends may be, in the same stretched measure.
const CLOSURE: f64 = 0.6;
/// Measured with the loop stretched to a unit square: a circle is at distance 1 from the
/// centre everywhere, a square between 1 and 1.41.
const NEAREST: f64 = 0.55;
const FARTHEST: f64 = 1.6;

#[derive(Debug, Clone, Copy)]
struct Point {
    x: f64,
    y: f64,
    time: Instant,
}

#[derive(Debug, Default)]
pub struct Lasso {
    stroke: Vec<Point>,
    moved_at: Option<Instant>,
}

impl Lasso {
    /// The pointer moved with no button held.
    pub fn moved(&mut self, x: f64, y: f64, time: Instant) {
        if self
            .moved_at
            .is_some_and(|last| time.saturating_duration_since(last) >= PAUSE)
        {
            self.stroke.clear();
        }
        self.moved_at = Some(time);
        if let Some(last) = self.stroke.last() {
            if (x - last.x).hypot(y - last.y) < STEP {
                return;
            }
        }
        self.stroke.push(Point { x, y, time });
        let stale = self
            .stroke
            .iter()
            .take_while(|point| time.saturating_duration_since(point.time) > MEMORY)
            .count()
            .max(self.stroke.len().saturating_sub(MAX_POINTS));
        self.stroke.drain(..stale);
    }

    /// A button was pressed or something else took over: what was drawn is not a loop.
    pub fn interrupt(&mut self) {
        self.stroke.clear();
        self.moved_at = None;
    }

    /// When to call [`Lasso::poll`] next, if a stroke is in progress.
    pub fn deadline(&self) -> Option<Instant> {
        self.moved_at
            .filter(|_| !self.stroke.is_empty())
            .map(|moved| moved + PAUSE)
    }

    /// The circled region, once the stroke has ended and turned out to be a loop.
    pub fn poll(&mut self, now: Instant) -> Option<Rect> {
        if now < self.deadline()? {
            return None;
        }
        let found = find_loop(&self.stroke).map(|found| found.expanded(MARGIN));
        self.interrupt();
        found
    }
}

/// The bounding box of the loop the stroke ends with.
fn find_loop(stroke: &[Point]) -> Option<Rect> {
    let end = stroke.last()?;
    let mut bounds = Bounds::at(end);
    let mut best: Option<(f64, Bounds)> = None;
    // Longer and longer tails: of those that read as one loop, the one whose ends meet
    // best leaves out both the way to the loop and any overshoot.
    for start in (0..stroke.len()).rev() {
        let point = &stroke[start];
        if end.time.saturating_duration_since(point.time) > MAX_LOOP_TIME {
            break;
        }
        bounds.include(point);
        let Some(sweep) = sweep_of(&stroke[start..], bounds) else {
            continue;
        };
        if sweep > MAX_SWEEP_DEGREES {
            break;
        }
        let gap = bounds.distance(point, end);
        if gap <= CLOSURE && best.is_none_or(|(smallest, _)| gap < smallest) {
            best = Some((gap, bounds));
        }
    }
    best.map(|(_, bounds)| bounds.rect())
}

/// The angle the points turn around their centre, if they form a loop.
fn sweep_of(points: &[Point], bounds: Bounds) -> Option<f64> {
    let (width, height) = (bounds.right - bounds.left, bounds.bottom - bounds.top);
    if width.min(height) < MIN_SHORT_SIDE || width.max(height) < MIN_LONG_SIDE {
        return None;
    }
    let centre = (bounds.left + width / 2.0, bounds.top + height / 2.0);
    let mut previous: Option<((f64, f64), f64)> = None;
    let (mut net, mut total) = (0.0_f64, 0.0_f64);
    let step_limit = 90.0_f64;
    for point in points {
        let at = (
            (point.x - centre.0) / (width / 2.0),
            (point.y - centre.1) / (height / 2.0),
        );
        let distance = at.0.hypot(at.1);
        if !(NEAREST..=FARTHEST).contains(&distance) {
            return None;
        }
        let angle = at.1.atan2(at.0).to_degrees();
        if let Some((_, before)) = previous {
            let turn = (angle - before + 540.0).rem_euclid(360.0) - 180.0;
            // A jump across the middle is a line, not an arc.
            if turn.abs() > step_limit {
                return None;
            }
            net += turn;
            total += turn.abs();
        }
        previous = Some((at, angle));
    }
    let net = net.abs();
    (net >= 360.0 - GAP_DEGREES && total <= net * WOBBLE).then_some(net)
}

#[derive(Debug, Clone, Copy)]
struct Bounds {
    left: f64,
    top: f64,
    right: f64,
    bottom: f64,
}

impl Bounds {
    fn at(point: &Point) -> Self {
        Self {
            left: point.x,
            top: point.y,
            right: point.x,
            bottom: point.y,
        }
    }

    fn include(&mut self, point: &Point) {
        self.left = self.left.min(point.x);
        self.top = self.top.min(point.y);
        self.right = self.right.max(point.x);
        self.bottom = self.bottom.max(point.y);
    }

    /// The distance of two points with the box stretched to a square of side 2.
    fn distance(&self, a: &Point, b: &Point) -> f64 {
        let x = (a.x - b.x) / ((self.right - self.left) / 2.0);
        let y = (a.y - b.y) / ((self.bottom - self.top) / 2.0);
        x.hypot(y)
    }

    fn rect(self) -> Rect {
        Rect::between(
            (self.left.floor() as i32, self.top.floor() as i32),
            (self.right.ceil() as i32, self.bottom.ceil() as i32),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Feeds the points 8 ms apart and ends the stroke.
    fn draw(points: &[(f64, f64)]) -> Option<Rect> {
        let mut lasso = Lasso::default();
        let start = Instant::now();
        let mut time = start;
        for &(x, y) in points {
            time += Duration::from_millis(8);
            lasso.moved(x, y, time);
        }
        lasso.poll(time + PAUSE)
    }

    /// An arc of an ellipse centred at (500, 400).
    fn arc(rx: f64, ry: f64, from: f64, degrees: f64) -> Vec<(f64, f64)> {
        let steps = (degrees.abs() / 5.0).ceil() as usize;
        (0..=steps)
            .map(|step| {
                let angle = (from + degrees * step as f64 / steps as f64).to_radians();
                (500.0 + rx * angle.cos(), 400.0 + ry * angle.sin())
            })
            .collect()
    }

    /// The outline of a rectangle from its top left corner, `portion` of the way round.
    fn outline(width: f64, height: f64, portion: f64) -> Vec<(f64, f64)> {
        let perimeter = 2.0 * (width + height);
        let steps = (perimeter * portion / 10.0) as usize;
        (0..=steps)
            .map(|step| {
                let mut s = perimeter * portion * step as f64 / steps as f64;
                if s <= width {
                    return (100.0 + s, 100.0);
                }
                s -= width;
                if s <= height {
                    return (100.0 + width, 100.0 + s);
                }
                s -= height;
                if s <= width {
                    return (100.0 + width - s, 100.0 + height);
                }
                s -= width;
                (100.0, 100.0 + height - s)
            })
            .collect()
    }

    fn assert_close(found: Option<Rect>, expected: Rect) {
        let found = found.expect("a loop");
        for (a, b) in [
            (found.x, expected.x),
            (found.y, expected.y),
            (found.right(), expected.right()),
            (found.bottom(), expected.bottom()),
        ] {
            assert!((a - b).abs() <= 6, "{found:?} is not {expected:?}");
        }
    }

    #[test]
    fn a_circle_gives_its_square_widened_by_a_twentieth_on_every_side() {
        assert_close(
            draw(&arc(100.0, 100.0, 0.0, 360.0)),
            Rect::new(390, 290, 220, 220),
        );
    }

    #[test]
    fn a_square_outline_and_a_wide_ellipse_count_too() {
        assert_close(
            draw(&outline(200.0, 200.0, 1.0)),
            Rect::new(90, 90, 220, 220),
        );
        assert_close(
            draw(&arc(300.0, 40.0, 90.0, -360.0)),
            Rect::new(170, 356, 660, 88),
        );
        assert!(draw(&outline(500.0, 60.0, 1.0)).is_some());
    }

    #[test]
    fn a_gap_of_twenty_degrees_is_allowed_and_a_larger_one_is_not() {
        for start in [0.0, 45.0, 90.0, 200.0, 300.0] {
            assert!(draw(&arc(100.0, 100.0, start, 342.0)).is_some(), "{start}");
            assert!(draw(&arc(100.0, 100.0, start, 320.0)).is_none(), "{start}");
        }
    }

    #[test]
    fn overshooting_the_start_is_still_one_loop() {
        assert_close(
            draw(&arc(100.0, 100.0, 0.0, 420.0)),
            Rect::new(390, 290, 220, 220),
        );
    }

    #[test]
    fn the_way_to_the_loop_is_not_part_of_it() {
        let mut points: Vec<(f64, f64)> =
            (0..40).map(|i| (100.0 + 7.5 * i as f64, 400.0)).collect();
        points.extend(arc(100.0, 100.0, 180.0, 360.0));
        assert_close(draw(&points), Rect::new(390, 290, 220, 220));
    }

    #[test]
    fn a_shaky_hand_still_draws_a_circle() {
        let points: Vec<_> = arc(100.0, 100.0, 0.0, 360.0)
            .into_iter()
            .enumerate()
            .map(|(i, (x, y))| {
                let shake = if i % 2 == 0 { 3.0 } else { -3.0 };
                (x + shake, y - shake)
            })
            .collect();
        assert!(draw(&points).is_some());
    }

    #[test]
    fn ordinary_movements_are_not_loops() {
        let line: Vec<_> = (0..100).map(|i| (i as f64 * 8.0, i as f64 * 3.0)).collect();
        assert_eq!(draw(&line), None);
        let back_and_forth: Vec<_> = (0..200)
            .map(|i| {
                let x = (i % 40) as f64;
                let x = if x < 20.0 { x } else { 40.0 - x };
                (300.0 + x * 15.0, 300.0 + (i as f64 * 0.7).sin() * 20.0)
            })
            .collect();
        assert_eq!(draw(&back_and_forth), None);
        assert_eq!(draw(&arc(100.0, 100.0, 0.0, 180.0)), None, "half a circle");
        assert_eq!(draw(&arc(10.0, 10.0, 0.0, 360.0)), None, "too small");
        let spiral: Vec<_> = (0..60)
            .map(|i| {
                let angle = f64::from(i) * 0.15;
                let radius = f64::from(i) * 6.0;
                (500.0 + radius * angle.cos(), 500.0 + radius * angle.sin())
            })
            .collect();
        assert_eq!(draw(&spiral), None);
        assert_eq!(draw(&[]), None);
    }

    #[test]
    fn of_a_figure_eight_only_the_loop_drawn_last_is_taken() {
        let eight: Vec<_> = (0..=120)
            .map(|i| {
                let t = f64::from(i) / 120.0 * std::f64::consts::TAU;
                (500.0 + 150.0 * t.sin(), 400.0 + 80.0 * (2.0 * t).sin())
            })
            .collect();
        let found = draw(&eight).expect("the second loop");
        assert!(found.right() < 540, "{found:?}");
    }

    #[test]
    fn a_slow_wander_around_is_not_a_loop() {
        let mut lasso = Lasso::default();
        let mut time = Instant::now();
        for (x, y) in arc(100.0, 100.0, 0.0, 360.0) {
            time += Duration::from_millis(100);
            lasso.moved(x, y, time);
        }
        assert_eq!(lasso.poll(time + PAUSE), None);
    }

    #[test]
    fn answers_only_after_the_pause_and_only_once() {
        let mut lasso = Lasso::default();
        let mut time = Instant::now();
        assert_eq!(lasso.deadline(), None);
        for (x, y) in arc(100.0, 100.0, 0.0, 360.0) {
            time += Duration::from_millis(8);
            lasso.moved(x, y, time);
        }
        assert_eq!(lasso.poll(time + PAUSE / 2), None);
        assert_eq!(lasso.deadline(), Some(time + PAUSE));
        assert!(lasso.poll(time + PAUSE).is_some());
        assert_eq!(lasso.poll(time + PAUSE * 2), None);
    }

    #[test]
    fn a_pressed_button_discards_the_stroke() {
        let mut lasso = Lasso::default();
        let mut time = Instant::now();
        for (x, y) in arc(100.0, 100.0, 0.0, 360.0) {
            time += Duration::from_millis(8);
            lasso.moved(x, y, time);
        }
        lasso.interrupt();
        assert_eq!(lasso.poll(time + PAUSE), None);
    }
}
