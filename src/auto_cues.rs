//! Bardwidth v0.5.0 | Built-in recognition for visible game cues.

use crate::{
    cue::{FRAME_HEIGHT, FRAME_WIDTH},
    profile::{GameGenre, Situation},
};
use image::RgbImage;
use std::borrow::Cow;

/// Inspect the same small RGB frame used by game sync. The caller confirms
/// detections across frames before using them to change the music.
pub fn detect(genre: GameGenre, frame: &RgbImage) -> Option<Situation> {
    if frame.width() < 64 || frame.height() < 36 {
        return None;
    }
    let frame = if frame.dimensions() == (FRAME_WIDTH, FRAME_HEIGHT) {
        Cow::Borrowed(frame)
    } else {
        Cow::Owned(image::imageops::thumbnail(frame, FRAME_WIDTH, FRAME_HEIGHT))
    };
    if matches!(
        genre,
        GameGenre::ActionRpg | GameGenre::Shooter | GameGenre::Survival
    ) && red_edge_vignette(&frame)
    {
        return Some(Situation::LowHealth);
    }
    if matches!(
        genre,
        GameGenre::Auto | GameGenre::ActionRpg | GameGenre::Platformer | GameGenre::TurnBased
    ) && boss_bar(&frame)
    {
        return Some(Situation::Boss);
    }
    None
}

fn warm_fill([r, g, b]: [u8; 3]) -> bool {
    r >= 105 && r.saturating_sub(g) >= 25 && r.saturating_sub(b) >= 42
}

fn dark_track([r, g, b]: [u8; 3]) -> bool {
    let maximum = r.max(g).max(b);
    maximum <= 84 && maximum - r.min(g).min(b) <= 34
}

fn neutral_highlight([r, g, b]: [u8; 3]) -> bool {
    let maximum = r.max(g).max(b);
    let minimum = r.min(g).min(b);
    minimum >= 138 && maximum - minimum <= 64
}

fn color_gap(left: [u8; 3], right: [u8; 3]) -> u8 {
    left.into_iter()
        .zip(right)
        .map(|(a, b)| a.abs_diff(b))
        .max()
        .unwrap_or_default()
}

fn boss_bar(frame: &RgbImage) -> bool {
    let (width, height) = frame.dimensions();
    // Screen-aligned bars usually sit above the action or near the lower HUD.
    [(height / 16, height / 4), (height * 5 / 8, height * 9 / 10)]
        .into_iter()
        .any(|(top, bottom)| {
            (top..=bottom).any(|y| {
                let mut x = width / 14;
                while x < width * 13 / 14 {
                    if !warm_fill(frame.get_pixel(x, y).0) {
                        x += 1;
                        continue;
                    }
                    let start = x;
                    x += 1;
                    while x < width
                        && (warm_fill(frame.get_pixel(x, y).0)
                            || (x > start + 3
                                && x + 2 < width
                                && warm_fill(frame.get_pixel(x + 1, y).0)
                                && warm_fill(frame.get_pixel(x + 2, y).0)))
                    {
                        x += 1;
                    }
                    if x - start >= width * 8 / 100 && rectangular_bar(frame, y, start, x) {
                        return true;
                    }
                }
                false
            })
        })
}

fn rectangular_bar(frame: &RgbImage, y: u32, start: u32, red_end: u32) -> bool {
    let (width, height) = frame.dimensions();
    let mut end = red_end;
    if red_end < width {
        let track_color = frame.get_pixel(red_end, y).0;
        while end < width {
            let color = frame.get_pixel(end, y).0;
            if !dark_track(color) || color_gap(color, track_color) > 18 {
                break;
            }
            end += 1;
        }
    }
    // A fully filled bar may have a short dark border or no empty portion.
    let end = if centered_span(width, start, end) {
        end
    } else if centered_span(width, start, red_end) {
        red_end
    } else {
        return false;
    };
    let fill_width = red_end - start;
    let probes = [
        start + fill_width / 5,
        start + fill_width / 2,
        start + fill_width * 4 / 5,
    ];
    let fill_at = |py| {
        probes
            .iter()
            .filter(|&&px| warm_fill(frame.get_pixel(px, py).0))
            .count()
            >= 2
    };
    let max_thickness = (height * 6 / 100).max(2);
    let mut top = y;
    let mut bottom = y;
    while top > 0 && y - top <= max_thickness && fill_at(top - 1) {
        top -= 1;
    }
    while bottom + 1 < height && bottom - y <= max_thickness && fill_at(bottom + 1) {
        bottom += 1;
    }
    if bottom - top + 1 > max_thickness || top <= 1 || bottom + 1 >= height {
        return false;
    }
    // Reject uneven stripes across the 2D scene. The red strip must end along
    // the same rows and contrast with the pixels just outside it.
    let shape = probes.iter().filter(|&&px| {
        let fill = frame.get_pixel(px, y).0;
        let above = frame.get_pixel(px, top - 1).0;
        let below = frame.get_pixel(px, bottom + 1).0;
        !warm_fill(above)
            && !warm_fill(below)
            && color_gap(fill, above) >= 27
            && color_gap(fill, below) >= 27
    });
    if shape.count() < 2 {
        return false;
    }
    // RPG player health bars are commonly paired with a blue or green meter.
    // A red strip with a name above it is a stronger boss signal.
    if has_stacked_meter(frame, bottom, start, end) {
        return false;
    }
    looks_like_label(frame, top, start, end)
}

