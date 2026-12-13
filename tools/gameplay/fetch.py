#!/usr/bin/env python3
"""Bardwidth 0.19.0 | Fetch verified evaluation inputs by Haytam Elbouhmidi."""

import argparse
import concurrent.futures
import hashlib
import json
import io
from pathlib import Path
import struct
import sys
import urllib.parse
import urllib.request
import zlib


VERSION = "0.19.0"
ROOT = Path(__file__).resolve().parents[2]
MAX_BYTES = 16 * 1024 * 1024
MODELS = {
    "text-detection.onnx": "a917b23dbd9524b465df7e922641b3ff2981623df4ded5a0234004ef2fee7cfe",
    "text-recognition.onnx": "9ef676d6ed3c88256a2d92c640c44f25b0c40947e111b14b8be8f594091563e6",
}
MODEL_URLS = {
    "text-detection.onnx": "https://ocrs-models.s3-accelerate.amazonaws.com/text-detection.onnx",
    "text-recognition.onnx": "https://huggingface.co/PaddlePaddle/PP-OCRv6_tiny_rec_onnx/resolve/2612ab37152ae0a677521bae4e1e3d4fb4cf7c30/inference.onnx",
}


def fetch(item):
    path, url, expected = item
    if path.is_file() and hashlib.sha256(path.read_bytes()).hexdigest() == expected:
        return f"Verified cached {path.name}"
    if urllib.parse.urlsplit(url).scheme != "https":
        raise ValueError(f"HTTPS is required for {path.name}")
    request = urllib.request.Request(url, headers={"User-Agent": f"Bardwidth-evaluation/{VERSION}"})
    with urllib.request.urlopen(request, timeout=45) as response:
        data = response.read(MAX_BYTES + 1)
    if len(data) > MAX_BYTES:
        raise ValueError(f"Input exceeds 16 MiB: {path.name}")
    if hashlib.sha256(data).hexdigest() != expected:
        raise ValueError(f"Source changed or download is incomplete: {path.name}")
    path.parent.mkdir(parents=True, exist_ok=True)
    staging = path.with_suffix(path.suffix + ".part")
    staging.write_bytes(data)
    staging.replace(path)
    return f"Verified {path.name}"


def canonical_rgb_png(width, height, pixels):
    """Encode fixed RGB pixels without compressor-version-dependent output."""
    if len(pixels) != width * height * 3:
        raise ValueError("RGB byte count does not match the frame")
    stride = width * 3
    rows = b"".join(b"\0" + pixels[y * stride:(y + 1) * stride] for y in range(height))
    stream = bytearray(b"\x78\x01")
    for start in range(0, len(rows), 65535):
        block = rows[start:start + 65535]
        stream.append(int(start + len(block) == len(rows)))
        stream.extend(struct.pack("<HH", len(block), len(block) ^ 0xffff))
        stream.extend(block)
    stream.extend(struct.pack(">I", zlib.adler32(rows)))
    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))
    header = struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) + chunk(b"IDAT", bytes(stream)) + chunk(b"IEND", b"")


def fetch_sample(directory, sample):
    name = sample["file"]
    if Path(name).name != name:
        raise ValueError("Fixture paths must be plain filenames")
    source_url = sample.get("source_url") or sample.get("url")
    if not isinstance(source_url, str) or not source_url:
        raise ValueError("Fixture is missing its public source URL")
    if "extraction" not in sample:
        return fetch((directory / name, source_url, sample["sha256"]))
    extraction = sample["extraction"]
    if extraction["format"] != "gif" or not 0 <= extraction["frame_index"] <= 300:
        raise ValueError("Only bounded original GIF frame extraction is supported")
    try:
        from PIL import Image
    except ImportError:
        raise RuntimeError("GIF fixtures require Pillow. Install it with python -m pip install Pillow.") from None
    source_hash = sample["source_sha256"]
    if len(source_hash) != 64 or any(c not in "0123456789abcdef" for c in source_hash):
        raise ValueError("Invalid source digest")
    source = directory / "sources" / (source_hash + ".gif")
    fetch((source, source_url, source_hash))
    with Image.open(io.BytesIO(source.read_bytes())) as animation:
        width, height = extraction["size"]
        if animation.format != "GIF" or animation.size != (width, height) or width * height > 1920 * 1080:
            raise ValueError("Original GIF geometry does not match the manifest")
        animation.seek(extraction["frame_index"])
        pixels = animation.convert("RGB").tobytes()
    if hashlib.sha256(pixels).hexdigest() != extraction["rgb_sha256"]:
        raise ValueError("Decoded original frame pixels changed")
    data = canonical_rgb_png(width, height, pixels)
    if hashlib.sha256(data).hexdigest() != sample["sha256"]:
        raise ValueError("Extracted frame does not match the manifest")
    destination = directory / name
    destination.parent.mkdir(parents=True, exist_ok=True)
    destination.write_bytes(data)
    return f"Verified original GIF frame {extraction['frame_index']} as {name}"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cache-dir", type=Path, required=True)
    parser.add_argument("--manifest", type=Path, default=ROOT / "tests/gameplay/corpus-0.16.0.json")
    parser.add_argument("--models", action="store_true", help="Fetch the release OCR models too")
    args = parser.parse_args()
    cache = args.cache_dir.resolve()
    if cache.is_relative_to(ROOT):
        parser.error("Use a cache directory outside the repository to keep publisher images out of commits")
    manifest = json.loads(args.manifest.read_text())
    items = []
    for sample in manifest["samples"]:
        name = sample["file"]
        if Path(name).name != name:
            raise ValueError("Fixture paths must be plain filenames")
        items.append((cache / "frames" / name, sample["source_url"], sample["sha256"]))
    if args.models:
        items.extend(
            (cache / "vision" / name, MODEL_URLS[name], digest)
            for name, digest in MODELS.items()
        )
    with concurrent.futures.ThreadPoolExecutor(max_workers=4) as executor:
        pending = {executor.submit(fetch, item): item[0] for item in items}
        failed = []
        for future in concurrent.futures.as_completed(pending):
            try:
                print(future.result(), flush=True)
            except Exception as error:
                failed.append(pending[future].name)
                print(f"Unavailable {pending[future].name}: {error}", file=sys.stderr, flush=True)
    print(f"BARDWIDTH_GAMEPLAY_DIR={cache / 'frames'}")
    if args.models:
        print(f"BARDWIDTH_TEST_VISION_DIR={cache / 'vision'}")
    if failed:
        raise SystemExit(f"Could not verify {len(failed)} input(s). Existing verified files were kept.")


if __name__ == "__main__":
    main()
