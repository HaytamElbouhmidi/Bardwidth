//! Bardwidth 0.19.0 | Original public queue screenshot evaluation.

use super::*;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{env, time::Instant};

#[derive(Deserialize)]
struct QueueCorpus {
    version: String,
    samples: Vec<QueueSample>,
}

#[derive(Deserialize)]
struct QueueSample {
    id: String,
    file: String,
    sha256: String,
    genre: GameGenre,
    label: String,
    previous_label: Option<String>,
    label_migration_reason: Option<String>,
}

#[test]
#[ignore = "requires the original public screenshots and release OCR models"]
fn public_queue_screenshots() {
    let images = env::var_os("BARDWIDTH_QUEUE_DIR").expect("set BARDWIDTH_QUEUE_DIR");
    let models = env::var_os("BARDWIDTH_TEST_VISION_DIR").expect("set BARDWIDTH_TEST_VISION_DIR");
    let engine = load_engine(Path::new(&models)).expect("release OCR models must load");
    let manifest = env::var_os("BARDWIDTH_QUEUE_MANIFEST")
        .map(|path| fs::read_to_string(path).expect("read the selected queue manifest"))
        .unwrap_or_else(|| include_str!("queue-corpus.json").to_owned());
    let corpus: QueueCorpus = serde_json::from_str(&manifest).unwrap();
    let region_name = env::var("BARDWIDTH_QUEUE_REGION").unwrap_or_else(|_| "full".to_owned());
    let capture_region = match region_name.as_str() {
        "full" => crate::game::TextRegion::Full,
        "bottom" => crate::game::TextRegion::QueueBottom,
        "top" => crate::game::TextRegion::QueueTop,
        "center" => crate::game::TextRegion::QueueCenter,
        _ => panic!("BARDWIDTH_QUEUE_REGION must be full, bottom, top or center"),
    };
    let mut rows = Vec::new();
    for sample in corpus.samples {
        assert_eq!(Path::new(&sample.file).components().count(), 1);
        let bytes = fs::read(Path::new(&images).join(&sample.file)).unwrap();
        assert_eq!(format!("{:x}", Sha256::digest(&bytes)), sample.sha256);
        let original = image::load_from_memory(&bytes).unwrap().to_rgb8();
        let original_size = [original.width(), original.height()];
        let region = capture_region.viewport();
        let ([x, y, width, height], [target_width, target_height]) =
            crate::game::text_sample_geometry(original.width(), original.height(), capture_region);
        let source = image::imageops::crop_imm(&original, x, y, width, height).to_image();
        let frame = image::imageops::resize(
            &source,
            u32::from(target_width),
            u32::from(target_height),
            image::imageops::FilterType::Triangle,
        );
        let started = Instant::now();
        let lines = recognize_hud_lines_region(&engine, sample.genre, &frame, region);
        let recognized: Vec<_> = lines.as_ref().map_or_else(Vec::new, |lines| {
            lines
                .iter()
                .map(|line| {
                    serde_json::json!({
                        "text": line.text,
                        "bounds": [line.left, line.top, line.right, line.bottom],
                        "height": line.line_height,
                        "race_clock": line.race_clock,
                        "queue_clock": line.queue_clock,
                    })
                })
                .collect()
        });
        let text = lines.map_or(HudText::Unknown, |lines| {
            classify_region(sample.genre, lines, region)
        });
        let elapsed = started.elapsed().as_millis();
        let predicted = match text {
            HudText::Scene(scene) => format!("{scene:?}"),
            HudText::Inactive => "Inactive".to_owned(),
            HudText::Unknown => "Abstain".to_owned(),
        };
        let queue_phase = matches!(text, HudText::Scene(scene) if scene.is_queue_phase());
        let matched = if sample.label == "NotQueuePhase" {
            !queue_phase
        } else {
            predicted == sample.label
        };
        eprintln!(
            "{}: {} -> {} in {} ms",
            sample.id, sample.label, predicted, elapsed
        );
        rows.push(serde_json::json!({
            "id": sample.id,
            "expected": sample.label,
            "previous_label": sample.previous_label,
            "label_migration_reason": sample.label_migration_reason,
            "predicted": predicted,
            "queue_phase": queue_phase,
            "matched": matched,
            "original_size": original_size,
            "region": region,
            "ocr_size": [frame.width(), frame.height()],
            "recognized": recognized,
            "inference_ms": elapsed,
        }));
    }
    let false_waiting = rows
        .iter()
        .filter(|row| row["expected"] == "NotQueuePhase" && row["predicted"] == "Waiting")
        .count();
    let false_queue_phases = rows
        .iter()
        .filter(|row| row["expected"] == "NotQueuePhase" && row["queue_phase"] == true)
        .count();
    let report = serde_json::json!({
        "version": env!("CARGO_PKG_VERSION"),
        "method": "Single-frame OCR over original public screenshots using production capture geometry and original coordinate restoration. Live window capture, scheduling and playback are outside this evaluation.",
        "capture_region": region_name,
        "manifest_version": corpus.version,
        "build_profile": env::var("BARDWIDTH_QUEUE_PROFILE").unwrap_or_else(|_| "unspecified".to_owned()),
        "rten_threads": env::var("RTEN_NUM_THREADS").unwrap_or_else(|_| "default".to_owned()),
        "manifest_sha256": format!("{:x}", Sha256::digest(manifest.as_bytes())),
        "classifier_sha256": format!("{:x}", Sha256::digest(include_bytes!("../../src/game_text/queue.rs"))),
        "reader_mapping_sha256": format!("{:x}", Sha256::digest(include_bytes!("../../src/game_text.rs"))),
        "lifecycle_classifier_sha256": format!("{:x}", Sha256::digest(include_bytes!("../../src/game_text/lifecycle.rs"))),
        "profile_sha256": format!("{:x}", Sha256::digest(include_bytes!("../../src/profile.rs"))),
        "capture_geometry_source_sha256": format!("{:x}", Sha256::digest(include_bytes!("../../src/game.rs"))),
        "evaluator_sha256": format!("{:x}", Sha256::digest(include_bytes!("queue_evaluator.rs"))),
        "frames": rows.len(),
        "matches": rows.iter().filter(|row| row["matched"] == true).count(),
        "positive_matches": rows.iter().filter(|row| row["expected"] == "Waiting" && row["matched"] == true).count(),
        "false_waiting": false_waiting,
        "false_queue_phases": false_queue_phases,
        "positive_cases": rows.iter().filter(|row| row["expected"] == "Waiting").count(),
        "control_cases": rows.iter().filter(|row| row["expected"] == "NotQueuePhase").count(),
        "rows": rows,
    });
    let report = serde_json::to_string_pretty(&report).unwrap();
    if let Some(path) = env::var_os("BARDWIDTH_QUEUE_REPORT") {
        fs::write(path, &report).unwrap();
    }
    println!("{report}");
    assert_eq!(
        false_queue_phases, 0,
        "gameplay controls must not claim matchmaking, ready checks or selection"
    );
}
