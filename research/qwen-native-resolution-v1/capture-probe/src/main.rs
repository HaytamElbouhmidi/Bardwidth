// Bardwidth v0.20.0 capture-only research preparation
// Author: Haytam Elbouhmidi, Mechanical Engineer
mod frozen_geometry;
mod frozen_viewport;

use image::{ImageReader, Limits, imageops};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions},
    io::{Cursor, Read, Write},
    path::{Path, PathBuf},
    time::Instant,
};

const MANIFEST_HASH: &str = "7e1de8889ca9af294d8b994e4277075cd10007d6bf56ff79093b5d54bd5a6b83";

fn sha256(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn read_bounded(path: &Path, limit: usize) -> Result<Vec<u8>, String> {
    let metadata = fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    if !metadata.is_file() || metadata.len() > limit as u64 {
        return Err("Input is not a bounded regular file".into());
    }
    let mut bytes = Vec::new();
    File::open(path)
        .map_err(|e| e.to_string())?
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() > limit {
        return Err("Input grew beyond its limit".into());
    }
    Ok(bytes)
}

fn write_new(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|e| e.to_string())?;
    file.write_all(bytes).map_err(|e| e.to_string())?;
    file.sync_all().map_err(|e| e.to_string())
}

fn run() -> Result<(), String> {
    let args = std::env::args().skip(1).map(PathBuf::from).collect::<Vec<_>>();
    let [manifest_path, output, input_directory] = args.as_slice() else {
        return Err("Expected frozen manifest, new output directory and verified source directory".into());
    };
    let bytes = read_bounded(manifest_path, 2 * 1024 * 1024)?;
    if sha256(&bytes) != MANIFEST_HASH {
        return Err("Unrecognized pilot manifest".into());
    }
    let manifest: Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    let samples = manifest["samples"].as_array().ok_or("Missing samples")?;
    if samples.len() != 54 || output.exists() || !output.is_absolute() {
        return Err("Invalid count or existing output path".into());
    }
    fs::create_dir(output).map_err(|e| e.to_string())?;
    let mut rows = Vec::with_capacity(samples.len());
    for (index, sample) in samples.iter().enumerate() {
        let started = Instant::now();
        let path = input_directory.join(format!("{index:03}.image"));
        let original = read_bounded(&path, 64 * 1024 * 1024)?;
        let original_hash = sha256(&original);
        if original_hash != sample["sha256"].as_str().ok_or("Missing source hash")? {
            return Err("Original image checksum mismatch".into());
        }
        let mut reader = ImageReader::new(Cursor::new(original))
            .with_guessed_format()
            .map_err(|e| e.to_string())?;
        let mut limits = Limits::default();
        limits.max_image_width = Some(16_384);
        limits.max_image_height = Some(16_384);
        limits.max_alloc = Some(512 * 1024 * 1024);
        reader.limits(limits);
        let source = reader.decode().map_err(|e| e.to_string())?.to_rgb8();
        let decode_ms = started.elapsed().as_secs_f64() * 1000.0;
        let capture_started = Instant::now();
        let [width, height] = frozen_geometry::context_sample_size(source.width(), source.height());
        let capture = imageops::resize(&source, u32::from(width), u32::from(height), imageops::FilterType::Triangle);
        let (left, top, view_width, view_height) = frozen_viewport::viewport(&capture);
        if view_width == 0 || view_height == 0 {
            return Err("Empty viewport".into());
        }
        let view = imageops::crop_imm(&capture, left, top, view_width, view_height).to_image();
        let capture_and_matte_ms = capture_started.elapsed().as_secs_f64() * 1000.0;
        let input_hash = sha256(view.as_raw());
        let destination = output.join(format!("{index:03}.rgb"));
        write_new(&destination, view.as_raw())?;
        rows.push(json!({
            "index": index, "source_sha256": original_hash,
            "source_shape": [source.width(), source.height()],
            "capture_shape": [width, height], "capture_rgb_sha256": sha256(capture.as_raw()),
            "viewport": [left, top, view_width, view_height],
            "input_shape": [view_width, view_height, 3], "input_layout": "RGB interleaved uint8",
            "input_file": destination, "input_bytes": view.as_raw().len(), "input_sha256": input_hash,
            "source_read_verify_decode_ms": decode_ms, "capture_and_matte_ms": capture_and_matte_ms,
        }));
    }
    let result = json!({
        "version": "0.20.0", "author": "Haytam Elbouhmidi, Mechanical Engineer",
        "manifest_sha256": MANIFEST_HASH, "image_version": "0.25.10",
        "preprocessing": "Frozen production geometry, Triangle fixture capture and exact viewport matte removal",
        "provider_scope": "No physical GDI, XRender or Wayland pixel-parity claim",
        "label_or_identity_passed_to_model": false, "samples": rows,
    });
    write_new(&output.join("capture-inputs.json"), &serde_json::to_vec_pretty(&result).map_err(|e| e.to_string())?)?;
    println!("Prepared {} original-verified RGB captures", samples.len());
    Ok(())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("{error}");
        std::process::exit(1);
    }
}
