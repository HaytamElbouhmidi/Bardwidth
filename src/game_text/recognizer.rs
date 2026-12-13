//! Bardwidth 0.19.0 | Bounded local text recognition with pinned PaddleOCR models.

use image::RgbImage;
use rten::{Model, ModelOptions};
use rten_imageproc::{BoundingRect, RotatedRect};
use rten_tensor::{Tensor, prelude::*};
use sha2::{Digest, Sha256};
use std::time::Instant;

pub(super) const PRIMARY_BYTES: usize = 4_462_639;
pub(super) const PRIMARY_SHA256: &str =
    "9ef676d6ed3c88256a2d92c640c44f25b0c40947e111b14b8be8f594091563e6";
pub(super) const FALLBACK_BYTES: usize = 7_848_423;
pub(super) const FALLBACK_SHA256: &str =
    "b5f833dfc5d0eb71da397b4efa06ebeee9b431b690a47d6af40d77d8eabc557f";
const FALLBACK_MODEL: &[u8] = include_bytes!("../../assets/models/en-ppocrv5-rec.onnx");

const HEIGHT: usize = 48;
const MIN_WIDTH: usize = 320;
const MAX_WIDTH: usize = 1536;
const MAX_BATCH_WIDTH: usize = 1280;
const MAX_BATCH_LINES: usize = 4;
const MAX_LINES: usize = 64;
const MAX_WORDS_PER_LINE: usize = 512;
const MAX_TEXT_BYTES: usize = 4096;

struct ModelSpec {
    bytes: usize,
    sha256: &'static str,
    dictionary: &'static str,
    dictionary_sha256: &'static str,
    classes: usize,
}

const PRIMARY: ModelSpec = ModelSpec {
    bytes: PRIMARY_BYTES,
    sha256: PRIMARY_SHA256,
    dictionary: include_str!("ppocrv6_dictionary.txt"),
    dictionary_sha256: "c5cbe34ef40c29c4df07ed012bf96569cb69a2d2a01a07027e9f13cb832bd9cd",
    classes: 6906,
};

const FALLBACK: ModelSpec = ModelSpec {
    bytes: FALLBACK_BYTES,
    sha256: FALLBACK_SHA256,
    dictionary: include_str!("en_ppocrv5_dictionary.txt"),
    dictionary_sha256: "e025a66d31f327ba0c232e03f407ae8d105e1e709e7ccb3f408aa778c24e70d6",
    classes: 438,
};

pub(super) struct Recognizer {
    model: Model,
    dictionary: Vec<&'static str>,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct RecognizedLine {
    pub(super) text: String,
    pub(super) bounds: [i32; 4],
    pub(super) mean_character_probability: f32,
}

#[derive(Clone, Copy, Debug)]
struct LineInput {
    index: usize,
    bounds: [i32; 4],
    width: usize,
}

impl Recognizer {
    /// The caller bounds the external read before passing the owned model bytes.
    pub(super) fn primary(bytes: Vec<u8>, prepack: bool) -> Option<Self> {
        if !model_matches(&bytes, &PRIMARY) {
            return None;
        }
        let dictionary = dictionary(&PRIMARY)?;
        let model = ModelOptions::with_all_ops()
            .prepack_weights(prepack)
            .load(bytes)
            .ok()?;
        Some(Self { model, dictionary })
    }

    /// First loading remains part of the caller's original observation deadline.
    pub(super) fn english_fallback() -> Option<Self> {
        if !model_matches(FALLBACK_MODEL, &FALLBACK) {
            return None;
        }
        let dictionary = dictionary(&FALLBACK)?;
        let model = ModelOptions::with_all_ops()
            .prepack_weights(true)
            .load_static_slice(FALLBACK_MODEL)
            .ok()?;
        Some(Self { model, dictionary })
    }

