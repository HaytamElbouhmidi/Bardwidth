//! Bardwidth v0.19.0 | Verified fresh loss from a stable in-world health meter.

use super::{SAMPLE_HEIGHT, SAMPLE_WIDTH, color_gap, neutral_cap, viewport};
use crate::profile::GameGenre;
use image::{GenericImageView, Rgb, RgbImage};
use std::{
    borrow::Cow,
    time::{Duration, Instant},
};

const MAX_METERS: usize = 16;
const MIN_SAMPLE_GAP: Duration = Duration::from_millis(100);
const MAX_SAMPLE_GAP: Duration = Duration::from_millis(1_000);
const LOSS_WINDOW: Duration = Duration::from_secs(2);
const CONFIRMED_HOLD: Duration = Duration::from_millis(750);

#[derive(Clone, Copy, Eq, PartialEq)]
enum Color {
    Red,
    Green,
    Gold,
}

fn health_color([r, g, b]: [u8; 3]) -> Option<Color> {
    if r >= 140
        && g >= 110
        && u16::from(g) <= u16::from(r) + 20
        && r.saturating_sub(g) <= 100
        && r.min(g).saturating_sub(b) >= 50
    {
        Some(Color::Gold)
    } else if r >= 95 && r.saturating_sub(g.max(b)) >= 35 {
        Some(Color::Red)
    } else if g >= 105 && g.saturating_sub(r) >= 20 && g.saturating_sub(b) >= 35 {
        Some(Color::Green)
    } else {
        None
    }
}

fn meter_track(pixel: [u8; 3], fill: [u8; 3]) -> bool {
    let maximum = *pixel.iter().max().unwrap();
    let minimum = *pixel.iter().min().unwrap();
    maximum <= 96
        && maximum - minimum <= 64
        && maximum.saturating_add(50) <= *fill.iter().max().unwrap()
}

fn blended_edge(pixel: [u8; 3], fill: [u8; 3], track: [u8; 3]) -> bool {
    pixel
        .into_iter()
        .zip(fill.into_iter().zip(track))
        .all(|(value, (fill, track))| {
            value >= fill.min(track).saturating_sub(16)
                && value <= fill.max(track).saturating_add(16)
        })
}

struct TrackEnd {
    end: u32,
    dark_start: u32,
    reference: [u8; 3],
    neutral_trail: Option<(u32, u32)>,
}

fn dark_end(
    frame: &impl GenericImageView<Pixel = Rgb<u8>>,
    start: u32,
    y: u32,
    fill: [u8; 3],
) -> u32 {
    let reference = frame.get_pixel(start, y).0;
    let mut end = start;
    while end < frame.width() - 1
        && meter_track(frame.get_pixel(end, y).0, fill)
        && color_gap(reference, frame.get_pixel(end, y).0) <= 18
    {
        end += 1;
    }
    end
}

fn track_end(
    frame: &impl GenericImageView<Pixel = Rgb<u8>>,
    fill_end: u32,
    y: u32,
    fill: [u8; 3],
) -> Option<TrackEnd> {
    let mut best: Option<TrackEnd> = None;
    // Damage can leave a neutral trail inside the existing meter frame.
    // Its complete rectangle is checked after the fill height is known.
    let mut trail_end = fill_end;
    let trail_limit = (frame.width() * 7 / 100).max(2);
    while trail_end + 1 < frame.width()
        && trail_end - fill_end <= trail_limit
        && neutral_cap(frame.get_pixel(trail_end, y).0)
    {
        trail_end += 1;
    }
    if (2..=trail_limit).contains(&(trail_end - fill_end))
        && meter_track(frame.get_pixel(trail_end, y).0, fill)
    {
        let end = dark_end(frame, trail_end, y, fill);
        if end > trail_end {
            best = Some(TrackEnd {
                end,
                dark_start: trail_end,
                reference: frame.get_pixel(trail_end, y).0,
                neutral_trail: Some((fill_end, trail_end)),
            });
        }
    }
    // A narrow resampled fill edge can retain its hue over a tinted dark track.
    // The intermediate pixels must connect the same fill to a uniform track.
    for offset in 0..=2 {
        let start = fill_end + offset;
        if start + 2 >= frame.width() {
            break;
        }
        let reference = frame.get_pixel(start, y).0;
        let cap = frame.get_pixel(fill_end, y).0;
        let connected = (offset > 0
            && neutral_cap(cap)
            && (fill_end + 1..start)
                .all(|x| blended_edge(frame.get_pixel(x, y).0, cap, reference)))
            || (fill_end..start).all(|x| blended_edge(frame.get_pixel(x, y).0, fill, reference));
        if !meter_track(reference, fill) || !connected {
            continue;
        }
        let end = dark_end(frame, start, y, fill);
        // A transition cannot invent a track from a single dark edge pixel.
        if end - start >= if offset == 0 { 1 } else { 2 }
            && best.as_ref().is_none_or(|candidate| end > candidate.end)
        {
            best = Some(TrackEnd {
                end,
                dark_start: start,
                reference,
                neutral_trail: None,
            });
        }
    }
    best
}

