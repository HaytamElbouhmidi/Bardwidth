//! Bardwidth v0.19.0 | A depleted player meter corroborated by a local red warning.

use super::color_gap;
use image::{GenericImageView, Rgb};

fn critical_fill([r, g, b]: [u8; 3]) -> bool {
    r >= 170 && r.saturating_sub(g.max(b)) >= 75 && g.max(b) <= 90
}

fn warning_tint([r, g, b]: [u8; 3]) -> bool {
    r >= 60 && g.max(b) <= 80 && u16::from(r) >= u16::from(g.max(b)) * 2
}

/// A red environment or a small red bar alone is insufficient. The meter must
/// have a long uniform empty track, intact rails and end caps, and a warning
/// outside its outline over a scene whose center is not broadly tinted red.
pub(super) fn critical_meter(frame: &impl GenericImageView<Pixel = Rgb<u8>>) -> bool {
    let (width, height) = frame.dimensions();
    for y in height * 3 / 4..height - 2 {
        let mut x = 2;
        while x < width - 2 {
            if !critical_fill(frame.get_pixel(x, y).0) {
                x += 1;
                continue;
            }
            let start = x;
            while x < width - 1 && critical_fill(frame.get_pixel(x, y).0) {
                x += 1;
            }
            let fill_end = x;
            let fill_width = fill_end - start;
            if fill_width < 2 || fill_width > width * 8 / 100 || fill_end >= width - 2 {
                continue;
            }
            let fill = frame.get_pixel(start + fill_width / 2, y).0;
            let track = frame.get_pixel(fill_end, y).0;
            if fill[0].saturating_sub(track[0]) < 45 {
                continue;
            }
            let mut end = fill_end;
            while end < width - 1
                && !critical_fill(frame.get_pixel(end, y).0)
                && color_gap(track, frame.get_pixel(end, y).0) <= 18
            {
                end += 1;
            }
            let span = end - start;
            if span < width / 10
                || span > width * 28 / 100
                || fill_width * 100 > span * 30
                || (start >= width / 8 && end <= width * 7 / 8)
            {
                continue;
            }
            let fill_x = start + fill_width / 2;
            let fill_at = |row| {
                let color = frame.get_pixel(fill_x, row).0;
                critical_fill(color) && color_gap(fill, color) <= 60
            };
            let max_height = (height / 30).max(2);
            let mut top = y;
            let mut bottom = y;
            while top > 1 && y - top < max_height && fill_at(top - 1) {
                top -= 1;
            }
            while bottom + 2 < height && bottom - y < max_height && fill_at(bottom + 1) {
                bottom += 1;
            }
            if bottom - top + 1 > max_height || top < 2 || bottom + 2 >= height {
                continue;
            }
            let empty_width = end - fill_end;
            let track_probes = [
                fill_end + empty_width / 5,
                fill_end + empty_width / 2,
                fill_end + empty_width * 4 / 5,
            ];
            let enclosed = track_probes.iter().all(|&px| {
                (top..=bottom).all(|py| color_gap(track, frame.get_pixel(px, py).0) <= 25)
                    && color_gap(track, frame.get_pixel(px, top - 1).0) >= 18
                    && color_gap(track, frame.get_pixel(px, bottom + 1).0) >= 18
            }) && color_gap(fill, frame.get_pixel(start - 1, y).0) >= 35
                && color_gap(track, frame.get_pixel(end, y).0) >= 25;
            if enclosed && surrounding_warning(frame, start, end, top, bottom) {
                return true;
            }
        }
    }
    false
}