    pub(super) fn read_lines(
        &self,
        frame: &RgbImage,
        lines: &[Vec<RotatedRect>],
        deadline: Option<Instant>,
    ) -> Option<Vec<Option<RecognizedLine>>> {
        read_lines_with(
            frame,
            lines,
            &self.dictionary,
            || deadline.is_none_or(|limit| Instant::now() < limit),
            |input| {
                self.model
                    .run_one(input.view().into(), None)
                    .ok()?
                    .try_into()
                    .ok()
            },
        )
    }
}

fn model_matches(bytes: &[u8], spec: &ModelSpec) -> bool {
    bytes.len() == spec.bytes && format!("{:x}", Sha256::digest(bytes)) == spec.sha256
}

fn dictionary(spec: &ModelSpec) -> Option<Vec<&'static str>> {
    if format!("{:x}", Sha256::digest(spec.dictionary.as_bytes())) != spec.dictionary_sha256 {
        return None;
    }
    let mut labels = Vec::with_capacity(spec.classes);
    labels.push("");
    labels.extend(spec.dictionary.lines());
    labels.push(" ");
    (labels.len() == spec.classes && labels[1..].iter().all(|label| !label.is_empty()))
        .then_some(labels)
}

fn read_lines_with(
    frame: &RgbImage,
    lines: &[Vec<RotatedRect>],
    dictionary: &[&str],
    mut fresh: impl FnMut() -> bool,
    mut infer: impl FnMut(&Tensor<f32>) -> Option<Tensor<f32>>,
) -> Option<Vec<Option<RecognizedLine>>> {
    if !fresh() || dictionary.len() < 2 || !dictionary[0].is_empty() {
        return None;
    }
    let plans = plan_lines(frame, lines)?;
    let batches = batches(plans);
    let mut recognized = vec![None; lines.len()];
    for batch in batches {
        if !fresh() {
            return None;
        }
        let width = batch.iter().map(|line| line.width).max()?;
        let input = prepare_batch(frame, &batch, width)?;
        if !fresh() {
            return None;
        }
        let output = infer(&input)?;
        if !fresh() {
            return None;
        }
        let shape = output.shape();
        if shape.len() != 3
            || shape[0] != batch.len()
            || shape[1] == 0
            || shape[1] > width
            || shape[2] != dictionary.len()
        {
            return None;
        }
        let steps = shape[1];
        let stride = steps.checked_mul(dictionary.len())?;
        // Both pinned models return contiguous probabilities. Borrow them
        // directly instead of allocating another full output tensor.
        let probabilities = output.data()?;
        if probabilities.len() != batch.len().checked_mul(stride)? {
            return None;
        }
        for (line, values) in batch.iter().zip(probabilities.chunks_exact(stride)) {
            let (text, mean_character_probability) = decode(values, dictionary)?;
            if !text.trim().is_empty() {
                recognized[line.index] = Some(RecognizedLine {
                    text,
                    bounds: line.bounds,
                    mean_character_probability,
                });
            }
        }
        if !fresh() {
            return None;
        }
    }
    fresh().then_some(recognized)
}

fn plan_lines(frame: &RgbImage, lines: &[Vec<RotatedRect>]) -> Option<Vec<LineInput>> {
    let [width, height] = [frame.width(), frame.height()];
    if width == 0
        || height == 0
        || width > i32::MAX as u32
        || height > i32::MAX as u32
        || lines.len() > MAX_LINES
    {
        return None;
    }
    let mut plans = Vec::with_capacity(lines.len());
    for (index, words) in lines.iter().enumerate() {
        if words.is_empty() || words.len() > MAX_WORDS_PER_LINE {
            return None;
        }
        let mut left = f32::INFINITY;
        let mut top = f32::INFINITY;
        let mut right = f32::NEG_INFINITY;
        let mut bottom = f32::NEG_INFINITY;
        for word in words {
            if !word.width().is_finite()
                || !word.height().is_finite()
                || word.width() <= 0.0
                || word.height() <= 0.0
            {
                return None;
            }
            let rect = word.bounding_rect();
            let values = [rect.left(), rect.top(), rect.right(), rect.bottom()];
            if values.iter().any(|value| !value.is_finite()) {
                return None;
            }
            left = left.min(values[0]);
            top = top.min(values[1]);
            right = right.max(values[2]);
            bottom = bottom.max(values[3]);
        }
        let bounds = [
            left.floor().clamp(0.0, width as f32) as i32,
            top.floor().clamp(0.0, height as f32) as i32,
            right.ceil().clamp(0.0, width as f32) as i32,
            bottom.ceil().clamp(0.0, height as f32) as i32,
        ];
        let [left, top, right, bottom] = bounds;
        if left >= right || top >= bottom {
            return None;
        }
        let scaled_width = HEIGHT as u64 * (right - left) as u64 / (bottom - top) as u64;
        plans.push(LineInput {
            index,
            bounds,
            width: (scaled_width.min(MAX_WIDTH as u64) as usize).max(MIN_WIDTH),
        });
    }
    plans.sort_by_key(|line| line.width);
    Some(plans)
}