#[derive(Clone, Copy)]
struct Meter {
    // Bounds and fill use thousandths of the active viewport and full meter.
    left: u16,
    right: u16,
    top: u16,
    bottom: u16,
    fill: u16,
    filled_pixels: u16,
    span_pixels: u16,
    color: Color,
    reference: [u8; 3],
}

impl Meter {
    fn lost_two_pixels(self, other: Self) -> bool {
        let previous = u32::from(self.filled_pixels) * u32::from(other.span_pixels);
        let current = u32::from(other.filled_pixels) * u32::from(self.span_pixels);
        previous.saturating_sub(current) >= 2 * u32::from(self.span_pixels.max(other.span_pixels))
    }

    fn same_track(self, other: Self) -> bool {
        let width = self.right - self.left;
        let other_width = other.right - other.left;
        self.color == other.color
            && color_gap(self.reference, other.reference) <= 40
            && self.left.abs_diff(other.left) <= 35
            && self.top.abs_diff(other.top) <= 35
            && width.abs_diff(other_width) <= 12
            && u32::from(width.min(other_width)) * 10 >= u32::from(width.max(other_width)) * 9
            && (self.bottom - self.top).abs_diff(other.bottom - other.top) <= 10
    }
}

struct Track {
    meter: Meter,
    first_loss: Option<Instant>,
    losses: u8,
    depletion: u16,
    confirmed_until: Option<Instant>,
}

impl Track {
    fn new(meter: Meter) -> Self {
        Self {
            meter,
            first_loss: None,
            losses: 0,
            depletion: 0,
            confirmed_until: None,
        }
    }

    fn advance(mut self, meter: Meter, now: Instant) -> Self {
        if self
            .first_loss
            .is_some_and(|time| now.saturating_duration_since(time) > LOSS_WINDOW)
        {
            // Expired evidence cannot hide new damage in this fresh sample.
            self.first_loss = None;
            self.losses = 0;
            self.depletion = 0;
            self.confirmed_until = None;
        }
        // Healing or a discontinuous jump starts a new observation sequence.
        // Quantization alone cannot count as damage at this bounded sample size.
        if meter.fill > self.meter.fill.saturating_add(5)
            || self.meter.fill.saturating_sub(meter.fill) > 500
        {
            return Self::new(meter);
        }
        let confirm_pending =
            self.confirmed_until.is_none() && self.losses > 0 && self.depletion >= 100;
        let decrease = self.meter.fill.saturating_sub(meter.fill);
        if decrease >= 30 && self.meter.lost_two_pixels(meter) {
            self.first_loss.get_or_insert(now);
            self.losses = self.losses.saturating_add(1);
            self.depletion = self.depletion.saturating_add(decrease);
            if self.losses >= 2 && self.depletion >= 100 {
                self.confirmed_until = Some(now + CONFIRMED_HOLD);
            }
        }
        // A material loss needs a later fresh sample with the same intact meter.
        // Consuming it prevents an unchanged depleted bar from renewing the hold.
        if confirm_pending && self.confirmed_until.is_none() {
            self.confirmed_until = Some(now + CONFIRMED_HOLD);
        }
        self.meter = meter;
        self
    }
}

