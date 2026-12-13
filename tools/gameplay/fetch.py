#!/usr/bin/env python3
"""Bardwidth 0.14.0 | Fetch verified evaluation inputs by Haytam Elbouhmidi."""

import argparse
import concurrent.futures
import hashlib
import json
from pathlib import Path
import urllib.parse
import urllib.request


VERSION = "0.14.0"
ROOT = Path(__file__).resolve().parents[2]
MAX_BYTES = 16 * 1024 * 1024
MODELS = {
    "text-detection.onnx": "a917b23dbd9524b465df7e922641b3ff2981623df4ded5a0234004ef2fee7cfe",
    "text-recognition.onnx": "86c145c2edb96c8caed5b1ebb8f44d706408922211451c309c625157dd6061c5",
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


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cache-dir", type=Path, required=True)
    parser.add_argument("--models", action="store_true", help="Fetch the release OCR models too")
    args = parser.parse_args()
    cache = args.cache_dir.resolve()
    if cache.is_relative_to(ROOT):
        parser.error("Use a cache directory outside the repository to keep publisher images out of commits")
    manifest = json.loads((ROOT / "tests/gameplay/corpus.json").read_text())
    items = []
    for sample in manifest["samples"]:
        name = sample["file"]
        if Path(name).name != name:
            raise ValueError("Fixture paths must be plain filenames")
        items.append((cache / "frames" / name, sample["source_url"], sample["sha256"]))
    if args.models:
        items.extend(
            (cache / "vision" / name, f"https://ocrs-models.s3-accelerate.amazonaws.com/{name}", digest)
            for name, digest in MODELS.items()
        )
    with concurrent.futures.ThreadPoolExecutor(max_workers=4) as executor:
        for result in executor.map(fetch, items):
            print(result)
    print(f"BARDWIDTH_GAMEPLAY_DIR={cache / 'frames'}")
    if args.models:
        print(f"BARDWIDTH_TEST_VISION_DIR={cache / 'vision'}")


if __name__ == "__main__":
    main()