fn batches(plans: Vec<LineInput>) -> Vec<Vec<LineInput>> {
    let mut batches: Vec<Vec<LineInput>> = Vec::new();
    for line in plans {
        if let Some(batch) = batches.last_mut()
            && batch.len() < MAX_BATCH_LINES
            && line.width <= batch[0].width + 64
            && line.width * (batch.len() + 1) <= MAX_BATCH_WIDTH
        {
            batch.push(line);
        } else {
            // A line wider than the batch budget runs alone, capped at 1536.
            batches.push(vec![line]);
        }
    }
    batches
}

fn prepare_batch(frame: &RgbImage, lines: &[LineInput], width: usize) -> Option<Tensor<f32>> {
    if lines.is_empty()
        || lines.len() > MAX_BATCH_LINES
        || !(MIN_WIDTH..=MAX_WIDTH).contains(&width)
        || (lines.len() > 1 && width * lines.len() > MAX_BATCH_WIDTH)
    {
        return None;
    }
    let sample_size = 3 * HEIGHT * width;
    let mut pixels = vec![0.0; sample_size * lines.len()];
    for (sample, line) in lines.iter().enumerate() {
        let [left, top, right, bottom] = line.bounds;
        if left < 0
            || top < 0
            || left >= right
            || top >= bottom
            || right as u32 > frame.width()
            || bottom as u32 > frame.height()
        {
            return None;
        }
        let source_width = (right - left) as u32;
        let source_height = (bottom - top) as u32;
        let resized_width = (HEIGHT as u64 * u64::from(source_width))
            .div_ceil(u64::from(source_height))
            .clamp(1, width as u64) as usize;
        for y in 0..HEIGHT {
            let source_y = ((y as f64 + 0.5) * f64::from(source_height) / HEIGHT as f64 - 0.5)
                .clamp(0.0, f64::from(source_height - 1));
            let y0 = top as u32 + source_y.floor() as u32;
            let y1 = (y0 + 1).min(bottom as u32 - 1);
            let fy = (source_y - source_y.floor()) as f32;
            for x in 0..resized_width {
                let source_x = ((x as f64 + 0.5) * f64::from(source_width) / resized_width as f64
                    - 0.5)
                    .clamp(0.0, f64::from(source_width - 1));
                let x0 = left as u32 + source_x.floor() as u32;
                let x1 = (x0 + 1).min(right as u32 - 1);
                let fx = (source_x - source_x.floor()) as f32;
                for channel in 0..3 {
                    let rgb_channel = 2 - channel;
                    let upper = frame.get_pixel(x0, y0)[rgb_channel] as f32 * (1.0 - fx)
                        + frame.get_pixel(x1, y0)[rgb_channel] as f32 * fx;
                    let lower = frame.get_pixel(x0, y1)[rgb_channel] as f32 * (1.0 - fx)
                        + frame.get_pixel(x1, y1)[rgb_channel] as f32 * fx;
                    let byte = (upper * (1.0 - fy) + lower * fy).round();
                    pixels[sample * sample_size + channel * HEIGHT * width + y * width + x] =
                        byte / 127.5 - 1.0;
                }
            }
        }
    }
    Some(Tensor::from_data(&[lines.len(), 3, HEIGHT, width], pixels))
}

