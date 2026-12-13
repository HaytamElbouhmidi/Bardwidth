//! Bardwidth v0.19.0 | Conservative visible HUD cues without motion-based phase claims.

use crate::profile::{GameGenre, Situation};
use image::{GenericImageView, Rgb, RgbImage};
use std::borrow::Cow;

mod combat;
mod health;

pub(crate) use combat::CombatTracker;

#[cfg(test)]
mod publisher_tests;

pub(crate) const SAMPLE_WIDTH: u32 = 384;
pub(crate) const SAMPLE_HEIGHT: u32 = 216;

/// Inspect the same small RGB frame used by game sync. The caller confirms
/// detections across frames before using them to change the music.
pub fn detect(genre: GameGenre, frame: &RgbImage) -> Option<Situation> {
    let known_health_effect = matches!(
        genre,
        GameGenre::ActionRpg
            | GameGenre::ActionAdventure
            | GameGenre::Moba
            | GameGenre::Shooter
            | GameGenre::Survival
    );
    let boss_possible = matches!(
        genre,
        GameGenre::Auto
            | GameGenre::ActionRpg
            | GameGenre::ActionAdventure
            | GameGenre::Platformer
            | GameGenre::TurnBased
    );
    if !(known_health_effect || boss_possible) || frame.width() < 64 || frame.height() < 36 {
        return None;
    }
    let frame = if frame.width() <= SAMPLE_WIDTH && frame.height() <= SAMPLE_HEIGHT {
        Cow::Borrowed(frame)
    } else {
        Cow::Owned(image::imageops::thumbnail(
            frame,
            SAMPLE_WIDTH,
            SAMPLE_HEIGHT,
        ))
    };
    let (x, y, width, height) = viewport(&frame);
    if width < 64 || height < 36 {
        return None;
    }
    let active = frame.view(x, y, width, height);
    if (known_health_effect || genre == GameGenre::Auto)
        && (health::critical_meter(&*active) || red_edge_vignette(&*active, !known_health_effect))
    {
        return Some(Situation::LowHealth);
    }
    if boss_possible && boss_bar(&*active) {
        return Some(Situation::Boss);
    }
    None
}

/// Return the visible rectangle as x, y, width and height, ignoring matched near-black bars.
pub(crate) fn viewport(frame: &RgbImage) -> (u32, u32, u32, u32) {
    let (width, height) = frame.dimensions();
    let matte = |x, y| frame.get_pixel(x, y).0.into_iter().all(|value| value <= 10);
    let top = paired_matte(height, |y| (0..width).step_by(4).all(|x| matte(x, y)));
    let left = paired_matte(width, |x| {
        (top..height - top).step_by(3).all(|y| matte(x, y))
    });
    (left, top, width - left * 2, height - top * 2)
}

fn paired_matte(extent: u32, dark_line: impl Fn(u32) -> bool) -> u32 {
    let limit = extent / 3;
    let leading = (0..limit).take_while(|&line| dark_line(line)).count() as u32;
    if !(3..limit).contains(&leading) {
        return 0;
    }
    let trailing = (0..limit)
        .take_while(|&line| dark_line(extent - 1 - line))
        .count() as u32;
    if trailing >= 3 && leading.abs_diff(trailing) <= 1 {
        leading.min(trailing)
    } else {
        0
    }
}

fn warm_fill([r, g, b]: [u8; 3]) -> bool {
    r >= 105 && r.saturating_sub(g) >= 25 && r.saturating_sub(b) >= 42
}

