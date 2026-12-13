//! Bardwidth 0.20.0 | Reproducible context evaluation by Haytam Elbouhmidi.

use super::*;
use crate::game::TextRegion;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    env,
    time::{Duration, Instant},
};

#[derive(Deserialize)]
struct Corpus {
    version: String,
    samples: Vec<Sample>,
}

#[derive(Deserialize)]
struct Sample {
    id: String,
    file: String,
    game: String,
    sha256: String,
    genre: GameGenre,
    label: String,
    previous_label: Option<String>,
    label_migration_reason: Option<String>,
    split: String,
}

fn capture_size(width: u32, height: u32, baseline: bool) -> [u16; 2] {
    let current = crate::game::text_sample_size(width, height);
    if baseline && current == [640, 360] {
        [384, 216]
    } else {
        current
    }
}

fn discovery_sample(original: &RgbImage, region: TextRegion) -> (RgbImage, [u32; 4]) {
    let (area, [width, height]) =
        crate::game::text_sample_geometry(original.width(), original.height(), region);
    let [left, top, source_width, source_height] = area;
    let source =
        image::imageops::crop_imm(original, left, top, source_width, source_height).to_image();
    let frame = image::imageops::resize(
        &source,
        u32::from(width),
        u32::from(height),
        image::imageops::FilterType::Triangle,
    );
    (frame, area)
}

fn reported_lines(lines: &Option<Vec<HudLine>>) -> Vec<serde_json::Value> {
    lines.as_ref().map_or_else(Vec::new, |lines| {
        lines
            .iter()
            .map(|line| {
                serde_json::json!({
                    "text": line.text,
                    "bounds": [line.left, line.top, line.right, line.bottom],
                })
            })
            .collect()
    })
}

#[test]
fn discovery_queue_capture_keeps_original_pixels_without_upscaling() {
    let original = RgbImage::from_fn(498, 281, |x, y| {
        image::Rgb([(x % 251) as u8, (y % 251) as u8, ((x + y) % 251) as u8])
    });
    for region in [
        TextRegion::QueueBottom,
        TextRegion::QueueTop,
        TextRegion::QueueCenter,
    ] {
        let (sample, [left, top, width, height]) = discovery_sample(&original, region);
        let crop = image::imageops::crop_imm(&original, left, top, width, height).to_image();
        assert_eq!(sample.dimensions(), (width, height));
        assert_eq!(sample, crop);
    }
}

#[test]
fn paired_capture_geometry_changes_only_the_ordinary_landscape_preset() {
    for (width, height) in [(1280, 720), (1920, 1080), (3840, 2160)] {
        assert_eq!(capture_size(width, height, false), [640, 360]);
        assert_eq!(capture_size(width, height, true), [384, 216]);
    }
    for (width, height) in [
        (1080, 1920),
        (1440, 1440),
        (1440, 1080),
        (3440, 1440),
        (5120, 1440),
    ] {
        assert_eq!(
            capture_size(width, height, false),
            capture_size(width, height, true)
        );
    }
}