fn decode(probabilities: &[f32], dictionary: &[&str]) -> Option<(String, f32)> {
    if dictionary.len() < 2
        || !dictionary[0].is_empty()
        || probabilities.is_empty()
        || !probabilities.len().is_multiple_of(dictionary.len())
    {
        return None;
    }
    let mut text = String::new();
    let mut previous = 0;
    let mut score = 0.0;
    let mut characters = 0;
    for row in probabilities.chunks_exact(dictionary.len()) {
        let mut selected = 0;
        let mut total = 0.0;
        for (index, probability) in row.iter().copied().enumerate() {
            if !probability.is_finite() || !(0.0..=1.00001).contains(&probability) {
                return None;
            }
            total += probability;
            if probability > row[selected] {
                selected = index;
            }
        }
        if !(0.99..=1.01).contains(&total) {
            return None;
        }
        if selected != 0 && selected != previous {
            text.push_str(dictionary[selected]);
            if text.len() > MAX_TEXT_BYTES {
                return None;
            }
            score += row[selected];
            characters += 1;
        }
        previous = selected;
    }
    Some((
        text,
        if characters == 0 {
            0.0
        } else {
            score / characters as f32
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgb;
    use rten_imageproc::Rect;
    use std::{cell::Cell, env, fs::File, io::Read, path::Path};

    fn word(bounds: [f32; 4]) -> RotatedRect {
        let [left, top, right, bottom] = bounds;
        RotatedRect::from_rect(Rect::from_tlbr(top, left, bottom, right))
    }

    fn one_hot(indices: &[usize], classes: usize) -> Vec<f32> {
        indices
            .iter()
            .flat_map(|index| {
                (0..classes).map(move |label| if label == *index { 1.0 } else { 0.0 })
            })
            .collect()
    }

    #[test]
    fn preprocessing_preserves_bgr_channels_and_normalized_zero_padding() {
        let image = RgbImage::from_pixel(2, 2, Rgb([255, 127, 0]));
        let plans = plan_lines(&image, &[vec![word([0.0, 0.0, 2.0, 2.0])]]).unwrap();
        let input = prepare_batch(&image, &plans, 320).unwrap();
        assert_eq!(input.shape(), &[1, 3, 48, 320]);
        assert_eq!(input[[0, 0, 0, 0]], -1.0);
        assert!((input[[0, 1, 0, 0]] + 1.0 / 255.0).abs() < 0.00001);
        assert_eq!(input[[0, 2, 0, 0]], 1.0);
        for channel in 0..3 {
            assert_eq!(input[[0, channel, 0, 48]], 0.0);
            assert_eq!(input[[0, channel, 47, 319]], 0.0);
        }
    }

    #[test]
    fn batches_preserve_original_line_association_and_pixel_bounds() {
        let mut frame = RgbImage::new(600, 100);
        let bounds = [
            [0, 0, 500, 10],
            [0, 25, 30, 45],
            [0, 50, 150, 70],
            [0, 75, 40, 95],
        ];
        for (index, [left, top, right, bottom]) in bounds.iter().copied().enumerate() {
            for y in top..bottom {
                for x in left..right {
                    frame.put_pixel(x, y, Rgb([40 * (index as u8 + 1), 0, 0]));
                }
            }
        }
        let lines: Vec<_> = bounds
            .iter()
            .map(|bounds| vec![word(bounds.map(|v| v as f32))])
            .collect();
        let dictionary = ["", "a", "b", "c", "d", " "];
        let mut shapes = Vec::new();
        let output = read_lines_with(
            &frame,
            &lines,
            &dictionary,
            || true,
            |input| {
                let shape = input.shape();
                shapes.push(shape.to_vec());
                let indices: Vec<_> = (0..shape[0])
                    .map(|index| ((input[[index, 2, 0, 0]] + 1.0) * 127.5 / 40.0).round() as usize)
                    .collect();
                Some(Tensor::from_data(
                    &[shape[0], 1, dictionary.len()],
                    one_hot(&indices, dictionary.len()),
                ))
            },
        )
        .unwrap();
        assert_eq!(shapes, [vec![3, 3, 48, 360], vec![1, 3, 48, 1536]]);
        for (index, line) in output.iter().enumerate() {
            let line = line.as_ref().unwrap();
            assert_eq!(line.text, dictionary[index + 1]);
            assert_eq!(line.bounds, bounds[index].map(|value| value as i32));
        }
    }

    #[test]
    fn ctc_collapses_adjacent_indices_before_removing_blanks() {
        let dictionary = ["", "A", "B", " "];
        let values = one_hot(&[0, 1, 1, 0, 1, 3, 3, 2, 0], dictionary.len());
        assert_eq!(decode(&values, &dictionary), Some(("AA B".into(), 1.0)));
        assert_eq!(
            decode(&one_hot(&[0, 0], 4), &dictionary),
            Some((String::new(), 0.0))
        );
        assert!(decode(&[f32::NAN, 0.0, 0.0, 1.0], &dictionary).is_none());
        assert!(decode(&[0.0, 0.0, 0.0, 0.0], &dictionary).is_none());
        assert!(decode(&[0.0, 1.0, 0.0], &dictionary).is_none());
    }

    #[test]
    fn invalid_later_batch_discards_all_recognized_lines() {
        let frame = RgbImage::new(20, 20);
        let lines = vec![vec![word([0.0, 0.0, 20.0, 20.0])]; 5];
        let mut calls = 0;
        let result = read_lines_with(
            &frame,
            &lines,
            &["", "A", " "],
            || true,
            |input| {
                calls += 1;
                let count = input.shape()[0];
                let classes = if calls == 1 { 3 } else { 2 };
                Some(Tensor::from_data(
                    &[count, 1, classes],
                    one_hot(&vec![1; count], classes),
                ))
            },
        );
        assert_eq!(calls, 2);
        assert!(result.is_none());
    }

    #[test]
    fn expired_observation_discards_a_completed_batch() {
        let frame = RgbImage::new(20, 20);
        let lines = vec![vec![word([0.0, 0.0, 20.0, 20.0])]; 5];
        let calls = Cell::new(0);
        let result = read_lines_with(
            &frame,
            &lines,
            &["", "A", " "],
            || calls.get() == 0,
            |input| {
                calls.set(calls.get() + 1);
                let count = input.shape()[0];
                Some(Tensor::from_data(
                    &[count, 1, 3],
                    one_hot(&vec![1; count], 3),
                ))
            },
        );
        assert_eq!(calls.get(), 1);
        assert!(result.is_none());
    }

    #[test]
    fn invalid_frame_and_detector_dimensions_do_not_run_inference() {
        let mut calls = 0;
        for (frame, lines) in [
            (RgbImage::new(0, 2), vec![]),
            (RgbImage::new(2, 0), vec![]),
            (RgbImage::new(2, 2), vec![vec![]]),
            (RgbImage::new(2, 2), vec![vec![word([0.0, 0.0, 0.0, 1.0])]]),
            (RgbImage::new(2, 2), vec![vec![word([3.0, 0.0, 4.0, 1.0])]]),
            (
                RgbImage::new(2, 2),
                vec![vec![word([f32::NAN, 0.0, 2.0, 1.0])]],
            ),
        ] {
            let result = read_lines_with(
                &frame,
                &lines,
                &["", "A", " "],
                || true,
                |_| {
                    calls += 1;
                    None
                },
            );
            assert!(result.is_none());
        }
        assert_eq!(calls, 0);
        assert_eq!(plan_lines(&RgbImage::new(2, 2), &[]).unwrap().len(), 0);
    }

    #[test]
    fn clipped_detector_bounds_keep_the_original_pixel_coordinate_system() {
        let frame = RgbImage::new(10, 10);
        let lines = [vec![word([-2.4, -1.6, 7.2, 6.1])]];
        let result = read_lines_with(
            &frame,
            &lines,
            &["", "A", " "],
            || true,
            |_| Some(Tensor::from_data(&[1, 1, 3], one_hot(&[1], 3))),
        )
        .unwrap();
        assert_eq!(result[0].as_ref().unwrap().bounds, [0, 0, 8, 7]);
    }

    #[test]
    fn pinned_dictionaries_keep_the_model_class_indices() {
        let primary = dictionary(&PRIMARY).unwrap();
        let queue = dictionary(&FALLBACK).unwrap();
        assert_eq!(primary.len(), 6906);
        assert_eq!(queue.len(), 438);
        assert_eq!(queue[1], "0");
        assert_eq!(queue[437], " ");
        assert_eq!(primary[6905], " ");
        assert!(model_matches(FALLBACK_MODEL, &FALLBACK));
        assert!(Recognizer::primary(Vec::new(), false).is_none());
    }

    fn read_fixture(path: &Path, limit: u64, expected: &str) -> Vec<u8> {
        let file = File::open(path).unwrap();
        assert!(file.metadata().unwrap().len() <= limit);
        let mut bytes = Vec::new();
        file.take(limit + 1).read_to_end(&mut bytes).unwrap();
        assert!(bytes.len() as u64 <= limit);
        assert_eq!(format!("{:x}", Sha256::digest(&bytes)), expected);
        bytes
    }

    #[test]
    #[ignore = "Requires the pinned primary model and unchanged original gameplay image"]
    fn primary_batches_read_original_native_controls_in_order() {
        let models = env::var_os("BARDWIDTH_TEST_VISION_DIR").unwrap();
        let frames = env::var_os("BARDWIDTH_GAMEPLAY_DIR").unwrap();
        let model = read_fixture(
            &Path::new(&models).join("text-recognition.onnx"),
            PRIMARY_BYTES as u64,
            PRIMARY_SHA256,
        );
        let image = read_fixture(
            &Path::new(&frames).join("227300-4.jpg"),
            16 * 1024 * 1024,
            "9e9a9f34e8214b0ee2526c2fba0c865e1aff4de7b04aefaf41ff01325d5262e6",
        );
        let frame = image::load_from_memory(&image).unwrap().to_rgb8();
        let lines = [
            vec![word([170.0, 1009.0, 313.0, 1041.0])],
            vec![word([91.0, 34.0, 333.0, 63.0])],
            vec![word([15.0, 920.0, 102.0, 947.0])],
        ];
        let recognizer = Recognizer::primary(model, true).unwrap();
        let output = recognizer.read_lines(&frame, &lines, None).unwrap();
        let text: Vec<_> = output
            .iter()
            .map(|line| line.as_ref().unwrap().text.as_str())
            .collect();
        assert_eq!(text, ["Confirm Order", "TRUCK CONFIGURATOR", "Refunds:"]);
    }

    #[test]
    #[ignore = "Requires the unchanged tiny League queue image"]
    fn embedded_queue_model_reads_original_tiny_status_and_clock() {
        let frames = env::var_os("BARDWIDTH_QUEUE_DIR").unwrap();
        let image = read_fixture(
            &Path::new(&frames).join("league-player-2026-frame-79.png"),
            1024 * 1024,
            "3866276a3b12baa73377ec18b357aa3ff89b2d421f7bef96503fa8f079da0efa",
        );
        let frame = image::load_from_memory(&image).unwrap().to_rgb8();
        let lines = [
            vec![word([412.0, 33.0, 459.0, 44.0])],
            vec![word([428.0, 44.0, 458.0, 59.0])],
        ];
        let recognizer = Recognizer::english_fallback().unwrap();
        let output = recognizer.read_lines(&frame, &lines, None).unwrap();
        let text: Vec<_> = output
            .iter()
            .map(|line| line.as_ref().unwrap().text.as_str())
            .collect();
        assert_eq!(text, ["FINDING MATCH", "0:01"]);
    }
}
