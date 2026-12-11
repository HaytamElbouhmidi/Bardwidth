//! Bardwidth v0.5.0 | Local recognition of labeled visual cues.

use crate::profile::Situation;
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits, RgbImage};
use serde::{Deserialize, Serialize};
use std::{fs::File, io::BufReader, path::Path};

pub const FRAME_WIDTH: u32 = 192;
pub const FRAME_HEIGHT: u32 = 108;
pub const MAX_EXAMPLES: usize = 48;
const COLUMNS: usize = 16;
const ROWS: usize = 6;
const WEIGHTS: [u32; 5] = [3, 3, 3, 2, 1];
const FEATURE_LEN: usize = COLUMNS * ROWS * WEIGHTS.len();
const MAX_FILE_BYTES: u64 = 24 * 1024 * 1024;
const MAX_IMAGE_PIXELS: u64 = 17_000_000;
const MAX_REGIONS: usize = 8;
const SINGLE_MATCH_LIMIT: f32 = 0.065;
const MATCH_LIMIT: f32 = 0.115;
const MIN_MARGIN: f32 = 0.017;

/// Rectangle in thousandths of the full game client frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CueRegion {
    pub x: u16,
    pub y: u16,
    pub width: u16,
    pub height: u16,
}

impl Default for CueRegion {
    fn default() -> Self {
        Self::FULL
    }
}

impl CueRegion {
    pub const FULL: Self = Self::new(0, 0, 1000, 1000);
    pub const PRESETS: [(&str, Self); 6] = [
        ("Full frame", Self::FULL),
        ("Top HUD", Self::new(100, 0, 800, 260)),
        ("Bottom HUD", Self::new(120, 720, 760, 280)),
        ("Center", Self::new(200, 230, 600, 540)),
        ("Right HUD", Self::new(690, 180, 310, 820)),
        ("Bottom center HUD", Self::new(315, 810, 370, 190)),
    ];

    pub const fn new(x: u16, y: u16, width: u16, height: u16) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    pub fn is_valid(self) -> bool {
        self.width >= 16
            && self.height >= 16
            && u32::from(self.x) + u32::from(self.width) <= 1000
            && u32::from(self.y) + u32::from(self.height) <= 1000
    }

