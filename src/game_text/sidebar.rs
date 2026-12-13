//! Bardwidth v0.19.0 | Read one tall sidebar as two independent bounded columns.

use image::RgbImage;

pub(super) const VIEWPORT: [u16; 4] = [0, 0, 250, 1000];

pub(super) fn original_center(center: [f32; 2], width: u32, height: u32) -> [f32; 2] {
    if center[0] >= width as f32 {
        [
            center[0] - width as f32,
            center[1] + height.div_ceil(2) as f32,
        ]
    } else {
        center
    }
}

/// Repacking keeps original sampled pixels. It does not synthesize glyphs or
/// join controls across the seam between the upper and lower halves.
pub(super) fn pack(frame: &RgbImage) -> RgbImage {
    let half = frame.height().div_ceil(2);
    RgbImage::from_fn(frame.width() * 2, half, |x, y| {
        let source_x = x % frame.width();
        let source_y = y + if x >= frame.width() { half } else { 0 };
        if source_y < frame.height() {
            *frame.get_pixel(source_x, source_y)
        } else {
            image::Rgb([23, 27, 25])
        }
    })
}

pub(super) fn unpack_bounds(bounds: [i32; 4], width: u32, height: u32) -> Option<[i32; 4]> {
    let [left, top, right, bottom] = bounds;
    let seam = width as i32;
    let half = height.div_ceil(2) as i32;
    if left < 0 || top < 0 || right > seam * 2 || bottom > half || left >= right || top >= bottom {
        return None;
    }
    if right <= seam {
        Some(bounds)
    } else if left >= seam && bottom + half <= height as i32 {
        Some([left - seam, top + half, right - seam, bottom + half])
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgb;

    #[test]
    fn packed_sidebar_preserves_original_pixels_and_control_coordinates() {
        let original = RgbImage::from_fn(120, 271, |x, y| Rgb([x as u8, y as u8, 90]));
        let packed = pack(&original);
        assert_eq!(packed.dimensions(), (240, 136));
        for (x, y) in [(0, 0), (119, 135), (120, 0), (239, 134)] {
            let bounds = unpack_bounds([x, y, x + 1, y + 1], 120, 271).unwrap();
            assert_eq!(
                packed.get_pixel(x as u32, y as u32),
                original.get_pixel(bounds[0] as u32, bounds[1] as u32)
            );
        }
        assert_eq!(
            unpack_bounds([150, 100, 210, 120], 120, 271),
            Some([30, 236, 90, 256])
        );
    }

    #[test]
    fn seam_crossings_and_blank_padding_cannot_invent_a_control() {
        assert!(unpack_bounds([119, 30, 130, 40], 120, 271).is_none());
        assert!(unpack_bounds([130, 135, 150, 136], 120, 271).is_none());
        assert!(unpack_bounds([-1, 0, 20, 10], 120, 271).is_none());
    }

    #[test]
    fn packed_footer_words_keep_their_original_screen_edge_priority() {
        let [x, y] = original_center([420.0, 300.0], 320, 720);
        assert_eq!([x, y], [100.0, 660.0]);
        assert!(y >= 720.0 * 0.80);
        assert_eq!(original_center([100.0, 100.0], 320, 720), [100.0, 100.0]);
    }
}
