#!/usr/bin/env python3
"""Bardwidth 0.20.0 | Frozen development replay by Haytam Elbouhmidi."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import subprocess
import sys
import time


VERSION = "0.20.0"
REPLAY_REVISION = 4
ROOT = Path(__file__).resolve().parents[2]
SOURCE_BASE = "c24cda8cea3c299fc6b1befa10b1892171dd001a"
SOURCE_TREE = "8ad579adc0ca7b14b5651869b7e8106ff623518a"
SOURCE_LEAF_COUNT = 346
TEST = "game_text::gameplay_evaluation::publisher_gameplay_corpus"
DATASETS = (
    ("development-main", "layout-development-corpus-0.20.0.json", 211,
     "f7a56da03913ea9804422384e7c8e7db9588cded83cf7a8b39ab05b492860fd1"),
    ("development-supplement", "layout-development-supplement-0.20.0.json", 36,
     "cd30f73b763bf0099f84ca80e9d598297557010475b7b142cab891782ede5b3e"),
    ("application-controls", "application-controls-0.20.0.json", 18,
     "e8cfb14544adcf146e897abd2a64bb5d916a40f2e0d10424efbb78becbfcef2a"),
)
SOURCE_FIELDS = {
    "recognizer_adapter_sha256": "src/game_text/recognizer.rs",
    "recognizer_primary_dictionary_sha256": "src/game_text/ppocrv6_dictionary.txt",
    "recognizer_fallback_model_sha256": "assets/models/en-ppocrv5-rec.onnx",
    "recognizer_fallback_dictionary_sha256": "src/game_text/en_ppocrv5_dictionary.txt",
    "layout_source_sha256": "src/game_text/layout.rs",
    "context_source_sha256": "src/game_text/context.rs",
    "planning_classifier_sha256": "src/game_text/planning.rs",
    "sidebar_adapter_sha256": "src/game_text/sidebar.rs",
    "game_text_sha256": "src/game_text.rs",
    "detector_adapter_sha256": "src/game_text/detector_model.rs",
    "menu_classifier_sha256": "src/game_text/menus.rs",
    "queue_classifier_sha256": "src/game_text/queue.rs",
    "lifecycle_classifier_sha256": "src/game_text/lifecycle.rs",
    "profile_sha256": "src/profile.rs",
    "capture_geometry_source_sha256": "src/game.rs",
    "evaluator_sha256": "tests/gameplay/evaluator.rs",
    "auto_cues_sha256": "src/auto_cues.rs",
    "visual_health_detector_sha256": "src/auto_cues/health.rs",
    "visual_combat_detector_sha256": "src/auto_cues/combat.rs",
}
SUPPLEMENTAL_SOURCE_PATHS = (
    "src/game_text/menu_panels.rs",
    "tests/gameplay/menu-panel-fixtures-0.20.0.json",
    "src/game_text/paused_choices.rs",
    "tests/gameplay/paused-choice-fixtures-0.20.0.json",
    "tests/gameplay/hand-evidence-fixtures-0.20.0.json",
)
MODEL_FIELDS = {
    "detector_source_model_sha256": (
        "text-detection.onnx",
        "a917b23dbd9524b465df7e922641b3ff2981623df4ded5a0234004ef2fee7cfe",
    ),
    "recognizer_source_model_sha256": (
        "text-recognition.onnx",
        "9ef676d6ed3c88256a2d92c640c44f25b0c40947e111b14b8be8f594091563e6",
    ),
}


def digest(path):
    result = hashlib.sha256()
    with path.open("rb") as source:
        for block in iter(lambda: source.read(65536), b""):
            result.update(block)
    return result.hexdigest()


def write_new(path, value):
    with path.open("x", encoding="utf-8") as output:
        json.dump(value, output, indent=2, ensure_ascii=False)
        output.write("\n")


def source_snapshot():
    source_tree = subprocess.check_output(
        ["git", "rev-parse", f"{SOURCE_BASE}^{{tree}}"], cwd=ROOT, text=True).strip()
    paths = subprocess.check_output(
        ["git", "ls-tree", "-r", "--name-only", "-z", SOURCE_BASE], cwd=ROOT
    ).decode("utf-8").rstrip("\0").split("\0")
    if source_tree != SOURCE_TREE or len(paths) != SOURCE_LEAF_COUNT:
        raise ValueError("The complete frozen source tree changed")
    subprocess.run(["git", "diff", "--exit-code", SOURCE_BASE, "--", *paths],
                   cwd=ROOT, check=True, stdout=subprocess.DEVNULL)
    commit = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip()
    return {
        "replay_revision": REPLAY_REVISION,
        "source_base_commit": SOURCE_BASE,
        "source_base_tree": SOURCE_TREE,
        "source_leaf_count": SOURCE_LEAF_COUNT,
        "checkout_commit": commit,
        "source_matches_base": True,
        "source_sha256": {key: digest(ROOT / path) for key, path in SOURCE_FIELDS.items()},
        "supplemental_source_sha256": {path: digest(ROOT / path)
                                       for path in SUPPLEMENTAL_SOURCE_PATHS},
        "cargo_lock_sha256": digest(ROOT / "Cargo.lock"),
        "cargo_manifest_sha256": digest(ROOT / "Cargo.toml"),
        "harness_sha256": digest(Path(__file__)),
    }


def execution_environment():
    cpu_model = None
    cpu_info = Path("/proc/cpuinfo")
    if cpu_info.is_file():
        for line in cpu_info.read_text(encoding="utf-8").splitlines():
            if line.startswith("model name"):
                cpu_model = line.partition(":")[2].strip()
                break
    return {
        "rustc_verbose_version": subprocess.check_output(["rustc", "-Vv"], cwd=ROOT, text=True).strip(),
        "cargo_version": subprocess.check_output(["cargo", "-V"], cwd=ROOT, text=True).strip(),
        "platform": platform.system(), "kernel": platform.release(),
        "architecture": platform.machine(), "libc": platform.libc_ver(),
        "cpu_model": cpu_model, "logical_cpu_count": os.cpu_count(),
        "allowed_cpu_count": len(os.sched_getaffinity(0)) if hasattr(os, "sched_getaffinity") else None,
        "build_profile": "release", "rten_num_threads": 1,
        "build_command": ["cargo", "test", "--release", "--locked", "--bin", "bardwidth",
                          "--no-run", "--message-format=json"],
    }


def manifests():
    selected = []
    for slug, name, count, expected_hash in DATASETS:
        path = ROOT / "tests/gameplay" / name
        if digest(path) != expected_hash:
            raise ValueError(f"Frozen manifest changed: {name}")
        data = json.loads(path.read_text(encoding="utf-8"))
        samples = data["samples"]
        if len(samples) != count or len({item["id"] for item in samples}) != count:
            raise ValueError(f"Unexpected sample count or repeated identity: {name}")
        for item in samples:
            if Path(item["file"]).name != item["file"]:
                raise ValueError("A fixture path is not a plain filename")
        selected.append((slug, path, expected_hash, samples))
    return selected


def logged(command, log, environment=None):
    with log.open("x", encoding="utf-8") as output:
        process = subprocess.Popen(command, cwd=ROOT, env=environment,
                                   stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                                   text=True, bufsize=1)
        for line in process.stdout:
            output.write(line)
            output.flush()
            if line.startswith(("Reading ", "Verified ", "Unavailable ", "test ",
                                "test result:", "thread ", "error:", "failures:")) or " -> " in line:
                print(line.rstrip(), flush=True)
        return process.wait()


def prepare(cache, output):
    record = {"version": VERSION, **source_snapshot(), "selected_total": 265,
              "datasets": [], "complete": False}
    for index, (slug, manifest, manifest_hash, samples) in enumerate(manifests()):
        directory = cache / slug
        command = [sys.executable, "tools/gameplay/fetch.py", "--cache-dir", str(directory),
                   "--manifest", str(manifest)]
        if index == 0:
            command.append("--models")
        status = logged(command, output / f"fetch-{slug}.txt")
        verified = 0
        missing_or_changed = []
        for item in samples:
            path = directory / "frames" / item["file"]
            if path.is_file() and digest(path) == item["sha256"]:
                verified += 1
            else:
                missing_or_changed.append(item["id"])
        record["datasets"].append({"dataset": slug, "manifest_sha256": manifest_hash,
                                   "selected": len(samples), "verified": verified,
                                   "fetch_exit_code": status,
                                   "missing_or_changed": missing_or_changed})
    model_dir = cache / DATASETS[0][0] / "vision"
    record["models"] = {name: {"expected_sha256": pin,
                              "actual_sha256": digest(model_dir / name) if (model_dir / name).is_file() else None}
                        for name, pin in MODEL_FIELDS.values()}
    record["complete"] = (
        all(row["fetch_exit_code"] == 0 and row["selected"] == row["verified"] for row in record["datasets"])
        and all(row["actual_sha256"] == row["expected_sha256"] for row in record["models"].values())
    )
    record["verified_total"] = sum(row["verified"] for row in record["datasets"])
    write_new(output / "acquisition.json", record)
    if not record["complete"]:
        raise RuntimeError("The full frozen input selection could not be verified. No images were substituted.")


def test_executable(build_artifacts):
    found = set()
    for line in build_artifacts.read_text(encoding="utf-8").splitlines():
        try:
            item = json.loads(line)
        except json.JSONDecodeError:
            continue
        if (item.get("reason") == "compiler-artifact"
                and item.get("target", {}).get("name") == "bardwidth"
                and item.get("profile", {}).get("test") is True
                and item.get("executable")):
            found.add(item["executable"])
    if len(found) != 1:
        raise ValueError("Expected exactly one current Bardwidth test executable")
    path = Path(found.pop()).resolve(strict=True)
    if not path.is_relative_to(ROOT / "target"):
        raise ValueError("The test executable is outside the current build directory")
    return path


def validate_report(report, manifest_hash, samples, source_hashes):
    if (report["manifest_sha256"] != manifest_hash or report["discovery_mode"] is not True
            or report["unseen_declared"] is not False or report["baseline_mode"] is not False
            or report["capture_override"] is not False or report["rten_threads"] != "1"):
        raise ValueError("The report used an unexpected manifest or diagnostic mode")
    for key, expected in source_hashes.items():
        if report.get(key) != expected:
            raise ValueError(f"Compiled source does not match the pinned checkout: {key}")
    for key, (_, expected) in MODEL_FIELDS.items():
        if report.get(key) != expected:
            raise ValueError(f"The report used an unexpected OCR model: {key}")
    rows = report["rows"]
    original = {item["id"]: item for item in samples}
    if len(rows) != len(samples) or {row["id"] for row in rows} != set(original):
        raise ValueError("The report did not retain every selected sample exactly once")
    for row in rows:
        selected = original[row["id"]]
        if (row["source_sha256"] != selected["sha256"] or row["expected"] != selected["label"]
                or row["split"] != selected["split"] or row["matched"] != (row["expected"] == row["predicted"])):
            raise ValueError("The report changed original source identity or labels")
    target = {"Menu", "Planning"}
    return {
        "frames": len(rows),
        "positive_cases": sum(row["expected"] != "Abstain" for row in rows),
        "positive_matches": sum(row["expected"] != "Abstain" and row["matched"] for row in rows),
        "abstention_cases": sum(row["expected"] == "Abstain" for row in rows),
        "false_triggers": sum(row["expected"] == "Abstain" and not row["matched"] for row in rows),
        "menu_planning_cases": sum(row["expected"] in target for row in rows),
        "menu_planning_exact_matches": sum(row["expected"] in target and row["matched"] for row in rows),
        "non_menu_planning_cases": sum(row["expected"] not in target for row in rows),
        "false_menu_planning_triggers": sum(row["expected"] not in target and row["predicted"] in target for row in rows),
        "categories": report["categories"],
    }


def replay(cache, output, build_artifacts):
    acquisition = json.loads((output / "acquisition.json").read_text(encoding="utf-8"))
    if acquisition["complete"] is not True:
        raise ValueError("Input verification must finish before evaluation")
    source = source_snapshot()
    binary = test_executable(build_artifacts)
    record = {"version": VERSION, **source, "binary_sha256": digest(binary), "selected_total": 265,
              "environment": execution_environment(),
              "command": [TEST, "--ignored", "--exact", "--nocapture", "--test-threads=1"],
              "scope": "Exposed development data only. Sequential unchanged-image discovery with no live capture or Reader freshness claim. Accuracy misses remain in the reports.",
              "datasets": [], "complete": False}
    failed = False
    for slug, manifest, manifest_hash, samples in manifests():
        report_path = output / f"{slug}-0.20.0.json"
        if report_path.exists():
            raise ValueError("Refusing to overwrite an existing diagnostic report")
        environment = os.environ.copy()
        for name in list(environment):
            if name.startswith("BARDWIDTH_GAMEPLAY_") or name == "BARDWIDTH_READER_TRACE":
                environment.pop(name)
        environment.update({
            "RTEN_NUM_THREADS": "1",
            "BARDWIDTH_TEST_VISION_DIR": str(cache / DATASETS[0][0] / "vision"),
            "BARDWIDTH_GAMEPLAY_DIR": str(cache / slug / "frames"),
            "BARDWIDTH_GAMEPLAY_MANIFEST": str(manifest),
            "BARDWIDTH_GAMEPLAY_REPORT": str(report_path),
            "BARDWIDTH_GAMEPLAY_BASELINE": "0", "BARDWIDTH_GAMEPLAY_DISCOVERY": "1",
            "BARDWIDTH_GAMEPLAY_UNSEEN": "0", "BARDWIDTH_GAMEPLAY_STRICT": "0",
            "BARDWIDTH_GAMEPLAY_SCALE": "1",
            "BARDWIDTH_GAMEPLAY_PROFILE": "native Linux release profile, one RTen thread",
        })
        started = time.monotonic()
        status = logged([str(binary), *record["command"]], output / f"replay-{slug}.txt", environment)
        result = {"dataset": slug, "selected": len(samples), "manifest_sha256": manifest_hash,
                  "exit_code": status, "elapsed_seconds": time.monotonic() - started, "complete": False}
        try:
            if status != 0:
                raise ValueError("The diagnostic test did not complete successfully")
            report = json.loads(report_path.read_text(encoding="utf-8"))
            result.update(validate_report(report, manifest_hash, samples, source["source_sha256"]))
            result["report_sha256"] = digest(report_path)
            result["complete"] = True
        except (OSError, ValueError, KeyError, TypeError) as error:
            failed = True
            result["error"] = str(error)
        record["datasets"].append(result)
        print(json.dumps(result), flush=True)
    record["complete"] = not failed and len(record["datasets"]) == len(DATASETS)
    record["verified_report_frames"] = sum(row.get("frames", 0) for row in record["datasets"])
    write_new(output / "execution.json", record)
    if failed:
        raise RuntimeError("One or more complete development reports failed verification. Original failures were retained.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("phase", choices=("prepare", "run"))
    parser.add_argument("--cache-dir", required=True, type=Path)
    parser.add_argument("--output-dir", required=True, type=Path)
    parser.add_argument("--build-artifacts", type=Path)
    args = parser.parse_args()
    cache = args.cache_dir.resolve()
    if cache.is_relative_to(ROOT):
        parser.error("Keep original media outside the repository")
    output = args.output_dir.resolve()
    output.mkdir(parents=True, exist_ok=True)
    try:
        if args.phase == "prepare":
            prepare(cache, output)
        else:
            if args.build_artifacts is None:
                raise ValueError("The run phase requires Cargo build artifacts")
            replay(cache, output, args.build_artifacts.resolve())
    except Exception as error:
        failure = output / f"{args.phase}-failure.json"
        if not failure.exists():
            write_new(failure, {
                "version": VERSION, "phase": args.phase, "complete": False,
                "selected_total": 265, "error_type": type(error).__name__, "error": str(error),
                "selected_datasets": [{"dataset": slug, "selected": count}
                                      for slug, _, count, _ in DATASETS],
            })
        raise


if __name__ == "__main__":
    main()
