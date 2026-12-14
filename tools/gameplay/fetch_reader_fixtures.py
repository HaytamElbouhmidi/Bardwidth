#!/usr/bin/env python3
"""Bardwidth 0.20.0 | Fetch pinned Reader inputs by Haytam Elbouhmidi."""

import argparse
import concurrent.futures
import hashlib
import json
from pathlib import Path
import sys
import threading

from fetch import ROOT, fetch_sample


VERSION = "0.20.0"
MENU_MANIFEST = "reader-menu-corpus-0.20.0-v3.json"
MENU_MANIFEST_SHA256 = "b617af160769a21c0fa11ff8d9c3d8951ef6219ae01ac3acb14a55361f1ec11f"
REQUIRED = (
    ("queue-corpus.json", "dota2-queue-2023", 323_455),
    ("league-legacy-corpus-0.16.0.json", "league-legacy-draft4", 831_723),
    ("shooter-queue-corpus-0.18.0.json", "valorant-interface-3", 175_544),
    ("corpus-0.16.0.json", "valorant-interface-1", 226_049),
    ("corpus-0.16.0.json", "valorant-interface-2", 216_732),
    ("league-queue-corpus-0.16.0.json", "league-player-2026-frame-0", 420_193),
    ("league-queue-corpus-0.16.0.json", "league-player-2026-frame-79", 420_193),
    ("followup-corpus-0.19.0.json", "1102190-0", 490_797),
    ("followup-corpus-0.19.0.json", "1102190-1", 463_071),
    ("followup-corpus-0.19.0.json", "1102190-3", 519_725),
    ("followup-corpus-0.19.0.json", "1102190-4", 289_391),
    ("followup-corpus-0.19.0.json", "1102190-5", 476_813),
    ("followup-corpus-0.19.0.json", "1092790-0", 637_184),
    (MENU_MANIFEST, "212680-2", 228_689),
    (MENU_MANIFEST, "212680-8", 249_733),
    (MENU_MANIFEST, "1102190-7", 322_941),
    (MENU_MANIFEST, "1385380-10", 389_908),
    (MENU_MANIFEST, "681730-2", 592_516),
    (MENU_MANIFEST, "1075740-2", 275_376),
    (MENU_MANIFEST, "1394130-6", 632_666),
    (MENU_MANIFEST, "646570-1", 308_360),
    (MENU_MANIFEST, "2742830-2", 621_119),
)
GIF_FRAMES = {
    "league-player-2026-frame-0": (
        0,
        "7bcfa229f5a6da3acc46d17a04748b6fff69bc6daff888941218f86adbf3b083",
        "1f02ee56139c1179db5e03184cb958f7e0e1922319b8c33940b6a2f3df5d9aec",
        "NotQueuePhase",
    ),
    "league-player-2026-frame-79": (
        79,
        "3866276a3b12baa73377ec18b357aa3ff89b2d421f7bef96503fa8f079da0efa",
        "f57250140cccb590197f2faf2fdefa55532c9cbbe2b51dddf38a98213990059e",
        "Waiting",
    ),
}
GIF_SOURCE_LOCK = threading.Lock()


def validate_extraction(sample):
    pin = GIF_FRAMES.get(sample["id"])
    if pin is None:
        if "extraction" in sample:
            raise ValueError("Only the two pinned supplementary League GIF frames may be extracted for Reader tests")
        return
    index, png_sha256, rgb_sha256, label = pin
    expected = {
        "format": "gif",
        "frame_index": index,
        "size": [498, 281],
        "rgb_sha256": rgb_sha256,
        "encoder": "canonical RGB PNG with uncompressed DEFLATE blocks",
        "transform": "Original frame pixels only. No scaling, sharpening, text replacement or crop.",
    }
    if (
        sample.get("file") != f"league-player-2026-frame-{index}.png"
        or sample.get("sha256") != png_sha256
        or sample.get("source_sha256") != "b8097cccab9e09ea8e35e2603b41761dcca7af7edfc470147a23aa414a705411"
        or sample.get("source_url") != "https://media1.tenor.com/m/Y_TQfBrgC7EAAAAd/averiq-queue.gif"
        or sample.get("label") != label
        or sample.get("extraction") != expected
    ):
        raise ValueError("The supplementary Reader frame differs from its frozen GIF, RGB or canonical PNG contract")


def fetch_fixture(directory, sample, expected_bytes):
    validate_extraction(sample)
    if "extraction" in sample:
        # These two frames share one cached GIF and its staging filename.
        with GIF_SOURCE_LOCK:
            result = fetch_sample(directory, sample)
    else:
        result = fetch_sample(directory, sample)
    if (directory / sample["file"]).stat().st_size != expected_bytes:
        raise ValueError(f"Original Reader fixture size changed: {sample['file']}")
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--directory", type=Path, required=True)
    args = parser.parse_args()
    directory = args.directory.resolve()
    inputs = []
    for manifest_name, sample_id, expected_bytes in REQUIRED:
        manifest = ROOT / "tests/gameplay" / manifest_name
        manifest_bytes = manifest.read_bytes()
        if manifest_name == MENU_MANIFEST and hashlib.sha256(manifest_bytes).hexdigest() != MENU_MANIFEST_SHA256:
            raise ValueError("The frozen menu Reader selection changed")
        data = json.loads(manifest_bytes)
        matches = [sample for sample in data["samples"] if sample["id"] == sample_id]
        if len(matches) != 1:
            raise ValueError(f"Expected one pinned fixture: {sample_id}")
        sample = matches[0]
        validate_extraction(sample)
        inputs.append((manifest_name, sample, expected_bytes))

    failed = False
    with concurrent.futures.ThreadPoolExecutor(max_workers=2) as pool:
        jobs = {
            pool.submit(fetch_fixture, directory, sample, expected_bytes): sample
            for _, sample, expected_bytes in inputs
        }
        for job in concurrent.futures.as_completed(jobs):
            sample = jobs[job]
            try:
                print(job.result(), flush=True)
            except Exception as error:
                failed = True
                print(f"Failed {sample['file']}: {error}", file=sys.stderr, flush=True)
    if failed:
        return 1

    from PIL import __version__ as pillow_version

    summary = {
        "version": VERSION,
        "directory": str(directory),
        "pillow_version": pillow_version,
        "fixtures": [
            {
                "id": sample["id"],
                "manifest": manifest,
                "file": sample["file"],
                "bytes": (directory / sample["file"]).stat().st_size,
                "sha256": hashlib.sha256((directory / sample["file"]).read_bytes()).hexdigest(),
                "source_manifest_label": sample["label"],
                "genre": sample.get("genre"),
                "reader_expectation": "Results" if sample["id"] in ("valorant-interface-1", "valorant-interface-2") else "Unknown" if sample["label"] in ("Abstain", "NotQueuePhase") else sample["label"],
                "extraction": sample.get("extraction"),
                "source_sha256": sample.get("source_sha256"),
                "evidence": "Frozen development menu regression with unchanged original bytes, source genre and source labels" if manifest == MENU_MANIFEST else "Supplementary low-resolution frames from one session, not independent native-client coverage" if sample["id"] in GIF_FRAMES else "Previously evaluated development fixture with unchanged original bytes and frozen follow-up labels" if manifest == "followup-corpus-0.19.0.json" else "Unchanged original image",
            }
            for manifest, sample, _ in inputs
        ],
    }
    print(json.dumps(summary, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