/// This tracker only consumes fresh visual captures. The caller clears it when
/// the source, source content epoch or capture availability changes.
#[derive(Default)]
pub(crate) struct CombatTracker {
    tracks: Vec<Track>,
    observed: Option<Instant>,
    geometry: Option<(u32, u32, u32, u32)>,
    genre: Option<GameGenre>,
}

impl CombatTracker {
    pub(crate) fn reset(&mut self) {
        *self = Self::default();
    }

    pub(crate) fn observe(&mut self, genre: GameGenre, frame: &RgbImage, now: Instant) -> bool {
        if !matches!(
            genre,
            GameGenre::Auto
                | GameGenre::ActionRpg
                | GameGenre::ActionAdventure
                | GameGenre::Moba
                | GameGenre::Shooter
                | GameGenre::Survival
        ) || frame.width() < 64
            || frame.height() < 36
        {
            self.reset();
            return false;
        }
        let sampled = if frame.width() <= SAMPLE_WIDTH && frame.height() <= SAMPLE_HEIGHT {
            Cow::Borrowed(frame)
        } else {
            Cow::Owned(image::imageops::thumbnail(
                frame,
                SAMPLE_WIDTH,
                SAMPLE_HEIGHT,
            ))
        };
        let geometry = viewport(&sampled);
        if self.geometry != Some(geometry)
            || self.genre != Some(genre)
            || self.observed.is_some_and(|previous| {
                now.checked_duration_since(previous)
                    .is_none_or(|age| age > MAX_SAMPLE_GAP)
            })
        {
            self.reset();
        }
        if self
            .observed
            .is_some_and(|previous| now.saturating_duration_since(previous) < MIN_SAMPLE_GAP)
        {
            return false;
        }
        self.geometry = Some(geometry);
        self.genre = Some(genre);
        self.observed = Some(now);
        let (x, y, width, height) = geometry;
        let active = sampled.view(x, y, width, height);
        let visible = meters(&*active);
        let mut previous: Vec<_> = self.tracks.drain(..).map(Some).collect();
        self.tracks = visible
            .iter()
            .copied()
            .map(|meter| {
                let candidates: Vec<_> = previous
                    .iter()
                    .enumerate()
                    .filter_map(|(index, track)| {
                        track
                            .as_ref()
                            .is_some_and(|track| track.meter.same_track(meter))
                            .then_some(index)
                    })
                    .collect();
                if let [index] = candidates.as_slice() {
                    let old = previous[*index].as_ref().unwrap();
                    let unambiguous = visible
                        .iter()
                        .filter(|&&candidate| old.meter.same_track(candidate))
                        .count()
                        == 1;
                    if unambiguous {
                        return previous[*index].take().unwrap().advance(meter, now);
                    }
                }
                Track::new(meter)
            })
            .collect();
        self.tracks
            .iter()
            .any(|track| track.confirmed_until.is_some_and(|until| now < until))
    }
}

