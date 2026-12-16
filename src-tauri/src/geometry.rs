use serde::Deserialize;

/// A drag's start and end points, in the overlay's CSS pixels.
#[derive(Clone, Copy, Debug, Deserialize)]
pub struct Selection {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

/// A rectangle in screenshot pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CropRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// Drags smaller than this (in CSS pixels, either dimension) count as a cancel.
const MIN_SELECTION: f64 = 5.0;

/// Converts a drag on the overlay into a crop rectangle on the screenshot.
/// `logical` is the overlay's size in CSS pixels; `image` is the screenshot's
/// size in pixels. Returns `None` when the drag is too small to be a selection.
pub fn selection_to_crop(sel: &Selection, logical: (f64, f64), image: (u32, u32)) -> Option<CropRect> {
    let left = sel.x0.min(sel.x1).clamp(0.0, logical.0);
    let right = sel.x0.max(sel.x1).clamp(0.0, logical.0);
    let top = sel.y0.min(sel.y1).clamp(0.0, logical.1);
    let bottom = sel.y0.max(sel.y1).clamp(0.0, logical.1);
    if right - left < MIN_SELECTION || bottom - top < MIN_SELECTION {
        return None;
    }

    let sx = image.0 as f64 / logical.0;
    let sy = image.1 as f64 / logical.1;
    let x = ((left * sx).floor() as u32).min(image.0);
    let y = ((top * sy).floor() as u32).min(image.1);
    let x_end = ((right * sx).ceil() as u32).min(image.0);
    let y_end = ((bottom * sy).ceil() as u32).min(image.1);
    Some(CropRect { x, y, width: x_end - x, height: y_end - y })
}

#[cfg(test)]
mod tests {
    use super::*;

    const L: (f64, f64) = (1000.0, 500.0);
    const IMG_1X: (u32, u32) = (1000, 500);
    const IMG_2X: (u32, u32) = (2000, 1000);

    fn sel(x0: f64, y0: f64, x1: f64, y1: f64) -> Selection {
        Selection { x0, y0, x1, y1 }
    }

    #[test]
    fn maps_one_to_one_at_1x() {
        assert_eq!(
            selection_to_crop(&sel(10.0, 20.0, 110.0, 70.0), L, IMG_1X),
            Some(CropRect { x: 10, y: 20, width: 100, height: 50 })
        );
    }

    #[test]
    fn scales_by_image_over_logical_at_2x() {
        assert_eq!(
            selection_to_crop(&sel(10.0, 20.0, 110.0, 70.0), L, IMG_2X),
            Some(CropRect { x: 20, y: 40, width: 200, height: 100 })
        );
    }

    #[test]
    fn reversed_drag_gives_same_rect() {
        assert_eq!(
            selection_to_crop(&sel(110.0, 70.0, 10.0, 20.0), L, IMG_2X),
            selection_to_crop(&sel(10.0, 20.0, 110.0, 70.0), L, IMG_2X)
        );
    }

    #[test]
    fn clamps_to_image_bounds() {
        assert_eq!(
            selection_to_crop(&sel(-50.0, -50.0, 1200.0, 900.0), L, IMG_2X),
            Some(CropRect { x: 0, y: 0, width: 2000, height: 1000 })
        );
    }

    #[test]
    fn tiny_drag_is_a_cancel() {
        assert_eq!(selection_to_crop(&sel(100.0, 100.0, 104.0, 300.0), L, IMG_2X), None);
        assert_eq!(selection_to_crop(&sel(100.0, 100.0, 100.0, 100.0), L, IMG_2X), None);
    }

    #[test]
    fn five_px_is_enough() {
        assert!(selection_to_crop(&sel(100.0, 100.0, 105.0, 105.0), L, IMG_1X).is_some());
    }

    #[test]
    fn fractional_scale_stays_inside_image() {
        let r = selection_to_crop(&sel(0.0, 0.0, 1000.0, 500.0), L, (1500, 750)).unwrap();
        assert_eq!((r.x + r.width, r.y + r.height), (1500, 750));
    }
}
