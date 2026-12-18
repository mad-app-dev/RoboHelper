//! Cutting a rectangle out of the photographs of the screens.

use std::io::Cursor;

use image::{imageops, RgbaImage};

/// The longest side a picture is sent with; more only adds megabytes the model resizes.
pub const MAX_DIMENSION: u32 = 2000;
/// A selection smaller than this is a slip of the hand.
pub const MINIMUM_REGION: i32 = 4;
/// A press that travelled this far is a drag; one that did not is the first of two clicks.
pub const DRAG_THRESHOLD: i32 = 5;

/// A rectangle in the desktop's coordinates, the ones the pointer is reported in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl Rect {
    pub fn new(x: i32, y: i32, width: i32, height: i32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    pub fn between(a: (i32, i32), b: (i32, i32)) -> Self {
        Self::new(
            a.0.min(b.0),
            a.1.min(b.1),
            (a.0 - b.0).abs(),
            (a.1 - b.1).abs(),
        )
    }

    pub fn right(&self) -> i32 {
        self.x + self.width
    }

    pub fn bottom(&self) -> i32 {
        self.y + self.height
    }

    pub fn contains(&self, point: (i32, i32)) -> bool {
        (self.x..self.right()).contains(&point.0) && (self.y..self.bottom()).contains(&point.1)
    }

    pub fn intersection(&self, other: &Rect) -> Option<Rect> {
        let x = self.x.max(other.x);
        let y = self.y.max(other.y);
        let width = self.right().min(other.right()) - x;
        let height = self.bottom().min(other.bottom()) - y;
        (width > 0 && height > 0).then(|| Rect::new(x, y, width, height))
    }

    /// Grown on every side by a share of that side.
    pub fn expanded(&self, share: f64) -> Rect {
        let dx = (f64::from(self.width) * share).ceil() as i32;
        let dy = (f64::from(self.height) * share).ceil() as i32;
        Rect::new(
            self.x - dx,
            self.y - dy,
            self.width + 2 * dx,
            self.height + 2 * dy,
        )
    }

    pub fn worth_sending(&self) -> bool {
        self.width >= MINIMUM_REGION && self.height >= MINIMUM_REGION
    }
}

pub fn is_drag(from: (i32, i32), to: (i32, i32)) -> bool {
    (from.0 - to.0).abs().max((from.1 - to.1).abs()) >= DRAG_THRESHOLD
}

/// One display: where it is and what it showed. The picture may be finer than the bounds.
#[derive(Debug, Clone)]
pub struct Screen {
    pub bounds: Rect,
    pub shot: RgbaImage,
}

impl Screen {
    fn scale(&self) -> f64 {
        f64::from(self.shot.width()) / f64::from(self.bounds.width.max(1))
    }
}

/// The part of the desktop inside `region`, at the finest scale among the screens it
/// touches. `None` when it touches no screen.
pub fn crop(screens: &[Screen], region: Rect) -> Option<RgbaImage> {
    let touched: Vec<(&Screen, Rect)> = screens
        .iter()
        .filter_map(|screen| Some((screen, screen.bounds.intersection(&region)?)))
        .collect();
    // Only the part that is on some screen: a region widened past the edge stops there.
    let region = touched.iter().map(|(_, piece)| *piece).reduce(|a, b| {
        let x = a.x.min(b.x);
        let y = a.y.min(b.y);
        Rect::new(
            x,
            y,
            a.right().max(b.right()) - x,
            a.bottom().max(b.bottom()) - y,
        )
    })?;
    let scale = touched
        .iter()
        .map(|(screen, _)| screen.scale())
        .fold(1.0, f64::max);
    let scaled = |value: i32, scale: f64| (f64::from(value) * scale).round().max(0.0) as u32;

    let mut cropped = RgbaImage::from_pixel(
        scaled(region.width, scale).max(1),
        scaled(region.height, scale).max(1),
        image::Rgba([0, 0, 0, 255]),
    );
    for (screen, piece) in touched {
        let own = screen.scale();
        let left = scaled(piece.x - screen.bounds.x, own);
        let top = scaled(piece.y - screen.bounds.y, own);
        let width = scaled(piece.width, own).min(screen.shot.width().saturating_sub(left));
        let height = scaled(piece.height, own).min(screen.shot.height().saturating_sub(top));
        if width == 0 || height == 0 {
            continue;
        }
        let part = imageops::crop_imm(&screen.shot, left, top, width, height).to_image();
        let target = (scaled(piece.width, scale), scaled(piece.height, scale));
        let part = if part.dimensions() == target {
            part
        } else {
            imageops::resize(&part, target.0, target.1, imageops::FilterType::Triangle)
        };
        imageops::replace(
            &mut cropped,
            &part,
            i64::from(scaled(piece.x - region.x, scale)),
            i64::from(scaled(piece.y - region.y, scale)),
        );
    }
    Some(cropped)
}