fn surrounding_warning(
    frame: &impl GenericImageView<Pixel = Rgb<u8>>,
    start: u32,
    end: u32,
    top: u32,
    bottom: u32,
) -> bool {
    let (width, height) = frame.dimensions();
    let pad = (height / 40).max(2);
    let coverage = |left, right, above, below| {
        if left >= right || above >= below {
            return false;
        }
        let count = (above..below)
            .flat_map(|y| (left..right).map(move |x| frame.get_pixel(x, y).0))
            .filter(|&color| warning_tint(color))
            .count() as u32;
        count * 100 >= (right - left) * (below - above) * 65
    };
    let above = coverage(start, end, top.saturating_sub(pad + 2), top - 1);
    let below = coverage(start, end, bottom + 2, (bottom + pad + 3).min(height));
    let left = coverage(start.saturating_sub(pad + 2), start - 1, top, bottom + 1);
    let right = coverage(end + 1, (end + pad + 2).min(width), top, bottom + 1);
    if !(above && below && (left || right)) {
        return false;
    }
    let mut tinted = 0;
    let mut total = 0;
    for y in (height / 3..height * 2 / 3).step_by(2) {
        for x in (width / 3..width * 2 / 3).step_by(2) {
            tinted += u32::from(warning_tint(frame.get_pixel(x, y).0));
            total += 1;
        }
    }
    tinted * 4 <= total
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        auto_cues::{SAMPLE_HEIGHT, SAMPLE_WIDTH, detect},
        profile::{GameGenre, Situation},
    };
    use image::RgbImage;

    fn player_meter(fill: u32, warning: bool) -> RgbImage {
        let mut frame = RgbImage::from_fn(SAMPLE_WIDTH, SAMPLE_HEIGHT, |x, y| {
            let texture = ((x * 7 + y * 13) % 29) as u8;
            Rgb([34 + texture, 51 + texture, 42 + texture])
        });
        if warning {
            for y in 192..SAMPLE_HEIGHT {
                for x in 2..90 {
                    frame.put_pixel(x, y, Rgb([126, 12, 10]));
                }
            }
        }
        for y in 201..=207 {
            for x in 13..=79 {
                let color = if y == 201 || y == 207 || x == 13 || x == 79 {
                    Rgb([177, 55, 31])
                } else if x < 14 + fill {
                    Rgb([244, 32, 29])
                } else {
                    Rgb([121, 8, 7])
                };
                frame.put_pixel(x, y, color);
            }
        }
        frame
    }

    #[test]
    fn depleted_framed_meter_needs_the_separate_warning() {
        for fill in [4, 10, 18] {
            let frame = player_meter(fill, true);
            assert_eq!(
                detect(GameGenre::ActionRpg, &frame),
                Some(Situation::LowHealth)
            );
            assert_eq!(detect(GameGenre::Auto, &frame), Some(Situation::LowHealth));
            assert_eq!(detect(GameGenre::Racing, &frame), None);
            assert!(!critical_meter(&player_meter(fill, false)));
        }
    }

    #[test]
    fn warning_color_does_not_override_a_healthy_or_unframed_meter() {
        for fill in [26, 40, 65] {
            assert!(!critical_meter(&player_meter(fill, true)));
        }
        let mut unframed = player_meter(12, true);
        for x in 13..=79 {
            unframed.put_pixel(x, 201, Rgb([121, 8, 7]));
            unframed.put_pixel(x, 207, Rgb([121, 8, 7]));
        }
        assert!(!critical_meter(&unframed));
    }

    #[test]
    fn lava_and_a_red_screen_do_not_become_a_health_warning() {
        let mut lava = player_meter(12, true);
        for y in 192..SAMPLE_HEIGHT {
            for x in 2..90 {
                if !(13..=79).contains(&x) || !(201..=207).contains(&y) {
                    lava.put_pixel(x, y, Rgb([239, 127, 12]));
                }
            }
        }
        assert!(!critical_meter(&lava));
        let mut red_screen = player_meter(12, true);
        for y in SAMPLE_HEIGHT / 3..SAMPLE_HEIGHT * 2 / 3 {
            for x in SAMPLE_WIDTH / 3..SAMPLE_WIDTH * 2 / 3 {
                red_screen.put_pixel(x, y, Rgb([145, 25, 26]));
            }
        }
        assert!(!critical_meter(&red_screen));
    }
}