fn meters(frame: &impl GenericImageView<Pixel = Rgb<u8>>) -> Vec<Meter> {
    let (width, height) = frame.dimensions();
    if width < 64 || height < 36 {
        return Vec::new();
    }
    let mut found: Vec<Meter> = Vec::new();
    // Exclude the outer player HUD. A colored resource meter at a screen edge
    // cannot become combat evidence even when the player changes its value.
    for y in height / 14..height * 4 / 5 {
        let mut x = width / 12;
        while x < width * 11 / 12 {
            let Some(color) = health_color(frame.get_pixel(x, y).0) else {
                x += 1;
                continue;
            };
            let start = x;
            x += 1;
            while x < width - 1
                && (health_color(frame.get_pixel(x, y).0) == Some(color)
                    || (x > start + 2
                        && x + 2 < width
                        && health_color(frame.get_pixel(x + 1, y).0) == Some(color)
                        && health_color(frame.get_pixel(x + 2, y).0) == Some(color)))
            {
                x += 1;
            }
            let fill_end = x;
            let fill_width = fill_end - start;
            if fill_width < 4 || fill_width > width * 14 / 100 {
                continue;
            }
            let fill_reference = frame.get_pixel(start + fill_width / 2, y).0;
            let track = track_end(frame, fill_end, y, fill_reference).unwrap_or(TrackEnd {
                end: fill_end,
                dark_start: fill_end,
                reference: frame.get_pixel(fill_end, y).0,
                neutral_trail: None,
            });
            let end = track.end;
            let track_reference = track.reference;
            let span = end - start;
            if span < (width / 40).max(10) || span > width * 14 / 100 || end >= width * 11 / 12 {
                continue;
            }
            let probes = [
                start + fill_width / 5,
                start + fill_width / 2,
                start + fill_width * 4 / 5,
            ];
            let fill_at = |row| {
                probes
                    .iter()
                    .filter(|&&column| health_color(frame.get_pixel(column, row).0) == Some(color))
                    .count()
                    >= 2
            };
            let max_height = (height / 40).max(2);
            let mut top = y;
            let mut bottom = y;
            while top > 1 && y - top <= max_height && fill_at(top - 1) {
                top -= 1;
            }
            while bottom + 2 < height && bottom - y <= max_height && fill_at(bottom + 1) {
                bottom += 1;
            }
            if bottom - top + 1 > max_height || top < height / 14 || bottom >= height * 4 / 5 {
                continue;
            }
            let reference = frame.get_pixel(probes[1], y).0;
            let outlined = probes.iter().all(|&column| {
                let fill = frame.get_pixel(column, y).0;
                color_gap(reference, fill) <= 35
                    && color_gap(fill, frame.get_pixel(column, top - 1).0) >= 30
                    && color_gap(fill, frame.get_pixel(column, bottom + 1).0) >= 30
                    && health_color(frame.get_pixel(column, top - 1).0) != Some(color)
                    && health_color(frame.get_pixel(column, bottom + 1).0) != Some(color)
            }) && color_gap(reference, frame.get_pixel(start - 1, y).0) >= 30;
            if !outlined {
                continue;
            }
            if let Some((trail_start, trail_end)) = track.neutral_trail
                && ((trail_end - trail_start) * 2 > span
                    || !(trail_start..trail_end).all(|column| {
                        (top..=bottom).all(|row| neutral_cap(frame.get_pixel(column, row).0))
                            && color_gap(
                                frame.get_pixel(column, top).0,
                                frame.get_pixel(column, top - 1).0,
                            ) >= 30
                            && color_gap(
                                frame.get_pixel(column, bottom).0,
                                frame.get_pixel(column, bottom + 1).0,
                            ) >= 30
                    }))
            {
                continue;
            }
            let empty = end - track.dark_start;
            if empty > 2 {
                let track_x = track.dark_start + empty / 2;
                if !(top..=bottom)
                    .all(|row| color_gap(track_reference, frame.get_pixel(track_x, row).0) <= 25)
                    || color_gap(track_reference, frame.get_pixel(track_x, top - 1).0) < 18
                    || color_gap(track_reference, frame.get_pixel(track_x, bottom + 1).0) < 18
                    || color_gap(track_reference, frame.get_pixel(end, y).0) < 18
                {
                    continue;
                }
            } else if color_gap(reference, frame.get_pixel(end, y).0) < 30 {
                continue;
            }
            let meter = Meter {
                left: (start * 1_000 / width) as u16,
                right: (end * 1_000 / width) as u16,
                top: (top * 1_000 / height) as u16,
                bottom: ((bottom + 1) * 1_000 / height) as u16,
                fill: (fill_width * 1_000 / span) as u16,
                filled_pixels: fill_width as u16,
                span_pixels: span as u16,
                color,
                reference,
            };
            if found.iter().any(|existing| {
                existing.left.abs_diff(meter.left) <= 6
                    && existing.right.abs_diff(meter.right) <= 6
                    && existing.top.abs_diff(meter.top) <= 6
            }) {
                continue;
            }
            found.push(meter);
            if found.len() > MAX_METERS {
                // A dense or ambiguous layout must not silently discard alternatives.
                return Vec::new();
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(fill: u32, left: u32, top: u32, width: u32) -> RgbImage {
        let mut frame = RgbImage::from_fn(SAMPLE_WIDTH, SAMPLE_HEIGHT, |x, y| {
            let texture = ((x * 7 + y * 11) % 31) as u8;
            Rgb([41 + texture, 54 + texture, 44 + texture])
        });
        draw_meter(&mut frame, fill, left, top, width);
        frame
    }

    fn draw_meter(frame: &mut RgbImage, fill: u32, left: u32, top: u32, width: u32) {
        for y in top - 1..=top + 3 {
            for x in left - 1..=left + width {
                let color = if y == top - 1 || y == top + 3 || x == left - 1 || x == left + width {
                    Rgb([113, 119, 114])
                } else if x < left + fill {
                    Rgb([182, 42, 37])
                } else {
                    Rgb([21, 22, 23])
                };
                frame.put_pixel(x, y, color);
            }
        }
    }

    fn observe(tracker: &mut CombatTracker, start: Instant, tick: u64, fill: u32) -> bool {
        tracker.observe(
            GameGenre::Moba,
            &frame(fill, 140, 70, 46),
            start + Duration::from_millis(tick * 250),
        )
    }

    #[test]
    fn two_decreases_of_the_same_visible_meter_confirm_combat() {
        let mut tracker = CombatTracker::default();
        let now = Instant::now();
        assert!(!observe(&mut tracker, now, 0, 38));
        assert!(!observe(&mut tracker, now, 1, 33));
        assert!(observe(&mut tracker, now, 2, 27));
        assert!(observe(&mut tracker, now, 3, 27));
        assert!(!observe(&mut tracker, now, 6, 27));
    }

    #[test]
    fn exact_two_pixel_losses_are_not_rejected_by_ratio_rounding() {
        let now = Instant::now();
        let mut tracker = CombatTracker::default();
        for (tick, fill) in [20, 18, 16].into_iter().enumerate() {
            assert_eq!(
                tracker.observe(
                    GameGenre::Moba,
                    &frame(fill, 140, 70, 21),
                    now + Duration::from_millis(tick as u64 * 250),
                ),
                tick == 2,
            );
        }
        let mut tracker = CombatTracker::default();
        for (tick, fill) in [20, 19, 18].into_iter().enumerate() {
            assert!(!tracker.observe(
                GameGenre::Moba,
                &frame(fill, 140, 70, 21),
                now + Duration::from_millis(tick as u64 * 250),
            ));
        }
    }

    #[test]
    fn green_and_gold_health_meters_keep_the_same_temporal_requirements() {
        let now = Instant::now();
        for color in [Rgb([66, 190, 60]), Rgb([236, 193, 44])] {
            let mut tracker = CombatTracker::default();
            for (tick, fill) in [38, 32, 26].into_iter().enumerate() {
                let mut sample = frame(fill, 140, 70, 46);
                for pixel in sample.pixels_mut() {
                    if *pixel == Rgb([182, 42, 37]) {
                        *pixel = color;
                    }
                }
                assert_eq!(
                    tracker.observe(
                        GameGenre::ActionRpg,
                        &sample,
                        now + Duration::from_millis(tick as u64 * 250),
                    ),
                    tick == 2,
                );
            }
        }
        for color in [Rgb([50, 100, 220]), Rgb([180, 180, 180])] {
            let mut tracker = CombatTracker::default();
            for (tick, fill) in [38, 32, 26].into_iter().enumerate() {
                let mut sample = frame(fill, 140, 70, 46);
                for pixel in sample.pixels_mut() {
                    if *pixel == Rgb([182, 42, 37]) {
                        *pixel = color;
                    }
                }
                assert!(!tracker.observe(
                    GameGenre::ActionRpg,
                    &sample,
                    now + Duration::from_millis(tick as u64 * 250),
                ));
            }
        }
    }

    #[test]
    fn tinted_tracks_and_blended_edges_keep_the_complete_meter_geometry() {
        let now = Instant::now();
        for white_cap in [false, true] {
            let mut tracker = CombatTracker::default();
            for (tick, fill) in [38, 32, 26].into_iter().enumerate() {
                let mut sample = frame(fill, 140, 70, 46);
                for pixel in sample.pixels_mut() {
                    if *pixel == Rgb([182, 42, 37]) {
                        *pixel = Rgb([224, 190, 52]);
                    } else if *pixel == Rgb([21, 22, 23]) {
                        *pixel = Rgb([70, 25, 30]);
                    }
                }
                for y in 70..73 {
                    if white_cap {
                        sample.put_pixel(140 + fill, y, Rgb([194, 198, 196]));
                    } else {
                        sample.put_pixel(140 + fill, y, Rgb([130, 85, 40]));
                        sample.put_pixel(141 + fill, y, Rgb([100, 40, 30]));
                    }
                }
                let visible = meters(&sample);
                assert_eq!(visible.len(), 1);
                assert_eq!(visible[0].left, (140 * 1_000 / SAMPLE_WIDTH) as u16);
                assert_eq!(visible[0].right, (186 * 1_000 / SAMPLE_WIDTH) as u16);
                assert_eq!(visible[0].fill, (fill * 1_000 / 46) as u16);
                assert_eq!(
                    tracker.observe(
                        GameGenre::ActionRpg,
                        &sample,
                        now + Duration::from_millis(tick as u64 * 250),
                    ),
                    tick == 2,
                );
            }
        }
    }

    #[test]
    fn unrelated_or_wide_color_gaps_cannot_create_a_complete_damage_track() {
        let now = Instant::now();
        for (gap, color) in [(3, Rgb([130, 85, 40])), (1, Rgb([130, 50, 190]))] {
            let mut tracker = CombatTracker::default();
            for (tick, fill) in [38, 32, 26].into_iter().enumerate() {
                let mut sample = frame(fill, 140, 70, 46);
                for pixel in sample.pixels_mut() {
                    if *pixel == Rgb([182, 42, 37]) {
                        *pixel = Rgb([224, 190, 52]);
                    }
                }
                for y in 70..73 {
                    for x in 140 + fill..140 + fill + gap {
                        sample.put_pixel(x, y, color);
                    }
                }
                assert!(!tracker.observe(
                    GameGenre::ActionRpg,
                    &sample,
                    now + Duration::from_millis(tick as u64 * 250),
                ));
            }
        }
    }

    #[test]
    fn a_short_dark_entry_does_not_hide_a_farther_valid_track() {
        let mut sample = frame(13, 140, 70, 21);
        for y in 70..73 {
            sample.put_pixel(153, y, Rgb([31, 7, 10]));
            for x in 154..161 {
                sample.put_pixel(x, y, Rgb([9, 1, 3]));
            }
        }
        let visible = meters(&sample);
        assert_eq!(visible.len(), 1);
        assert_eq!(visible[0].span_pixels, 21);
        assert_eq!(visible[0].filled_pixels, 13);
        assert_eq!(visible[0].fill, 619);
    }

    #[test]
    fn a_neutral_cap_can_blend_once_into_the_same_dark_track() {
        let mut sample = frame(38, 140, 70, 46);
        for y in 70..73 {
            sample.put_pixel(178, y, Rgb([196, 198, 196]));
            sample.put_pixel(179, y, Rgb([69, 62, 64]));
            for x in 180..186 {
                sample.put_pixel(x, y, Rgb([9, 1, 3]));
            }
        }
        let visible = meters(&sample);
        assert_eq!(visible.len(), 1);
        assert_eq!(visible[0].span_pixels, 46);
        assert_eq!(visible[0].filled_pixels, 38);
    }

    #[test]
    fn a_damage_trail_preserves_the_complete_visible_frame() {
        let now = Instant::now();
        let mut tracker = CombatTracker::default();
        for (tick, fill) in [38, 30, 22].into_iter().enumerate() {
            let mut sample = frame(fill, 140, 70, 46);
            for y in 70..73 {
                for x in 140 + fill..178 {
                    sample.put_pixel(x, y, Rgb([202, 206, 204]));
                }
            }
            let visible = meters(&sample);
            assert_eq!(visible.len(), 1);
            assert_eq!(visible[0].right, (186 * 1_000 / SAMPLE_WIDTH) as u16);
            assert_eq!(visible[0].fill, (fill * 1_000 / 46) as u16);
            assert_eq!(
                tracker.observe(
                    GameGenre::Moba,
                    &sample,
                    now + Duration::from_millis(tick as u64 * 250),
                ),
                tick == 2,
            );
        }
    }

    #[test]
    fn a_bright_region_without_the_complete_frame_cannot_be_a_damage_trail() {
        let now = Instant::now();
        for erase_top in [false, true] {
            let mut tracker = CombatTracker::default();
            for (tick, fill) in [38, 30, 22].into_iter().enumerate() {
                let mut sample = frame(fill, 140, 70, 46);
                for y in 70..73 {
                    for x in 140 + fill..178 {
                        sample.put_pixel(x, y, Rgb([202, 206, 204]));
                    }
                }
                for x in 140 + fill..178 {
                    sample.put_pixel(x, if erase_top { 69 } else { 73 }, Rgb([202, 206, 204]));
                }
                assert!(!tracker.observe(
                    GameGenre::Moba,
                    &sample,
                    now + Duration::from_millis(tick as u64 * 250),
                ));
            }
        }
    }

    #[test]
    fn static_meters_and_animated_scenery_do_not_signal_combat() {
        let now = Instant::now();
        let mut tracker = CombatTracker::default();
        for tick in 0..8 {
            assert!(!observe(&mut tracker, now, tick, 38));
        }
        for tick in 8..16 {
            let mut sample = frame(38, 140, 70, 46);
            for y in 120..180 {
                for x in 40..300 {
                    sample.put_pixel(x, y, Rgb([40, 70, 100 + (tick % 2) as u8 * 80]));
                }
            }
            assert!(!tracker.observe(
                GameGenre::Moba,
                &sample,
                now + Duration::from_millis(tick * 250),
            ));
        }
    }

    #[test]
    fn one_material_loss_needs_fresh_confirmation_and_is_consumed() {
        let now = Instant::now();
        let mut tracker = CombatTracker::default();
        assert!(!observe(&mut tracker, now, 0, 38));
        assert!(!observe(&mut tracker, now, 1, 27));
        assert!(!tracker.observe(
            GameGenre::Moba,
            &frame(27, 140, 70, 46),
            now + Duration::from_millis(300),
        ));
        assert!(observe(&mut tracker, now, 2, 27));
        assert!(observe(&mut tracker, now, 3, 27));
        assert!(observe(&mut tracker, now, 4, 27));
        for tick in 5..20 {
            assert!(!observe(&mut tracker, now, tick, 27));
        }
    }

    #[test]
    fn one_frame_fill_flicker_and_healing_cannot_confirm_pending_damage() {
        let now = Instant::now();
        for healed_fill in [33, 38] {
            let mut tracker = CombatTracker::default();
            assert!(!observe(&mut tracker, now, 0, 38));
            assert!(!observe(&mut tracker, now, 1, 27));
            assert!(!observe(&mut tracker, now, 2, healed_fill));
            assert!(!observe(&mut tracker, now, 3, healed_fill));
        }
    }

    #[test]
    fn a_new_loss_at_evidence_expiry_can_confirm_without_reusing_old_damage() {
        let now = Instant::now();
        let mut tracker = CombatTracker::default();
        assert!(!observe(&mut tracker, now, 0, 38));
        assert!(!observe(&mut tracker, now, 1, 27));
        assert!(observe(&mut tracker, now, 2, 27));
        assert!(observe(&mut tracker, now, 3, 27));
        assert!(observe(&mut tracker, now, 4, 27));
        for tick in 5..10 {
            assert!(!observe(&mut tracker, now, tick, 27));
        }
        assert!(!observe(&mut tracker, now, 10, 16));
        assert!(observe(&mut tracker, now, 11, 16));
        assert!(observe(&mut tracker, now, 12, 16));
        assert!(observe(&mut tracker, now, 13, 16));
        for tick in 14..24 {
            assert!(!observe(&mut tracker, now, tick, 16));
        }
    }

    #[test]
    fn missing_identity_and_expired_pending_damage_cannot_confirm() {
        let now = Instant::now();
        let mut tracker = CombatTracker::default();
        assert!(!observe(&mut tracker, now, 0, 38));
        assert!(!observe(&mut tracker, now, 1, 27));
        let missing = RgbImage::from_pixel(SAMPLE_WIDTH, SAMPLE_HEIGHT, Rgb([50, 60, 55]));
        assert!(!tracker.observe(GameGenre::Moba, &missing, now + Duration::from_millis(500)));
        assert!(!observe(&mut tracker, now, 3, 27));
        tracker.reset();
        assert!(!observe(&mut tracker, now, 4, 38));
        assert!(!observe(&mut tracker, now, 5, 27));
        assert!(!observe(&mut tracker, now, 10, 27));
        assert!(!observe(&mut tracker, now, 11, 27));
    }

    #[test]
    fn healing_jitter_gaps_and_explicit_source_reset_break_the_sequence() {
        let now = Instant::now();
        let mut tracker = CombatTracker::default();
        for (tick, fill) in [38, 37, 38, 37, 36, 37, 38].into_iter().enumerate() {
            assert!(!observe(&mut tracker, now, tick as u64, fill));
        }
        assert!(!observe(&mut tracker, now, 7, 32));
        assert!(!observe(&mut tracker, now, 8, 38));
        assert!(!observe(&mut tracker, now, 9, 32));
        tracker.reset();
        assert!(!observe(&mut tracker, now, 10, 26));
        assert!(!observe(&mut tracker, now, 11, 21));
        assert!(!observe(&mut tracker, now, 17, 16));
    }

    #[test]
    fn shifted_resized_and_ambiguous_meters_do_not_inherit_damage() {
        let now = Instant::now();
        for (left, top, width) in [(210, 70, 46), (140, 130, 46), (140, 70, 30)] {
            let mut tracker = CombatTracker::default();
            assert!(!observe(&mut tracker, now, 0, 38));
            assert!(!observe(&mut tracker, now, 1, 33));
            assert!(!tracker.observe(
                GameGenre::Moba,
                &frame(22, left, top, width),
                now + Duration::from_millis(500),
            ));
        }
        let mut tracker = CombatTracker::default();
        assert!(!observe(&mut tracker, now, 0, 38));
        assert!(!observe(&mut tracker, now, 1, 33));
        let mut ambiguous = frame(27, 140, 70, 46);
        draw_meter(&mut ambiguous, 27, 140, 76, 46);
        assert!(!tracker.observe(
            GameGenre::Moba,
            &ambiguous,
            now + Duration::from_millis(500)
        ));
    }

    #[test]
    fn screen_edge_resource_widgets_and_unsupported_genres_are_excluded() {
        let now = Instant::now();
        for (left, top) in [(7, 70), (140, 198), (140, 6)] {
            let mut tracker = CombatTracker::default();
            for (tick, fill) in [38, 32, 26].into_iter().enumerate() {
                assert!(!tracker.observe(
                    GameGenre::Moba,
                    &frame(fill, left, top, 46),
                    now + Duration::from_millis(tick as u64 * 250),
                ));
            }
        }
        let mut tracker = CombatTracker::default();
        for (tick, fill) in [38, 32, 26].into_iter().enumerate() {
            assert!(!tracker.observe(
                GameGenre::Racing,
                &frame(fill, 140, 70, 46),
                now + Duration::from_millis(tick as u64 * 250),
            ));
        }
    }
}