    pub fn name(self) -> &'static str {
        Self::PRESETS
            .iter()
            .find(|(_, preset)| *preset == self)
            .map_or("Custom region", |(name, _)| name)
    }

    fn bounds(self, image: &RgbImage) -> (u32, u32, u32, u32) {
        let (width, height) = image.dimensions();
        let x = (u32::from(self.x) * width / 1000).min(width - 1);
        let y = (u32::from(self.y) * height / 1000).min(height - 1);
        let right = ((u32::from(self.x) + u32::from(self.width)) * width)
            .div_ceil(1000)
            .clamp(x + 1, width);
        let bottom = ((u32::from(self.y) + u32::from(self.height)) * height)
            .div_ceil(1000)
            .clamp(y + 1, height);
        (x, y, right - x, bottom - y)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CueExample {
    pub region: CueRegion,
    /// A neutral example represents the same region without the cue.
    pub situation: Option<Situation>,
    features: Vec<u8>,
}

impl CueExample {
    pub fn from_file(
        path: &Path,
        region: CueRegion,
        situation: Option<Situation>,
    ) -> Result<Self, String> {
        if !region.is_valid() {
            return Err("The capture region must fit inside the game window.".into());
        }
        let source =
            File::open(path).map_err(|error| format!("Could not open the screenshot. {error}"))?;
        let metadata = source
            .metadata()
            .map_err(|error| format!("Could not check the screenshot. {error}"))?;
        if !metadata.is_file() || metadata.len() > MAX_FILE_BYTES {
            return Err("Choose a PNG or JPEG screenshot no larger than 24 MiB.".into());
        }
        let mut reader = ImageReader::new(BufReader::new(source))
            .with_guessed_format()
            .map_err(|error| format!("Could not identify the screenshot. {error}"))?;
        if !matches!(reader.format(), Some(ImageFormat::Png | ImageFormat::Jpeg)) {
            return Err("Choose a PNG or JPEG screenshot.".into());
        }
        let mut limits = Limits::default();
        limits.max_image_width = Some(8192);
        limits.max_image_height = Some(8192);
        limits.max_alloc = Some(96 * 1024 * 1024);
        reader.limits(limits);
        let decoder = reader
            .into_decoder()
            .map_err(|error| format!("Could not read the screenshot. {error}"))?;
        let (width, height) = decoder.dimensions();
        if width < 32
            || height < 32
            || u64::from(width) * u64::from(height) > MAX_IMAGE_PIXELS
            || decoder.total_bytes() > 96 * 1024 * 1024
        {
            return Err("Choose a screenshot with at least 32 pixels per side, up to 17 megapixels and 96 MiB decoded.".into());
        }
        let frame = DynamicImage::from_decoder(decoder)
            .map_err(|error| format!("Could not decode the screenshot. {error}"))?
            .thumbnail_exact(FRAME_WIDTH, FRAME_HEIGHT)
            .into_rgb8();
        Self::from_frame(&frame, region, situation)
            .ok_or_else(|| "Could not extract visual features from the screenshot.".into())
    }

    /// Extract the same features used at playback time. Only the descriptor is saved.
    pub fn from_frame(
        frame: &RgbImage,
        region: CueRegion,
        situation: Option<Situation>,
    ) -> Option<Self> {
        if !region.is_valid() || frame.width() == 0 || frame.height() == 0 {
            return None;
        }
        Some(Self {
            region,
            situation,
            features: describe(&normalized(frame), region),
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CueMatch {
    pub situation: Situation,
    /// Similarity from 0 to 100. This value is neither a probability nor an accuracy claim.
    pub score: u8,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CueModel {
    samples: Vec<CueExample>,
}

impl CueModel {
    pub fn len(&self) -> usize {
        self.samples.len()
    }

    pub fn is_empty(&self) -> bool {
        self.samples.is_empty()
    }

    pub fn samples(&self) -> &[CueExample] {
        &self.samples
    }

    pub fn remove(&mut self, index: usize) -> bool {
        if index >= self.samples.len() {
            return false;
        }
        self.samples.remove(index);
        true
    }

    /// Keep a bounded set of distinct examples so prediction cost stays predictable.
    pub fn add(&mut self, example: CueExample) -> bool {
        if !example.region.is_valid()
            || example.features.len() != FEATURE_LEN
            || self.samples.len() >= MAX_EXAMPLES
        {
            return false;
        }
        let mut regions = Vec::new();
        for old in &self.samples {
            if old.region == example.region
                && old.situation == example.situation
                && old.features == example.features
            {
                return false;
            }
            if !regions.contains(&old.region) {
                regions.push(old.region);
            }
        }
        if regions.len() >= MAX_REGIONS && !regions.contains(&example.region) {
            return false;
        }
        self.samples.push(example);
        true
    }

    pub fn predict(&self, image: &RgbImage) -> Option<CueMatch> {
        if self.samples.is_empty() || image.width() == 0 || image.height() == 0 {
            return None;
        }
        let frame = normalized(image);
        let mut regions = Vec::new();
        for sample in self.samples.iter().take(MAX_EXAMPLES) {
            if sample.region.is_valid()
                && !regions.contains(&sample.region)
                && regions.len() < MAX_REGIONS
            {
                regions.push(sample.region);
            }
        }
        let best = regions
            .into_iter()
            .filter_map(|r| self.match_region(&frame, r))
            .min_by(|(_, lhs), (_, rhs)| lhs.total_cmp(rhs));
        best.map(|(situation, distance)| CueMatch {
            situation,
            score: ((1.0 - distance * 2.0).clamp(0.0, 1.0) * 100.0).round() as u8,
        })
    }

    fn match_region(&self, frame: &RgbImage, region: CueRegion) -> Option<(Situation, f32)> {
        let features = describe(frame, region);
        let mut groups: Vec<Neighbors> = Vec::new();
        for sample in self
            .samples
            .iter()
            .take(MAX_EXAMPLES)
            .filter(|sample| sample.region == region && sample.features.len() == FEATURE_LEN)
        {
            let distance = distance(&features, &sample.features);
            if let Some(group) = groups
                .iter_mut()
                .find(|group| group.label == sample.situation)
            {
                group.observe(distance);
            } else {
                groups.push(Neighbors {
                    label: sample.situation,
                    nearest: distance,
                    second: f32::INFINITY,
                });
            }
        }
        groups.sort_by(|lhs, rhs| lhs.distance().total_cmp(&rhs.distance()));
        let best = groups.first()?;
        let label = best.label?;
        let distance = best.distance();
        let limit = if groups.len() == 1 || !best.second.is_finite() {
            SINGLE_MATCH_LIMIT
        } else {
            MATCH_LIMIT
        };
        if distance > limit
            || groups
                .get(1)
                .is_some_and(|other| other.distance() - distance < MIN_MARGIN)
        {
            return None;
        }
        Some((label, distance))
    }
}

fn normalized(image: &RgbImage) -> std::borrow::Cow<'_, RgbImage> {
    if image.dimensions() == (FRAME_WIDTH, FRAME_HEIGHT) {
        std::borrow::Cow::Borrowed(image)
    } else {
        std::borrow::Cow::Owned(image::imageops::thumbnail(image, FRAME_WIDTH, FRAME_HEIGHT))
    }
}

struct Neighbors {
    label: Option<Situation>,
    nearest: f32,
    second: f32,
}

impl Neighbors {
    fn observe(&mut self, distance: f32) {
        if distance < self.nearest {
            self.second = self.nearest;
            self.nearest = distance;
        } else if distance < self.second {
            self.second = distance;
        }
    }

    fn distance(&self) -> f32 {
        self.nearest + (self.second - self.nearest).min(0.12) * 0.25
    }
}

fn describe(image: &RgbImage, region: CueRegion) -> Vec<u8> {
    let (x, y, width, height) = region.bounds(image);
    let mut features = Vec::with_capacity(FEATURE_LEN);
    for row in 0..ROWS as u32 {
        let top = y + row * height / ROWS as u32;
        let bottom = y + ((row + 1) * height).div_ceil(ROWS as u32);
        for column in 0..COLUMNS as u32 {
            let left = x + column * width / COLUMNS as u32;
            let right = x + ((column + 1) * width).div_ceil(COLUMNS as u32);
            let count = (bottom - top) * (right - left);
            let mut totals = [0_u32; 4];
            let mut darkest = 255;
            let mut lightest = 0;
            for py in top..bottom {
                for px in left..right {
                    let [r, g, b] = image.get_pixel(px, py).0.map(u32::from);
                    let luma = (54 * r + 183 * g + 19 * b) / 256;
                    totals[0] += luma;
                    totals[1] += (r.saturating_sub(g.max(b)) * 2).min(255);
                    totals[2] += (g.saturating_sub(r.max(b)) * 2).min(255);
                    totals[3] += (b.saturating_sub(r.max(g)) * 2).min(255);
                    darkest = darkest.min(luma);
                    lightest = lightest.max(luma);
                }
            }
            features.extend(totals.map(|sum| (sum / count) as u8));
            features.push((lightest - darkest) as u8);
        }
    }
    features
}

fn distance(lhs: &[u8], rhs: &[u8]) -> f32 {
    let sum: u32 = lhs
        .iter()
        .zip(rhs)
        .zip(WEIGHTS.into_iter().cycle())
        .map(|((&left, &right), weight)| u32::from(left.abs_diff(right)) * weight)
        .sum();
    let max = 255 * COLUMNS as u32 * ROWS as u32 * WEIGHTS.iter().sum::<u32>();
    sum as f32 / max as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgb;

    fn frame(bg: [u8; 3], bar: [u8; 3], length: u32) -> RgbImage {
        RgbImage::from_fn(FRAME_WIDTH, FRAME_HEIGHT, |x, y| {
            if (90..101).contains(&y) && x >= 42 && x < 42 + length {
                Rgb(bar)
            } else {
                Rgb(bg)
            }
        })
    }

    #[test]
    fn matches_a_static_boss_bar_in_its_region_and_rejects_neutral() {
        let region = CueRegion::new(200, 810, 600, 160);
        let mut model = CueModel::default();
        let first = frame([23, 27, 25], [208, 42, 36], 99);
        let second = frame([33, 38, 34], [190, 35, 27], 91);
        let neutral = frame([29, 31, 29], [0, 0, 0], 0);
        assert!(model.add(CueExample::from_frame(&first, region, Some(Situation::Boss)).unwrap()));
        assert!(model.add(CueExample::from_frame(&second, region, Some(Situation::Boss)).unwrap()));
        assert!(model.add(CueExample::from_frame(&neutral, region, None).unwrap()));
        let test = frame([27, 32, 28], [196, 39, 31], 95);
        assert_eq!(model.predict(&test).unwrap().situation, Situation::Boss);
        assert!(model.predict(&neutral).is_none());
        let unknown = RgbImage::from_pixel(FRAME_WIDTH, FRAME_HEIGHT, Rgb([15, 82, 210]));
        assert!(model.predict(&unknown).is_none());
    }

    #[test]
    fn conflicting_labels_abstain_and_identical_examples_do_not_duplicate() {
        let image = frame([23, 27, 25], [99, 178, 86], 120);
        let mut model = CueModel::default();
        let region = CueRegion::PRESETS[5].1;
        let sample = CueExample::from_frame(&image, region, Some(Situation::Boss)).unwrap();
        assert!(model.add(sample.clone()));
        assert!(!model.add(sample));
        assert!(model.add(CueExample::from_frame(&image, region, None).unwrap()));
        assert!(model.predict(&image).is_none());
        assert!(model.remove(1));
        assert_eq!(model.predict(&image).unwrap().situation, Situation::Boss);
        assert!(!model.remove(1));
    }

    #[test]
    fn saves_descriptors_and_rejects_invalid_regions() {
        let image = frame([27, 31, 29], [190, 33, 27], 110);
        let mut model = CueModel::default();
        let invalid = CueRegion::new(65535, 10, 400, 20);
        assert!(CueExample::from_frame(&image, invalid, None).is_none());
        let region = CueRegion::new(0, 850, 1000, 150);
        let sample = CueExample::from_frame(&image, region, Some(Situation::Boss)).unwrap();
        assert!(model.add(sample));
        let saved = serde_json::to_string(&model).unwrap();
        let restored: CueModel = serde_json::from_str(&saved).unwrap();
        assert_eq!(restored.len(), 1);
        assert_eq!(restored.samples()[0].features.len(), FEATURE_LEN);
        assert_eq!(restored.predict(&image).unwrap().situation, Situation::Boss);
    }

    #[test]
    fn trains_from_a_png_and_matches_the_same_full_client_at_another_size() {
        let original = frame([29, 30, 29], [190, 33, 27], 110);
        let region = CueRegion::new(200, 810, 600, 160);
        let path =
            std::env::temp_dir().join(format!("bardwidth-cue-qa-{}.png", std::process::id()));
        let resized = image::imageops::resize(
            &original,
            FRAME_WIDTH * 2,
            FRAME_HEIGHT * 2,
            image::imageops::FilterType::Nearest,
        );
        resized.save(&path).unwrap();
        let sample = CueExample::from_file(&path, region, Some(Situation::Boss));
        std::fs::remove_file(&path).unwrap();
        let mut model = CueModel::default();
        assert!(model.add(sample.unwrap()));
        assert_eq!(model.predict(&original).unwrap().situation, Situation::Boss);
    }
}