fn centered_span(width: u32, start: u32, end: u32) -> bool {
    let span = end - start;
    span >= width * 26 / 100
        && span <= width * 83 / 100
        && (start + end).abs_diff(width) <= width * 22 / 100
        && start >= width / 20
        && end <= width * 19 / 20
}

fn has_stacked_meter(frame: &RgbImage, bottom: u32, start: u32, end: u32) -> bool {
    let span = end - start;
    (bottom + 2..=(bottom + frame.height() / 18).min(frame.height() - 1)).any(|y| {
        let cool = (start..end)
            .filter(|&x| {
                let [r, g, b] = frame.get_pixel(x, y).0;
                g.max(b) >= 108 && g.max(b).saturating_sub(r) >= 65
            })
            .count() as u32;
        cool * 100 >= span * 65
    })
}

fn looks_like_label(frame: &RgbImage, bar_top: u32, start: u32, end: u32) -> bool {
    let min_y = bar_top.saturating_sub(frame.height() / 11);
    let width = end - start;
    let qualifying_rows = (min_y..bar_top)
        .filter(|&y| {
            let mut count = 0;
            let mut strokes = 0;
            let mut previous = false;
            let mut first = None;
            let mut last = 0;
            for x in start..end {
                let bright = neutral_highlight(frame.get_pixel(x, y).0);
                if bright {
                    count += 1;
                    if !previous {
                        strokes += 1;
                    }
                    first.get_or_insert(x);
                    last = x;
                }
                previous = bright;
            }
            count >= 4
                && count <= width * 34 / 100
                && strokes >= 4
                && first.is_some_and(|first| last - first >= width / 9)
        })
        .take(2)
        .count();
    qualifying_rows == 2
}