fn bar_fill([r, g, b]: [u8; 3]) -> bool {
    warm_fill([r, g, b])
        || (r >= 130 && r.saturating_sub(g) >= 12 && g.saturating_sub(b) >= 42)
        || (r >= 83 && b >= 117 && r.min(b).saturating_sub(g) >= 30)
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

fn neutral_cap([r, g, b]: [u8; 3]) -> bool {
    let maximum = r.max(g).max(b);
    let minimum = r.min(g).min(b);
    minimum >= 80 && maximum - minimum <= 40
}

fn color_gap(left: [u8; 3], right: [u8; 3]) -> u8 {
    left.into_iter()
        .zip(right)
        .map(|(a, b)| a.abs_diff(b))
        .max()
        .unwrap_or_default()
}

fn boss_bar(frame: &impl GenericImageView<Pixel = Rgb<u8>>) -> bool {
    let (width, height) = frame.dimensions();
    let mut compact = Vec::new();
    // Screen-aligned bars usually sit above the action or near the lower HUD.
    for (top, bottom) in [
        (height / 24, height / 3),
        (height * 3 / 5, height * 19 / 20),
    ] {
        for y in top..=bottom {
            let mut x = width / 35;
            while x < width * 34 / 35 {
                if !bar_fill(frame.get_pixel(x, y).0) {
                    x += 1;
                    continue;
                }
                let start = x;
                x += 1;
                while x < width
                    && (bar_fill(frame.get_pixel(x, y).0)
                        || (x > start + 3
                            && x + 2 < width
                            && bar_fill(frame.get_pixel(x + 1, y).0)
                            && bar_fill(frame.get_pixel(x + 2, y).0)))
                {
                    x += 1;
                }
                if x - start >= (width * 3 / 100).max(4) {
                    if rectangular_bar(frame, y, start, x, false).is_some() {
                        return true;
                    }
                    if let Some(bar) = rectangular_bar(frame, y, start, x, true) {
                        compact.push(bar);
                    }
                }
            }
        }
    }
    compact.iter().enumerate().any(|(index, left)| {
        compact[index + 1..].iter().any(|right| {
            let (left, right) = if left.start < right.start {
                (left, right)
            } else {
                (right, left)
            };
            let left_width = left.end - left.start;
            let right_width = right.end - right.start;
            let aligned = left.top.abs_diff(right.top) <= (height / 100).max(1)
                && left.bottom.abs_diff(right.bottom) <= (height / 100).max(1);
            // Separate, equally sized and named meters form one centered HUD group.
            // A repeated scan line or two unrelated progress widgets cannot form a pair.
            aligned
                && left.end + width / 40 <= right.start
                && right.start - left.end <= width / 4
                && left_width.min(right_width) * 3 >= left_width.max(right_width) * 2
                && centered_span(width, left.start, right.end)
                && (left.top < height / 5 || left.top > height * 3 / 5)
        })
    })
}

struct Bar {
    start: u32,
    end: u32,
    top: u32,
    bottom: u32,
}

fn rectangular_bar(
    frame: &impl GenericImageView<Pixel = Rgb<u8>>,
    y: u32,
    start: u32,
    fill_end: u32,
    compact: bool,
) -> Option<Bar> {
    let (width, height) = frame.dimensions();
    let mut end = fill_end;
    let mut track_cap = false;
    if fill_end < width {
        // Some meters draw a narrow bright cap between the fill and the empty track.
        // Only cross it when a real dark track immediately follows.
        let cap_limit = (height / 100).max(1);
        while end < (fill_end + cap_limit).min(width - 1) && neutral_cap(frame.get_pixel(end, y).0)
        {
            end += 1;
        }
        if !dark_track(frame.get_pixel(end, y).0) {
            end = fill_end;
        }
        let track_color = frame.get_pixel(end, y).0;
        track_cap = end > fill_end && color_gap(frame.get_pixel(fill_end, y).0, track_color) >= 40;
        while end < width {
            let color = frame.get_pixel(end, y).0;
            if !dark_track(color) || color_gap(color, track_color) > 18 {
                break;
            }
            end += 1;
        }
    }
    // A fully filled bar may have a short dark border or no empty portion.
    let valid_span = |end| {
        if compact {
            let span = end - start;
            span >= width * 12 / 100
                && span <= width * 26 / 100
                && start >= width / 20
                && end <= width * 19 / 20
        } else {
            bar_span(width, start, end)
        }
    };
    let end = if valid_span(end) {
        end
    } else if valid_span(fill_end) {
        fill_end
    } else {
        return None;
    };
    let fill_width = fill_end - start;
    let probes = [
        start + fill_width / 5,
        start + fill_width / 2,
        start + fill_width * 4 / 5,
    ];
    let fill_at = |py| {
        probes
            .iter()
            .filter(|&&px| bar_fill(frame.get_pixel(px, py).0))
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
        return None;
    }
    // Reject uneven stripes across the 2D scene. The red strip must end along
    // the same rows and contrast with the pixels just outside it.
    let shape = probes.iter().filter(|&&px| {
        let fill = frame.get_pixel(px, y).0;
        let above = frame.get_pixel(px, top - 1).0;
        let below = frame.get_pixel(px, bottom + 1).0;
        !bar_fill(above)
            && !bar_fill(below)
            && color_gap(fill, above) >= 27
            && color_gap(fill, below) >= 27
    });
    let aligned_probes = shape.count();
    if aligned_probes < 2 {
        return None;
    }
    let fill_reference = frame.get_pixel(probes[1], y).0;
    let characteristic_bar = centered_span(width, start, end)
        && fill_width >= width * 8 / 100
        && probes.iter().all(|&x| {
            let color = frame.get_pixel(x, y).0;
            warm_fill(color) && color_gap(color, fill_reference) <= 48
        });
    // Small, offset or alternate-color bars need an outline and end caps.
    let outlined = outlined_bar(frame, start, fill_end, end, top, bottom);
    let capped = compact
        && aligned_probes == 3
        && color_gap(frame.get_pixel(start, y).0, frame.get_pixel(start - 1, y).0) >= 40
        && (color_gap(frame.get_pixel(end - 1, y).0, frame.get_pixel(end, y).0) >= 25
            || (track_cap && end - fill_end >= width / 24));
    if !characteristic_bar && !outlined && !capped {
        return None;
    }
    // Player health bars are commonly paired with a blue or green meter.
    if has_stacked_meter(frame, bottom, start, end) {
        return None;
    }
    // A light outline can also show through scaling. Require intact ends and a dark empty track.
    let framed = outlined
        || capped
        || (characteristic_bar
            && aligned_probes == 3
            && end - fill_end >= width / 12
            && color_gap(
                frame.get_pixel(start - 1, y).0,
                frame.get_pixel(start.saturating_sub(3), y).0,
            ) >= 25
            && color_gap(frame.get_pixel(end - 1, y).0, frame.get_pixel(end, y).0) >= 25);
    looks_like_label(frame, top, start, end, framed, compact).then_some(Bar {
        start,
        end,
        top,
        bottom,
    })
}

fn bar_span(width: u32, start: u32, end: u32) -> bool {
    let span = end - start;
    span >= width * 18 / 100
        && span <= width * 83 / 100
        && (start + end).abs_diff(width) <= width * 46 / 100
        && start >= width / 32
        && end <= width * 31 / 32
}

fn centered_span(width: u32, start: u32, end: u32) -> bool {
    let span = end - start;
    span >= width * 26 / 100
        && span <= width * 83 / 100
        && (start + end).abs_diff(width) <= width * 22 / 100
        && start >= width / 20
        && end <= width * 19 / 20
}

fn outlined_bar(
    frame: &impl GenericImageView<Pixel = Rgb<u8>>,
    start: u32,
    fill_end: u32,
    end: u32,
    top: u32,
    bottom: u32,
) -> bool {
    let center = (top + bottom) / 2;
    let span = end - start;
    let right_edge = frame.get_pixel(end, center).0;
    let end_cap = if end > fill_end {
        let last = frame.get_pixel(end - 1, center).0;
        dark_track(last) && (dark_track(right_edge) || color_gap(last, right_edge) >= 19)
    } else {
        dark_track(right_edge)
    };
    dark_track(frame.get_pixel(start - 1, center).0)
        && end_cap
        && [start + span / 8, start + span / 2, end - 1 - span / 8]
            .iter()
            .all(|&x| {
                dark_track(frame.get_pixel(x, top - 1).0)
                    && dark_track(frame.get_pixel(x, bottom + 1).0)
            })
}

fn has_stacked_meter(
    frame: &impl GenericImageView<Pixel = Rgb<u8>>,
    bottom: u32,
    start: u32,
    end: u32,
) -> bool {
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

fn looks_like_label(
    frame: &impl GenericImageView<Pixel = Rgb<u8>>,
    bar_top: u32,
    start: u32,
    end: u32,
    framed: bool,
    dim: bool,
) -> bool {
    label_rows(frame, bar_top, start, end, framed, false)
        || (dim && label_rows(frame, bar_top, start, end, framed, true))
}

fn label_rows(
    frame: &impl GenericImageView<Pixel = Rgb<u8>>,
    bar_top: u32,
    start: u32,
    end: u32,
    framed: bool,
    dim: bool,
) -> bool {
    let min_y = bar_top.saturating_sub(frame.height() / 11);
    let width = end - start;
    let contrast_radius = (frame.height() / 72).max(2);
    let mut previous_row = None;
    (min_y..bar_top).any(|y| {
        let mut count = 0;
        let mut strokes = 0;
        let mut previous = false;
        let mut first = None;
        let mut last = 0;
        for x in start..end {
            let color = frame.get_pixel(x, y).0;
            let maximum = color.into_iter().max().unwrap();
            let minimum = color.into_iter().min().unwrap();
            // An inactive member of a paired boss HUD can dim its name. Keep
            // separate letter strokes and require contrast on both sides of
            // the text row instead of accepting a darker flat background.
            let contrasted = dim
                && minimum >= 65
                && maximum - minimum <= 32
                && [
                    y.saturating_sub(contrast_radius),
                    (y + contrast_radius).min(bar_top - 1),
                ]
                .into_iter()
                .all(|row| {
                    let background = frame.get_pixel(x, row).0.into_iter().max().unwrap();
                    maximum.saturating_sub(background) >= 18
                });
            let bright = if dim {
                contrasted
            } else {
                neutral_highlight(color)
            };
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
        let Some(first) = first else { return false };
        let span = last - first + 1;
        let sparse = count <= width * 34 / 100 && strokes >= 4;
        // Long labels can occupy more of a boxed bar. Keep visible breaks between letters.
        let dense = framed && count <= width * 55 / 100 && strokes >= 6 && count * 5 <= span * 4;
        if span < width / 9 || !(sparse || dense) {
            return false;
        }
        let aligned = previous_row.is_some_and(|(row, left, right): (u32, u32, u32)| {
            row + 1 == y && left.abs_diff(first) <= width / 10 && right.abs_diff(last) <= width / 10
        });
        previous_row = Some((y, first, last));
        aligned
    })
}

fn red_edge_vignette(frame: &impl GenericImageView<Pixel = Rgb<u8>>, strict: bool) -> bool {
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
    let corners = [
        (1, 1),
        (w - side_w - 1, 1),
        (1, h - side_h - 1),
        (w - side_w - 1, h - side_h - 1),
    ];
    let required_corners = if strict { 4 } else { 3 };
    let coverage = corners.map(|(x, y)| red_fraction(x, y, side_w, side_h));
    if coverage
        .into_iter()
        .filter(|&fraction| fraction >= 0.60)
        .count()
        < required_corners
    {
        return false;
    }
    let center = red_fraction(w / 3, h / 3, w / 3, h / 3);
    if center > 0.18 {
        return false;
    }
    let dm = (side_w / 2, side_h / 2);
    // Require a broad effect that fades inward across several edges.
    // A lone red item, an edge line, or a bright red environment falls short.
    let matching_corners = corners
        .into_iter()
        .zip(coverage)
        .filter(|&((x, y), edge)| {
            if edge < 0.60 || edge - center < 0.47 {
                return false;
            }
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
            near.saturating_sub(farther) >= 9
                && edge - red_fraction(inner_x, inner_y, side_w, side_h) >= 0.25
        })
        .count();
    if matching_corners < required_corners {
        return false;
    }
    let midpoints = [
        (1, h / 2 - side_h / 2),
        (w - side_w - 1, h / 2 - side_h / 2),
        (w / 2 - side_w / 2, 1),
        (w / 2 - side_w / 2, h - side_h - 1),
    ];
    let edges = midpoints.map(|(x, y)| red_fraction(x, y, side_w, side_h) >= 0.28);
    let matching_edges = edges.into_iter().filter(|&matched| matched).count();
    if strict {
        // With an unfamiliar game, a complete effect over a visible scene is stronger evidence.
        if matching_edges < 3 {
            return false;
        }
        let mut visible = 0;
        let mut samples = 0;
        let mut brightest = 0;
        let mut darkest = u8::MAX;
        for y in (h / 3..h * 2 / 3).step_by(4) {
            for x in (w / 3..w * 2 / 3).step_by(4) {
                let [r, g, b] = frame.get_pixel(x, y).0;
                let brightness = r.max(g).max(b);
                visible += usize::from(brightness >= 48);
                samples += 1;
                brightest = brightest.max(brightness);
                darkest = darkest.min(brightness);
            }
        }
        visible * 4 >= samples && brightest.saturating_sub(darkest) >= 16
    } else {
        matching_edges >= 3 || (matching_corners == 4 && edges[0] && edges[1])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cue::{FRAME_HEIGHT, FRAME_WIDTH};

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

    fn outlined_meter(
        frame: &mut RgbImage,
        (left, top, length): (u32, u32, u32),
        fill: u32,
        color: Rgb<u8>,
    ) {
        for y in top - 1..=top + 3 {
            for x in left - 1..=left + length {
                let border = y == top - 1 || y == top + 3 || x == left - 1 || x == left + length;
                let pixel = if border {
                    Rgb([14, 15, 16])
                } else if x < left + fill {
                    color
                } else {
                    Rgb([41, 40, 42])
                };
                frame.put_pixel(x, y, pixel);
            }
        }
        for y in top - 5..top - 3 {
            for x in [5, 6, 8, 11, 12, 15, 17, 22] {
                frame.put_pixel(left + x, y, Rgb([213, 210, 202]));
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
    fn boxed_boss_variants_cover_small_offset_nearly_empty_and_alternate_colors() {
        for (position, fill, color) in [
            ((44, 94, 104), 7, Rgb([178, 42, 44])),
            ((96, 18, 44), 19, Rgb([225, 201, 65])),
            ((107, 34, 61), 61, Rgb([162, 55, 202])),
        ] {
            let mut frame = test_frame();
            outlined_meter(&mut frame, position, fill, color);
            assert_eq!(
                detect(GameGenre::Auto, &frame),
                Some(Situation::Boss),
                "{position:?}"
            );
            let (left, top, length) = position;
            for x in left - 1..=left + length {
                for y in top - 5..top - 3 {
                    frame.put_pixel(x, y, Rgb([51, 66, 59]));
                }
            }
            assert_eq!(detect(GameGenre::Auto, &frame), None);
        }
    }

    #[test]
    fn split_boss_meters_need_two_named_aligned_members() {
        for top in [14, 86] {
            let mut frame = test_frame();
            outlined_meter(&mut frame, (50, top, 32), 25, Rgb([184, 43, 37]));
            assert_eq!(detect(GameGenre::ActionRpg, &frame), None);
            outlined_meter(&mut frame, (110, top, 32), 19, Rgb([184, 43, 37]));
            assert_eq!(detect(GameGenre::ActionRpg, &frame), Some(Situation::Boss));
            for y in top - 5..top - 3 {
                for x in 110..142 {
                    frame.put_pixel(x, y, Rgb([51, 66, 59]));
                }
            }
            assert_eq!(detect(GameGenre::ActionRpg, &frame), None);
        }
        let mut staggered = test_frame();
        outlined_meter(&mut staggered, (50, 14, 32), 25, Rgb([184, 43, 37]));
        outlined_meter(&mut staggered, (110, 23, 32), 19, Rgb([184, 43, 37]));
        assert_eq!(detect(GameGenre::ActionRpg, &staggered), None);
    }

    #[test]
    fn a_dim_paired_label_needs_separate_contrasting_strokes() {
        let mut frame = test_frame();
        outlined_meter(&mut frame, (50, 14, 32), 25, Rgb([184, 43, 37]));
        outlined_meter(&mut frame, (110, 14, 32), 19, Rgb([184, 43, 37]));
        for y in 9..11 {
            for offset in [5, 6, 8, 11, 12, 15, 17, 22] {
                frame.put_pixel(50 + offset, y, Rgb([94, 96, 95]));
            }
        }
        assert_eq!(detect(GameGenre::ActionRpg, &frame), Some(Situation::Boss));
        for y in 9..11 {
            for x in 55..73 {
                frame.put_pixel(x, y, Rgb([94, 96, 95]));
            }
        }
        assert_eq!(detect(GameGenre::ActionRpg, &frame), None);
    }

    #[test]
    fn a_bright_fill_cap_must_lead_into_a_real_empty_track() {
        let mut frame = test_frame();
        outlined_meter(&mut frame, (44, 82, 104), 41, Rgb([184, 43, 37]));
        for y in 82..85 {
            frame.put_pixel(85, y, Rgb([220, 216, 211]));
        }
        assert_eq!(detect(GameGenre::ActionRpg, &frame), Some(Situation::Boss));
        for y in 81..=85 {
            for x in 86..=148 {
                frame.put_pixel(x, y, Rgb([41, 82, 111]));
            }
        }
        assert_eq!(detect(GameGenre::ActionRpg, &frame), None);
    }

    #[test]
    fn paired_mattes_keep_hud_coordinates_relative_to_the_game() {
        let (pad_x, pad_y) = (25, 13);
        let mut frame = test_frame();
        outlined_meter(&mut frame, (98, 39, 38), 18, Rgb([176, 46, 41]));
        assert_eq!(detect(GameGenre::Auto, &frame), None);
        for (x, y, pixel) in frame.enumerate_pixels_mut() {
            if !(pad_x..FRAME_WIDTH - pad_x).contains(&x)
                || !(pad_y..FRAME_HEIGHT - pad_y).contains(&y)
            {
                *pixel = Rgb([2, 2, 2]);
            }
        }
        assert_eq!(viewport(&frame), (pad_x, pad_y, 142, 82));
        assert_eq!(detect(GameGenre::Auto, &frame), Some(Situation::Boss));
        // One stripe alone is not enough to change the viewport.
        let mut left_only = test_frame();
        for (x, _, pixel) in left_only.enumerate_pixels_mut() {
            if x < pad_x {
                *pixel = Rgb([2, 2, 2]);
            }
        }
        assert_eq!(viewport(&left_only), (0, 0, FRAME_WIDTH, FRAME_HEIGHT));
        // The active area also lets an inset HUD near the bottom count as a boss cue.
        outlined_meter(&mut frame, (74, 79, 66), 15, Rgb([163, 51, 209]));
        assert_eq!(detect(GameGenre::Auto, &frame), Some(Situation::Boss));
    }

    #[test]
    fn rejects_a_compact_player_meter_and_scattered_highlights() {
        let mut frame = test_frame();
        outlined_meter(&mut frame, (9, 82, 48), 28, Rgb([196, 51, 34]));
        assert_eq!(detect(GameGenre::Auto, &frame), None);
        outlined_meter(&mut frame, (80, 84, 70), 41, Rgb([191, 55, 28]));
        for x in 80..150 {
            frame.put_pixel(x, 80, Rgb([51, 66, 59]));
        }
        assert_eq!(detect(GameGenre::Auto, &frame), None);
    }

    #[test]
    fn recognizes_dense_labels_with_separated_strokes_on_boxed_bars() {
        for ((left, top, length), color, light_border) in [
            ((107, 34, 61), Rgb([162, 55, 202]), false),
            ((57, 87, 86), Rgb([195, 39, 58]), true),
        ] {
            let mut frame = test_frame();
            outlined_meter(&mut frame, (left, top, length), 40, color);
            if light_border {
                for y in top - 1..=top + 3 {
                    for x in left - 1..=left + length {
                        if x == left - 1 || x == left + length || y == top - 1 || y == top + 3 {
                            frame.put_pixel(x, y, Rgb([105, 120, 105]));
                        }
                    }
                }
            }
            for (continuous, expected) in [(false, Some(Situation::Boss)), (true, None)] {
                for y in top - 5..top - 3 {
                    for offset in 1..length {
                        let bright = if continuous {
                            offset <= length / 2
                        } else {
                            offset % 6 < 3
                        };
                        let color = if bright {
                            Rgb([213, 210, 202])
                        } else {
                            Rgb([51, 66, 59])
                        };
                        frame.put_pixel(left + offset, y, color);
                    }
                }
                assert_eq!(detect(GameGenre::Auto, &frame), expected);
            }
        }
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
        assert_eq!(detect(GameGenre::Auto, &frame), Some(Situation::LowHealth));
        assert_eq!(detect(GameGenre::Racing, &frame), None);
        for (x, y, pixel) in frame.enumerate_pixels_mut() {
            if x < 21 && y < 12 {
                *pixel = Rgb([61, 73, 68]);
            }
        }
        assert_eq!(
            detect(GameGenre::Shooter, &frame),
            Some(Situation::LowHealth)
        );
        assert_eq!(detect(GameGenre::Auto, &frame), None);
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
