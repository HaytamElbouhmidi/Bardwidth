//! Bardwidth 0.18.0 | Reproducible publisher-frame evaluation by Haytam Elbouhmidi.

use super::*;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{env, time::Instant};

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
        let [width, height] = diagnostic_size
            .unwrap_or_else(|| capture_size(original.width(), original.height(), baseline));
        let frame = image::imageops::resize(
            &original,
            u32::from(width) * scale,
            u32::from(height) * scale,
            image::imageops::FilterType::Triangle,
        );
        let started = Instant::now();
        let lines = recognize_hud_lines(&engine, &frame);
        let recognized: Vec<_> = lines.as_ref().map_or_else(Vec::new, |lines| {
            lines
                .iter()
                .map(|line| {
                    serde_json::json!({
                        "text": line.text,
                        "bounds": [line.left, line.top, line.right, line.bottom],
                    })
                })
                .collect()
        });
        let text = lines.map_or(HudText::Unknown, |lines| classify(sample.genre, lines));
        let visual = auto_cues::detect(sample.genre, &original);
        let predicted = match text {
            HudText::Inactive => "Inactive".to_owned(),
            HudText::Scene(scene) => format!("{scene:?}"),
            HudText::Unknown => {
                visual.map_or_else(|| "Abstain".into(), |scene| format!("{scene:?}"))
            }
        };
        let matched = sample.label == predicted;
        let inference_ms = started.elapsed().as_millis();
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
            "matched": matched,
            "inference_ms": inference_ms,
        }));
    }
    assert!(!rows.is_empty(), "the corpus filter selected no frames");
    let categories: Vec<_> = categories.into_iter().map(|(label, (cases, matches))| {
        serde_json::json!({"label": label, "cases": cases, "matches": matches, "misses": cases - matches})
    }).collect();
    let report = serde_json::json!({
        "version": env!("CARGO_PKG_VERSION"),
        "method": "single-frame visual and OCR detector evaluation",
        "comparison": "Current-classifier paired diagnostic. Both modes use this checkout's normalization and scene classifiers. The baseline uses the original pinned detector and former landscape capture preset. This does not replay a frozen previous release.",
        "development_exposure": "These frames and their prior failure reports were inspected while developing this revision. Original manifest split labels remain provenance and do not represent fresh holdouts.",
        "baseline_mode": baseline,
        "detector_input_nchw": if baseline { [1, 1, 800, 600] } else { [1, 1, detector_model::SIZE[0], detector_model::SIZE[1]] },
        "prepacked_weights": !baseline,
        "ordinary_landscape_capture_width_height": if baseline { [384, 216] } else { [640, 360] },
        "capture_override": diagnostic_size.is_some() || scale != 1,
        "model_load_ms": model_load_ms,
        "model_load_included_in_inference": false,
        "live_reader_freshness_applied": false,
        "manifest_version": corpus.version,
        "build_profile": env::var("BARDWIDTH_GAMEPLAY_PROFILE").unwrap_or_else(|_| "unspecified".to_owned()),
        "rten_threads": env::var("RTEN_NUM_THREADS").unwrap_or_else(|_| "default".to_owned()),
        "ocr_scale": scale,
        "diagnostic_size": diagnostic_size,
        "manifest_sha256": format!("{:x}", Sha256::digest(manifest.as_bytes())),
        "detector_source_model_sha256": format!("{:x}", Sha256::digest(fs::read(Path::new(&models).join(DETECTOR.0)).unwrap())),
        "recognizer_source_model_sha256": format!("{:x}", Sha256::digest(fs::read(Path::new(&models).join(RECOGNIZER.0)).unwrap())),
        "game_text_sha256": format!("{:x}", Sha256::digest(include_bytes!("../../src/game_text.rs"))),
        "detector_adapter_sha256": format!("{:x}", Sha256::digest(include_bytes!("../../src/game_text/detector_model.rs"))),
        "menu_classifier_sha256": format!("{:x}", Sha256::digest(include_bytes!("../../src/game_text/menus.rs"))),
        "queue_classifier_sha256": format!("{:x}", Sha256::digest(include_bytes!("../../src/game_text/queue.rs"))),
        "lifecycle_classifier_sha256": format!("{:x}", Sha256::digest(include_bytes!("../../src/game_text/lifecycle.rs"))),
        "profile_sha256": format!("{:x}", Sha256::digest(include_bytes!("../../src/profile.rs"))),
        "capture_geometry_source_sha256": format!("{:x}", Sha256::digest(include_bytes!("../../src/game.rs"))),
        "evaluator_sha256": format!("{:x}", Sha256::digest(include_bytes!("evaluator.rs"))),
        "auto_cues_sha256": format!("{:x}", Sha256::digest(include_bytes!("../../src/auto_cues.rs"))),
        "categories": categories,
        "frames": rows.len(),
        "abstention_cases": abstention_cases,
        "false_triggers": false_triggers,
        "positive_cases": positive_cases,
        "positive_matches": positive_matches,
        "positive_misses": positive_cases - positive_matches,
        "wrong_positive_scenes": wrong_positive_scenes,
        "rows": rows,
    });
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
