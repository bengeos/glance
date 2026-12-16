use image::RgbaImage;

use crate::geometry::CropRect;
use crate::windows::MonitorRect;

/// A frozen screenshot of one monitor. Lives in memory only.
pub struct Frame {
    pub image: RgbaImage,
    pub monitor: MonitorRect,
}

/// Crops are downscaled so their longest edge is at most this many pixels.
pub const MAX_EDGE: u32 = 2000;

/// Takes a screenshot of `monitor` (as reported by Tauri, in physical pixels).
pub fn capture_monitor(monitor: &MonitorRect) -> Result<Frame, String> {
    // xcap addresses monitors in points on macOS and in pixels elsewhere.
    let to_xcap = if cfg!(target_os = "macos") { 1.0 / monitor.scale } else { 1.0 };
    let cx = ((monitor.x as f64 + monitor.width as f64 / 2.0) * to_xcap) as i32;
    let cy = ((monitor.y as f64 + monitor.height as f64 / 2.0) * to_xcap) as i32;

    let target = xcap::Monitor::from_point(cx, cy).map_err(|e| e.to_string())?;
    let image = target.capture_image().map_err(|e| e.to_string())?;
    Ok(Frame { image, monitor: *monitor })
}

/// The frame as a JPEG, for the overlay to display. Selection always crops
/// from the original pixels, never from this preview.
pub fn frame_preview_jpeg(frame: &Frame) -> Vec<u8> {
    let rgb = image::DynamicImage::ImageRgba8(frame.image.clone()).into_rgb8();
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 85)
        .encode_image(&rgb)
        .expect("encoding to memory cannot fail");
    out
}

/// Crops `image` to `rect`, shrinks it so its longest edge is at most
/// `MAX_EDGE`, and encodes it as PNG.
pub fn crop_to_png(image: &RgbaImage, rect: &CropRect) -> Vec<u8> {
    let mut cropped =
        image::imageops::crop_imm(image, rect.x, rect.y, rect.width, rect.height).to_image();

    let longest = cropped.width().max(cropped.height());
    if longest > MAX_EDGE {
        let scale = MAX_EDGE as f64 / longest as f64;
        let width = ((cropped.width() as f64 * scale).round() as u32).max(1);
        let height = ((cropped.height() as f64 * scale).round() as u32).max(1);
        cropped = image::imageops::resize(
            &cropped,
            width,
            height,
            image::imageops::FilterType::Lanczos3,
        );
    }

    let mut out = std::io::Cursor::new(Vec::new());
    cropped
        .write_to(&mut out, image::ImageFormat::Png)
        .expect("encoding to memory cannot fail");
    out.into_inner()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decoded(png: &[u8]) -> RgbaImage {
        image::load_from_memory(png).unwrap().to_rgba8()
    }

    #[test]
    fn crop_returns_exact_region() {
        let mut img = RgbaImage::from_pixel(100, 100, image::Rgba([0, 0, 0, 255]));
        for y in 20..40 {
            for x in 10..60 {
                img.put_pixel(x, y, image::Rgba([255, 0, 0, 255]));
            }
        }
        let out = decoded(&crop_to_png(&img, &CropRect { x: 10, y: 20, width: 50, height: 20 }));
        assert_eq!(out.dimensions(), (50, 20));
        assert!(out.pixels().all(|p| p.0 == [255, 0, 0, 255]));
    }

    #[test]
    fn large_crop_is_downscaled_to_max_edge() {
        let img = RgbaImage::new(5120, 2880);
        let out = decoded(&crop_to_png(&img, &CropRect { x: 0, y: 0, width: 5120, height: 2880 }));
        assert_eq!(out.dimensions(), (2000, 1125));
    }

    #[test]
    fn small_crop_is_not_upscaled() {
        let img = RgbaImage::new(300, 200);
        let out = decoded(&crop_to_png(&img, &CropRect { x: 0, y: 0, width: 300, height: 200 }));
        assert_eq!(out.dimensions(), (300, 200));
    }

    #[test]
    fn preview_is_a_jpeg_of_the_same_size() {
        let frame = Frame {
            image: RgbaImage::new(64, 48),
            monitor: MonitorRect { x: 0, y: 0, width: 64, height: 48, scale: 1.0 },
        };
        let jpg = frame_preview_jpeg(&frame);
        assert_eq!(&jpg[..2], &[0xFF, 0xD8]);
        assert_eq!(image::load_from_memory(&jpg).unwrap().to_rgba8().dimensions(), (64, 48));
    }
}