/// The size a picture is sent at.
pub fn limited_size(width: u32, height: u32) -> (u32, u32) {
    let longest = width.max(height);
    if longest <= MAX_DIMENSION {
        return (width, height);
    }
    let scale = f64::from(MAX_DIMENSION) / f64::from(longest);
    let side = |value: u32| ((f64::from(value) * scale).round() as u32).max(1);
    (side(width), side(height))
}

/// The picture as a PNG, shrunk to the limit. PNG rather than JPEG: a screenshot is text
/// on flat colour, which is what JPEG damages most.
pub fn encode_png(image: &RgbaImage) -> Result<Vec<u8>, image::ImageError> {
    let (width, height) = limited_size(image.width(), image.height());
    let resized;
    let image = if (width, height) == image.dimensions() {
        image
    } else {
        resized = imageops::resize(image, width, height, imageops::FilterType::Triangle);
        &resized
    };
    let mut bytes = Cursor::new(Vec::new());
    // Alpha carries nothing in a screenshot and only grows the request.
    image::DynamicImage::ImageRgba8(image.clone())
        .to_rgb8()
        .write_to(&mut bytes, image::ImageFormat::Png)?;
    Ok(bytes.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    const RED: Rgba<u8> = Rgba([255, 0, 0, 255]);
    const BLUE: Rgba<u8> = Rgba([0, 0, 255, 255]);

    fn screen(x: i32, width: u32, height: u32, scale: f64, colour: Rgba<u8>) -> Screen {
        Screen {
            bounds: Rect::new(x, 0, width as i32, height as i32),
            shot: RgbaImage::from_pixel(
                (f64::from(width) * scale) as u32,
                (f64::from(height) * scale) as u32,
                colour,
            ),
        }
    }

    #[test]
    fn measures_between_two_points_in_any_direction() {
        assert_eq!(Rect::between((10, 20), (4, 50)), Rect::new(4, 20, 6, 30));
        assert!(!is_drag((0, 0), (4, -4)));
        assert!(is_drag((0, 0), (0, -5)));
        assert!(!Rect::new(0, 0, 3, 100).worth_sending());
        assert!(Rect::new(0, 0, 4, 4).worth_sending());
    }

    #[test]
    fn widens_by_a_share_of_each_side() {
        assert_eq!(
            Rect::new(100, 100, 200, 50).expanded(0.1),
            Rect::new(80, 95, 240, 60)
        );
    }

    #[test]
    fn crops_at_the_scale_of_the_screen() {
        let screens = [screen(0, 100, 100, 2.0, RED)];
        let cut = crop(&screens, Rect::new(10, 10, 20, 30)).unwrap();
        assert_eq!(cut.dimensions(), (40, 60));
        assert_eq!(*cut.get_pixel(0, 0), RED);
    }

    #[test]
    fn assembles_a_region_across_two_screens_at_the_finer_scale() {
        let screens = [
            screen(0, 100, 100, 2.0, RED),
            screen(100, 100, 100, 1.0, BLUE),
        ];
        let cut = crop(&screens, Rect::new(90, 0, 20, 10)).unwrap();
        assert_eq!(cut.dimensions(), (40, 20));
        assert_eq!(*cut.get_pixel(0, 0), RED);
        assert_eq!(*cut.get_pixel(39, 19), BLUE);
    }

    #[test]
    fn a_region_past_the_edge_is_cut_at_the_edge() {
        let screens = [screen(0, 100, 100, 1.0, RED)];
        let cut = crop(&screens, Rect::new(-20, 80, 50, 50)).unwrap();
        assert_eq!(cut.dimensions(), (30, 20));
        assert!(crop(&screens, Rect::new(500, 500, 10, 10)).is_none());
        assert!(crop(&[], Rect::new(0, 0, 10, 10)).is_none());
    }

    #[test]
    fn limits_the_longest_side() {
        assert_eq!(limited_size(1999, 100), (1999, 100));
        assert_eq!(limited_size(4000, 1000), (2000, 500));
        assert_eq!(limited_size(1, 8000), (1, 2000));
        let png = encode_png(&RgbaImage::from_pixel(2400, 12, RED)).unwrap();
        let back = image::load_from_memory(&png).unwrap();
        assert_eq!((back.width(), back.height()), (2000, 10));
    }
}
