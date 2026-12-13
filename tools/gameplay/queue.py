#!/usr/bin/env python3
"""Bardwidth 0.14.1 | Evaluate public matchmaking screenshots and gameplay controls."""

import argparse
import json
import os
from pathlib import Path
import subprocess

from run import OPTIMIZED, ROOT
from fetch import fetch


VERSION = "0.14.1"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--frames-dir", type=Path, required=True)
    parser.add_argument("--models-dir", type=Path, required=True)
    parser.add_argument("--report", type=Path, required=True)
    parser.add_argument("--region", choices=("full", "bottom", "top"), default="full")
    parser.add_argument("--fetch", action="store_true", help="Retrieve and verify original public screenshots")
    parser.add_argument("--cargo", default="cargo")
    args = parser.parse_args()
    frames = args.frames_dir.resolve()
    models = args.models_dir.resolve()
    if args.fetch:
        frames.mkdir(parents=True, exist_ok=True)
        corpus = json.loads((ROOT / "tests/gameplay/queue-corpus.json").read_text())
        for sample in corpus["samples"]:
            if Path(sample["file"]).name != sample["file"]:
                raise ValueError("Screenshot filenames must not contain a directory")
            print(fetch((frames / sample["file"], sample["source_url"], sample["sha256"])))
    if not frames.is_dir() or not models.is_dir():
        parser.error("Retrieve the original screenshots and release OCR models first")
    report = args.report.resolve()
    report.parent.mkdir(parents=True, exist_ok=True)
    environment = os.environ.copy()
    environment["BARDWIDTH_QUEUE_DIR"] = str(frames)
    environment["BARDWIDTH_TEST_VISION_DIR"] = str(models)
    environment["BARDWIDTH_QUEUE_REPORT"] = str(report)
    environment["BARDWIDTH_QUEUE_REGION"] = args.region
    environment["BARDWIDTH_QUEUE_PROFILE"] = "test profile with OCR dependencies optimized at level 2"
    environment.setdefault("RTEN_NUM_THREADS", "1")
    command = [args.cargo, "test", "--locked"]
    for package in OPTIMIZED:
        command.extend(["--config", f"profile.dev.package.{package}.opt-level=2"])
    command.extend(["public_queue_screenshots", "--", "--ignored", "--nocapture"])
    raise SystemExit(subprocess.run(command, cwd=ROOT, env=environment).returncode)


if __name__ == "__main__":
    main()