#[test]
#[ignore = "requires verified publisher images and release OCR models"]
fn publisher_gameplay_corpus() {
    let images = env::var_os("BARDWIDTH_GAMEPLAY_DIR").expect("set BARDWIDTH_GAMEPLAY_DIR");
    let models = env::var_os("BARDWIDTH_TEST_VISION_DIR").expect("set BARDWIDTH_TEST_VISION_DIR");
    let baseline = env::var("BARDWIDTH_GAMEPLAY_BASELINE").as_deref() == Ok("1");
    let discovery = env::var("BARDWIDTH_GAMEPLAY_DISCOVERY").as_deref() == Ok("1");
    let unseen = env::var("BARDWIDTH_GAMEPLAY_UNSEEN").as_deref() == Ok("1");
    let loaded = Instant::now();
    let engine =
        load_engine_mode(Path::new(&models), !baseline).expect("release OCR models must load");
    let model_load_ms = loaded.elapsed().as_millis();
    let manifest = env::var_os("BARDWIDTH_GAMEPLAY_MANIFEST")
        .map(|path| fs::read_to_string(path).expect("read the selected manifest"))
        .unwrap_or_else(|| include_str!("corpus-0.16.0.json").to_owned());
    let corpus: Corpus = serde_json::from_str(&manifest).unwrap();
    let diagnostic_size = env::var("BARDWIDTH_GAMEPLAY_SIZE").ok().map(|value| {
        let (width, height) = value.split_once('x').expect("size must be WIDTHxHEIGHT");
        let size = [
            width.parse::<u16>().unwrap(),
            height.parse::<u16>().unwrap(),
        ];
        assert!(size.iter().all(|&dimension| dimension >= 64));
        assert!(u32::from(size[0]) * u32::from(size[1]) <= 1024 * 576);
        size
    });
    let scale = env::var("BARDWIDTH_GAMEPLAY_SCALE").map_or(1, |value| {
        value.parse::<u32>().expect("scale must be 1 or 2")
    });
    assert!((1..=2).contains(&scale), "scale must be 1 or 2");
    assert!(
        !baseline || diagnostic_size.is_none() && scale == 1,
        "paired baseline mode uses the former capture presets without size or scale overrides",
    );
    assert!(
        !discovery || !baseline && diagnostic_size.is_none() && scale == 1,
        "discovery mode requires current production geometry without overrides",
    );
    let mut rows = Vec::new();
    let mut abstention_cases = 0;
    let mut false_triggers = 0;
    let mut positive_cases = 0;
    let mut positive_matches = 0;
    let mut wrong_positive_scenes = 0;
    let mut categories = std::collections::BTreeMap::<String, (usize, usize)>::new();
    for sample in corpus.samples {
        if let Ok(filter) = env::var("BARDWIDTH_GAMEPLAY_FILTER")
            && !sample.id.contains(&filter)
        {
            continue;
        }
        eprintln!("Reading {}", sample.id);
        assert_eq!(Path::new(&sample.file).components().count(), 1);
        let bytes =
            fs::read(Path::new(&images).join(&sample.file)).expect("publisher frame missing");
        assert_eq!(format!("{:x}", Sha256::digest(&bytes)), sample.sha256);
        let original = image::load_from_memory(&bytes).unwrap().to_rgb8();
        let mut regions = Vec::new();
        let mut discovery_elapsed_ms = None;
        let mut discovery_stop_reason = None;
        let mut visual_sampling_ms = None;
        let mut visual_inference_ms = None;
        let mut context_passes = Vec::new();
        let mut visual_size = [original.width(), original.height()];
        let (frame, text, recognized, visual, started, measured_inference) = if discovery {
            let sequence_started = Instant::now();
            let mut inference = Duration::ZERO;
            let mut region = TextRegion::Full;
            let (frame, text, recognized) = loop {
                let sampling_started = Instant::now();
                let (frame, area) = discovery_sample(&original, region);
                let sampling_ms = sampling_started.elapsed().as_secs_f64() * 1000.0;
                let fallback_was_initialized = engine.english_fallback.get().is_some();
                let started = Instant::now();
                let (recognition_succeeded, recognized, text) = if region == TextRegion::Full {
                    match context::read(&engine, sample.genre, &frame, None) {
                        Some(reading) => {
                            context_passes = reading.passes;
                            (true, reported_lines(&Some(reading.lines)), reading.text)
                        }
                        None => (false, Vec::new(), HudText::Unknown),
                    }
                } else {
                    let lines = recognize_hud_lines_region(
                        &engine,
                        sample.genre,
                        &frame,
                        region.viewport(),
                    );
                    let succeeded = lines.is_some();
                    let recognized = reported_lines(&lines);
                    let text = lines.map_or(HudText::Unknown, |lines| {
                        classify_region(sample.genre, lines, region.viewport())
                    });
                    (succeeded, recognized, text)
                };
                let elapsed = started.elapsed();
                inference += elapsed;
                regions.push(serde_json::json!({
                    "region": format!("{region:?}"),
                    "viewport": region.viewport(),
                    "source_crop_xywh": area,
                    "ocr_size": [frame.width(), frame.height()],
                    "recognition_succeeded": recognition_succeeded,
                    "english_fallback_initialized_this_region": !fallback_was_initialized && engine.english_fallback.get().is_some(),
                    "english_fallback_available_after_region": engine.english_fallback.get().is_some_and(|model| model.is_some()),
                    "ocr": format!("{text:?}"),
                    "recognized": recognized,
                    "sampling_ms": sampling_ms,
                    "inference_ms": elapsed.as_secs_f64() * 1000.0,
                    "cumulative_elapsed_ms": sequence_started.elapsed().as_secs_f64() * 1000.0,
                }));
                let next = region.next(sample.genre);
                discovery_stop_reason = match text {
                    HudText::Scene(_) => Some("scene"),
                    HudText::Inactive => Some("inactive"),
                    HudText::Unknown if next == TextRegion::Full => Some("cycle_complete"),
                    HudText::Unknown => None,
                };
                if discovery_stop_reason.is_some() {
                    break (frame, text, recognized);
                }
                region = next;
            };
            let sampling_started = Instant::now();
            let visual_frame = image::imageops::resize(
                &original,
                auto_cues::SAMPLE_WIDTH,
                auto_cues::SAMPLE_HEIGHT,
                image::imageops::FilterType::Triangle,
            );
            visual_size = [visual_frame.width(), visual_frame.height()];
            visual_sampling_ms = Some(sampling_started.elapsed().as_secs_f64() * 1000.0);
            let visual_started = Instant::now();
            let visual = auto_cues::detect(sample.genre, &visual_frame);
            let elapsed = visual_started.elapsed();
            inference += elapsed;
            visual_inference_ms = Some(elapsed.as_secs_f64() * 1000.0);
            discovery_elapsed_ms = Some(sequence_started.elapsed().as_secs_f64() * 1000.0);
            (
                frame,
                text,
                recognized,
                visual,
                sequence_started,
                Some(inference),
            )
        } else {
            let [width, height] = diagnostic_size.unwrap_or_else(|| {
                if baseline {
                    capture_size(original.width(), original.height(), true)
                } else {
                    crate::game::context_sample_size(original.width(), original.height())
                }
            });
            let frame = image::imageops::resize(
                &original,
                u32::from(width) * scale,
                u32::from(height) * scale,
                image::imageops::FilterType::Triangle,
            );
            let started = Instant::now();
            let (recognized, text) = if baseline {
                let lines = recognize_hud_lines(&engine, sample.genre, &frame);
                let recognized = reported_lines(&lines);
                let text = lines.map_or(HudText::Unknown, |lines| classify(sample.genre, lines));
                (recognized, text)
            } else {
                match context::read(&engine, sample.genre, &frame, None) {
                    Some(reading) => {
                        context_passes = reading.passes;
                        (reported_lines(&Some(reading.lines)), reading.text)
                    }
                    None => (Vec::new(), HudText::Unknown),
                }
            };
            let visual = auto_cues::detect(sample.genre, &original);
            (frame, text, recognized, visual, started, None)
        };
        let predicted = match text {
            HudText::Inactive => "Inactive".to_owned(),
            HudText::Scene(scene) => format!("{scene:?}"),
            HudText::Unknown => {
                visual.map_or_else(|| "Abstain".into(), |scene| format!("{scene:?}"))
            }
        };
        let matched = sample.label == predicted;
        let inference_ms = measured_inference.map_or_else(
            || started.elapsed().as_millis(),
            |duration| duration.as_millis(),
        );
        let counts = categories.entry(sample.label.clone()).or_default();
        counts.0 += 1;
        counts.1 += usize::from(matched);
        eprintln!(
            "{}: {} -> {} in {} ms",
            sample.id, sample.label, predicted, inference_ms,
        );
        if sample.label == "Abstain" {
            abstention_cases += 1;
            false_triggers += usize::from(!matched);
        } else {
            positive_cases += 1;
            positive_matches += usize::from(matched);
            wrong_positive_scenes += usize::from(!matched && predicted != "Abstain");
        }
        rows.push(serde_json::json!({
            "id": sample.id,
            "game": sample.game,
            "source_sha256": sample.sha256,
            "split": sample.split,
            "expected": sample.label,
            "previous_label": sample.previous_label,
            "label_migration_reason": sample.label_migration_reason,
            "predicted": predicted,
            "ocr": format!("{text:?}"),
            "visual": visual,
            "recognized": recognized,
            "original_size": [original.width(), original.height()],
            "ocr_size": [frame.width(), frame.height()],
            "visual_size": visual_size,
            "regions": regions,
            "context_passes": context_passes,
            "discovery_stop_reason": discovery_stop_reason,
            "discovery_elapsed_ms": discovery_elapsed_ms,
            "visual_sampling_ms": visual_sampling_ms,
            "visual_inference_ms": visual_inference_ms,
            "matched": matched,
            "inference_ms": inference_ms,
        }));
    }
    assert!(!rows.is_empty(), "the corpus filter selected no frames");
    let categories: Vec<_> = categories.into_iter().map(|(label, (cases, matches))| {
        serde_json::json!({"label": label, "cases": cases, "matches": matches, "misses": cases - matches})
    }).collect();
    let mut report = serde_json::json!({
        "version": env!("CARGO_PKG_VERSION"),
        "method": if discovery { "sequential still-image discovery using production text regions and visual sampling" } else { "single-frame visual and OCR detector evaluation" },
        "comparison": if discovery { "Every region reads the same unchanged original image in production scan order. This is a sequential still-image diagnostic without native capture, asynchronous Reader scheduling, freshness or repeated-observation gates." } else { "Current-classifier paired diagnostic. Both modes use this checkout's normalization and scene classifiers. The baseline uses the original pinned detector and former landscape capture preset. This does not replay a frozen previous release." },
        "development_exposure": if unseen { "The caller declares that these frozen inputs were unused during detector development before this evaluation. This records operator-declared exposure and does not independently verify it. Original manifest labels and splits remain unchanged." } else { "These frames and their prior failure reports were inspected while developing this revision. Original manifest split labels remain provenance and do not represent fresh holdouts." },
        "unseen_declared": unseen,
        "discovery_mode": discovery,
        "visual_sampling": if discovery { "Unchanged original resized to the native visual sample dimensions using a triangle filter" } else { "Original image passed directly to the visual detector, preserving the existing single-Full diagnostic" },
        "native_visual_sample_width_height": [auto_cues::SAMPLE_WIDTH, auto_cues::SAMPLE_HEIGHT],
        "inference_timing": if discovery { "Sum of each region's OCR, line reporting and classification time plus visual detection, excluding crop and resize. discovery_elapsed_ms includes sequential sampling and diagnostic reporting without live capture or scheduling." } else { "Single-Full OCR, line reporting, classification and visual detection, excluding the initial OCR resize" },
        "baseline_mode": baseline,
        "detector_input_nchw": if baseline { [1, 1, 800, 600] } else { [1, 1, detector_model::SIZE[0], detector_model::SIZE[1]] },
        "prepacked_weights": !baseline,
        "ordinary_landscape_capture_width_height": if baseline { [384, 216] } else { [1280, 720] },
        "primary_ocr_width_height": if baseline { [384, 216] } else { [640, 360] },
        "context_refinement": "At most two bounded detail OCR passes from one captured Full frame. The selected interface band is based on readable small text. Compact turn fragments are read first and a confirmed scene stops additional work. Refined regions replace fully contained primary lines while retaining boundary-crossing context.",
        "capture_override": diagnostic_size.is_some() || scale != 1,
        "model_load_ms": model_load_ms,
        "model_load_scope": "Initial detector and primary recognizer construction",
        "model_load_included_in_inference": false,
        "english_fallback_load_timing": "The embedded English model loads lazily. Its first initialization attempt is included in that region's inference_ms. Later regions and images reuse it within this process.",
        "live_reader_freshness_applied": false,
        "manifest_version": corpus.version,
        "build_profile": env::var("BARDWIDTH_GAMEPLAY_PROFILE").unwrap_or_else(|_| "unspecified".to_owned()),
        "rten_threads": env::var("RTEN_NUM_THREADS").unwrap_or_else(|_| "default".to_owned()),
        "ocr_scale": scale,
        "diagnostic_size": diagnostic_size,
    });
    let serde_json::Value::Object(provenance) = serde_json::json!({
        "manifest_sha256": format!("{:x}", Sha256::digest(manifest.as_bytes())),
        "detector_source_model_sha256": format!("{:x}", Sha256::digest(fs::read(Path::new(&models).join(DETECTOR.0)).unwrap())),
        "recognizer_source_model_sha256": format!("{:x}", Sha256::digest(fs::read(Path::new(&models).join(RECOGNIZER.0)).unwrap())),
        "recognizer_adapter_sha256": format!("{:x}", Sha256::digest(include_bytes!("../../src/game_text/recognizer.rs"))),
        "recognizer_primary_dictionary_sha256": format!("{:x}", Sha256::digest(include_bytes!("../../src/game_text/ppocrv6_dictionary.txt"))),
        "recognizer_fallback_model_sha256": format!("{:x}", Sha256::digest(include_bytes!("../../assets/models/en-ppocrv5-rec.onnx"))),
        "recognizer_fallback_dictionary_sha256": format!("{:x}", Sha256::digest(include_bytes!("../../src/game_text/en_ppocrv5_dictionary.txt"))),
        "layout_source_sha256": format!("{:x}", Sha256::digest(include_bytes!("../../src/game_text/layout.rs"))),
        "context_source_sha256": format!("{:x}", Sha256::digest(include_bytes!("../../src/game_text/context.rs"))),
        "planning_classifier_sha256": format!("{:x}", Sha256::digest(include_bytes!("../../src/game_text/planning.rs"))),
        "sidebar_adapter_sha256": format!("{:x}", Sha256::digest(include_bytes!("../../src/game_text/sidebar.rs"))),
        "game_text_sha256": format!("{:x}", Sha256::digest(include_bytes!("../../src/game_text.rs"))),
        "detector_adapter_sha256": format!("{:x}", Sha256::digest(include_bytes!("../../src/game_text/detector_model.rs"))),
        "menu_classifier_sha256": format!("{:x}", Sha256::digest(include_bytes!("../../src/game_text/menus.rs"))),
        "queue_classifier_sha256": format!("{:x}", Sha256::digest(include_bytes!("../../src/game_text/queue.rs"))),
        "lifecycle_classifier_sha256": format!("{:x}", Sha256::digest(include_bytes!("../../src/game_text/lifecycle.rs"))),
        "profile_sha256": format!("{:x}", Sha256::digest(include_bytes!("../../src/profile.rs"))),
        "capture_geometry_source_sha256": format!("{:x}", Sha256::digest(include_bytes!("../../src/game.rs"))),
        "evaluator_sha256": format!("{:x}", Sha256::digest(include_bytes!("evaluator.rs"))),
        "auto_cues_sha256": format!("{:x}", Sha256::digest(include_bytes!("../../src/auto_cues.rs"))),
        "visual_health_detector_sha256": format!("{:x}", Sha256::digest(include_bytes!("../../src/auto_cues/health.rs"))),
        "visual_combat_detector_sha256": format!("{:x}", Sha256::digest(include_bytes!("../../src/auto_cues/combat.rs"))),
        "categories": categories,
        "frames": rows.len(),
        "abstention_cases": abstention_cases,
        "false_triggers": false_triggers,
        "positive_cases": positive_cases,
        "positive_matches": positive_matches,
        "positive_misses": positive_cases - positive_matches,
        "wrong_positive_scenes": wrong_positive_scenes,
        "rows": rows,
    }) else {
        unreachable!("the report provenance is a JSON object");
    };
    report.as_object_mut().unwrap().extend(provenance);
    let report = serde_json::to_string_pretty(&report).unwrap();
    if let Some(path) = env::var_os("BARDWIDTH_GAMEPLAY_REPORT") {
        fs::write(path, &report).unwrap();
    }
    println!("{report}");
    if env::var("BARDWIDTH_GAMEPLAY_STRICT").as_deref() == Ok("1") {
        assert_eq!(false_triggers, 0, "unexpected scene triggers");
        assert_eq!(
            positive_matches, positive_cases,
            "labelled scene misses remain"
        );
    }
}
