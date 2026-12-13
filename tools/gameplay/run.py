#!/usr/bin/env python3
"""Bardwidth 0.19.0 | Run publisher-frame evaluation by Haytam Elbouhmidi."""

import argparse
import os
from pathlib import Path
import subprocess


VERSION = "0.19.0"
ROOT = Path(__file__).resolve().parents[2]
OPTIMIZED = (
    "rten", "rten-tensor", "rten-gemm", "rten-simd", "rten-vecmath",
    "rten-imageproc", "ocrs",
)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cache-dir", type=Path, required=True)
    parser.add_argument("--models-dir", type=Path)
    parser.add_argument("--manifest", type=Path, default=ROOT / "tests/gameplay/corpus-0.16.0.json", help="Versioned manifest with exact input hashes")
    parser.add_argument("--size", help="Diagnostic dimensions as WIDTHxHEIGHT")
    parser.add_argument("--report", type=Path, required=True)
    parser.add_argument("--filter", help="Evaluate fixture IDs containing this text")
    parser.add_argument("--scale", type=int, choices=(1, 2), default=1, help="OCR scale, 1 uses production dimensions")
    parser.add_argument("--strict", action="store_true", help="Fail on every missed or wrong scene")
    parser.add_argument("--release", action="store_true", help="Use the application release profile at optimization level 2")
    parser.add_argument("--baseline", action="store_true", help="Use the original detector and former landscape capture size with the current classifiers")
    parser.add_argument("--discovery", action="store_true", help="Scan each still image through the production Full and focused region order until OCR returns a scene or inactivity")
    parser.add_argument("--unseen", action="store_true", help="Record that the caller declares these frozen inputs unused during detector development, without changing evaluation behavior")
    parser.add_argument("--cargo", default="cargo")
    args = parser.parse_args()
    if args.baseline and (args.size or args.scale != 1):
        parser.error("The paired baseline cannot use size or scale overrides")
    if args.discovery and (args.baseline or args.size or args.scale != 1):
        parser.error("Discovery requires current production geometry without baseline, size or scale overrides")
    cache = args.cache_dir.resolve()
    models = (args.models_dir or cache / "vision").resolve()
    if not (cache / "frames").is_dir() or not models.is_dir():
        parser.error("Fetch the frame cache and release OCR models first")
    report = args.report.resolve()
    report.parent.mkdir(parents=True, exist_ok=True)
    environment = os.environ.copy()
    environment["BARDWIDTH_GAMEPLAY_DIR"] = str(cache / "frames")
    environment["BARDWIDTH_TEST_VISION_DIR"] = str(models)
    environment["BARDWIDTH_GAMEPLAY_REPORT"] = str(report)
    environment["BARDWIDTH_GAMEPLAY_PROFILE"] = "release opt-level 2" if args.release else "test profile with OCR dependencies optimized at level 2"
    environment["BARDWIDTH_GAMEPLAY_STRICT"] = "1" if args.strict else "0"
    environment["BARDWIDTH_GAMEPLAY_SCALE"] = str(args.scale)
    environment["BARDWIDTH_GAMEPLAY_BASELINE"] = "1" if args.baseline else "0"
    environment["BARDWIDTH_GAMEPLAY_DISCOVERY"] = "1" if args.discovery else "0"
    environment["BARDWIDTH_GAMEPLAY_UNSEEN"] = "1" if args.unseen else "0"
    if args.manifest:
        environment["BARDWIDTH_GAMEPLAY_MANIFEST"] = str(args.manifest.resolve())
    else:
        environment.pop("BARDWIDTH_GAMEPLAY_MANIFEST", None)
    if args.size:
        environment["BARDWIDTH_GAMEPLAY_SIZE"] = args.size
    else:
        environment.pop("BARDWIDTH_GAMEPLAY_SIZE", None)
    environment.setdefault("RTEN_NUM_THREADS", "1")
    if args.filter:
        environment["BARDWIDTH_GAMEPLAY_FILTER"] = args.filter
    else:
        environment.pop("BARDWIDTH_GAMEPLAY_FILTER", None)
    command = [args.cargo, "test"]
    if args.release:
        command.append("--release")
    command.append("--locked")
    if not args.release:
        for package in OPTIMIZED:
            command.extend(["--config", f"profile.dev.package.{package}.opt-level=2"])
    command.extend(["publisher_gameplay_corpus", "--", "--ignored", "--nocapture"])
    raise SystemExit(subprocess.run(command, cwd=ROOT, env=environment).returncode)


if __name__ == "__main__":
    main()