fn red_edge_vignette(frame: &RgbImage) -> bool {
    let (w, h) = frame.dimensions();
    let side_w = (w / 10).max(1);
    let side_h = (h / 10).max(1);
    let red_fraction = |x: u32, y: u32, width: u32, height: u32| -> f32 {
        let red = (y..y + height)
            .flat_map(|py| (x..x + width).map(move |px| frame.get_pixel(px, py).0))
            .filter(|[r, g, b]| *r >= 76 && r.saturating_sub((*g).max(*b)) >= 27)
            .count();
        red as f32 / (width * height) as f32
    };
    let red_strength = |x: u32, y: u32, width: u32, height: u32| -> u32 {
        let total: u32 = (y..y + height)
            .flat_map(|py| (x..x + width).map(move |px| frame.get_pixel(px, py).0))
            .map(|[r, g, b]| u32::from(r.saturating_sub(g.max(b))))
            .sum();
        total / (width * height)
    };
    let center = red_fraction(w / 3, h / 3, w / 3, h / 3);
    if center > 0.18 {
        return false;
    }
    let corners = [
        (1, 1),
        (w - side_w - 1, 1),
        (1, h - side_h - 1),
        (w - side_w - 1, h - side_h - 1),
    ];
    let dm = (side_w / 2, side_h / 2);
    // Require a broad symmetric cue that fades away from all four corners.
    // A lone red item, an edge line, or a bright red environment falls short.
    corners.into_iter().all(|(x, y)| {
        let shift_x = if x < w / 2 { 0 } else { dm.0 };
        let shift_y = if y < h / 2 { 0 } else { dm.1 };
        let near = red_strength(x + shift_x, y + shift_y, dm.0, dm.1);
        let farther = red_strength(x + dm.0 - shift_x, y + dm.1 - shift_y, dm.0, dm.1);
        let inner_x = if x < w / 2 {
            x + side_w * 3 / 2
        } else {
            x - side_w * 3 / 2
        };
        let inner_y = if y < h / 2 {
            y + side_h * 3 / 2
        } else {
            y - side_h * 3 / 2
        };
        let edge = red_fraction(x, y, side_w, side_h);
        edge >= 0.60
            && near.saturating_sub(farther) >= 9
            && edge - red_fraction(inner_x, inner_y, side_w, side_h) >= 0.25
            && edge - center >= 0.47
    }) && red_fraction(1, h / 2 - side_h / 2, side_w, side_h) >= 0.28
        && red_fraction(w - side_w - 1, h / 2 - side_h / 2, side_w, side_h) >= 0.28
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgb;

    fn test_frame() -> RgbImage {
        RgbImage::from_fn(FRAME_WIDTH, FRAME_HEIGHT, |x, y| {
            let texture = ((x * 9 + y * 13) % 23) as u8;
            Rgb([39 + texture, 52 + texture, 43 + texture])
        })
    }

    fn bar(frame: &mut RgbImage, top: u32, extent: u32) {
        for y in top..top + 3 {
            for x in 39..153 {
                frame.put_pixel(
                    x,
                    y,
                    if x < 39 + extent {
                        Rgb([173, 40, 33])
                    } else {
                        Rgb([39, 38, 39])
                    },
                );
            }
        }
    }

    fn label(frame: &mut RgbImage, top: u32) {
        for y in top - 5..top - 3 {
            for x in [64, 65, 68, 70, 73, 74, 76, 79, 80, 83, 85, 89, 91] {
                frame.put_pixel(x, y, Rgb([215, 209, 193]));
            }
        }
    }

    #[test]
    fn recognizes_a_stationary_boss_bar_at_different_health_values() {
        for (top, fill) in [(16, 99), (82, 59), (85, 26), (86, 114)] {
            let mut frame = test_frame();
            bar(&mut frame, top, fill);
            label(&mut frame, top);
            assert_eq!(
                detect(GameGenre::ActionRpg, &frame),
                Some(Situation::Boss),
                "{top} {fill}"
            );
        }
    }

    #[test]
    fn rejects_landscapes_health_widgets_and_stacked_meters() {
        let mut frame = test_frame();
        assert_eq!(detect(GameGenre::ActionRpg, &frame), None);
        for y in 9..24 {
            for x in 0..FRAME_WIDTH {
                frame.put_pixel(x, y, Rgb([204, 73, 59]));
            }
        }
        assert_eq!(detect(GameGenre::ActionRpg, &frame), None);
        bar(&mut frame, 85, 62);
        assert_eq!(detect(GameGenre::ActionRpg, &frame), None);
        label(&mut frame, 85);
        for x in 39..153 {
            frame.put_pixel(x, 91, Rgb([16, 27, 181]));
        }
        assert_eq!(detect(GameGenre::ActionRpg, &frame), None);
    }

    #[test]
    fn a_red_edge_vignette_needs_a_visible_center_and_the_right_genre() {
        let mut frame = test_frame();
        for (x, y, pixel) in frame.enumerate_pixels_mut() {
            let horizontal_strength = 28_u32.saturating_sub(x.min(FRAME_WIDTH - 1 - x)) * 5;
            let vertical_strength = 18_u32.saturating_sub(y.min(FRAME_HEIGHT - 1 - y)) * 8;
            let strength = horizontal_strength.max(vertical_strength) as u8;
            pixel[0] = pixel[0].saturating_add(strength);
        }
        assert_eq!(
            detect(GameGenre::Shooter, &frame),
            Some(Situation::LowHealth)
        );
        assert_eq!(detect(GameGenre::Racing, &frame), None);
        let solid = RgbImage::from_pixel(FRAME_WIDTH, FRAME_HEIGHT, Rgb([131, 40, 36]));
        assert_eq!(detect(GameGenre::Shooter, &solid), None);
        let flat_border = RgbImage::from_fn(FRAME_WIDTH, FRAME_HEIGHT, |x, y| {
            if !(18..FRAME_WIDTH - 18).contains(&x) || !(13..FRAME_HEIGHT - 13).contains(&y) {
                Rgb([131, 40, 36])
            } else {
                Rgb([47, 61, 50])
            }
        });
        assert_eq!(detect(GameGenre::Shooter, &flat_border), None);
    }
}
