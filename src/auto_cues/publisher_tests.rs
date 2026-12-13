//! Bardwidth v0.19.0 | Visual-only checks against unchanged publisher image bytes.

use super::*;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{env, fs, path::Path};

#[derive(Deserialize)]
struct Corpus {
    samples: Vec<Sample>,
}

#[derive(Deserialize)]
struct Sample {
    id: String,
    file: String,
    sha256: String,
    genre: GameGenre,
    label: String,
}

#[test]
#[ignore = "requires the verified publisher images in BARDWIDTH_GAMEPLAY_DIR"]
fn publisher_visual_cues_preserve_controls_and_recover_meter_evidence() {
    let images = env::var_os("BARDWIDTH_GAMEPLAY_DIR").expect("set BARDWIDTH_GAMEPLAY_DIR");
    let manifest = include_str!("../../tests/gameplay/corpus-0.16.0.json");
    let corpus: Corpus = serde_json::from_str(manifest).unwrap();
    let mut rows = Vec::new();
    for sample in corpus.samples {
        assert_eq!(Path::new(&sample.file).components().count(), 1);
        let bytes = fs::read(Path::new(&images).join(&sample.file)).unwrap();
        assert_eq!(format!("{:x}", Sha256::digest(&bytes)), sample.sha256);
        let original = image::load_from_memory(&bytes).unwrap().to_rgb8();
        let native = image::imageops::resize(
            &original,
            SAMPLE_WIDTH,
            SAMPLE_HEIGHT,
            image::imageops::FilterType::Triangle,
        );
        let visual = detect(sample.genre, &native);
        let original_visual = detect(sample.genre, &original);
        for detected in [visual, original_visual] {
            if let Some(detected) = detected {
                assert_eq!(format!("{detected:?}"), sample.label, "{}", sample.id);
            }
            if matches!(sample.id.as_str(), "1145360-0" | "1145360-5") {
                assert_eq!(
                    detected.map(|scene| format!("{scene:?}")),
                    Some(sample.label.clone()),
                    "{}",
                    sample.id
                );
            }
        }
        eprintln!("{}: {} -> {visual:?}", sample.id, sample.label);
        rows.push(serde_json::json!({
            "id": sample.id,
            "sha256": sample.sha256,
            "expected": sample.label,
            "native_sample_visual": visual,
            "original_image_visual": original_visual,
        }));
    }
    if let Some(output) = env::var_os("BARDWIDTH_VISUAL_REPORT") {
        let report = serde_json::json!({
            "version": env!("CARGO_PKG_VERSION"),
            "method": "Single-frame visual-only regression with unchanged source bytes and labels. The 384 by 216 native capture and original-image entry paths are both checked. Temporal combat is not measured by these images.",
            "manifest_sha256": format!("{:x}", Sha256::digest(manifest.as_bytes())),
            "auto_cues_sha256": format!("{:x}", Sha256::digest(include_bytes!("../auto_cues.rs"))),
            "health_sha256": format!("{:x}", Sha256::digest(include_bytes!("health.rs"))),
            "rows": rows,
        });
        fs::write(output, serde_json::to_vec_pretty(&report).unwrap()).unwrap();
    }
}
