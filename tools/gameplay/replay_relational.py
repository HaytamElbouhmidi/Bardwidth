#!/usr/bin/env python3
"""Bardwidth 0.20.0 | Relational revision 3 replay by Haytam Elbouhmidi."""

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
REPLAY_REVISION = 5
ROOT = Path(__file__).resolve().parents[2]
SOURCE_BASE = "c24cda8cea3c299fc6b1befa10b1892171dd001a"
SOURCE_TREE = "8ad579adc0ca7b14b5651869b7e8106ff623518a"
SOURCE_LEAF_COUNT = 346
EVIDENCE_PARENT = "90100a5e54eecfc9cf948e2d894c6ce6e825df23"
EVIDENCE_TREE = "5bf74c73b3ea48929b96b470fd81cc387e4954e0"
EVIDENCE_LEAF_COUNT = 391
CANDIDATE_RECORD = "tests/gameplay/relational-candidate-v3"
CANDIDATE_FREEZE = "952ebf7c8e1d9900e20d4f321653c6a8ef8eb2e8c0c49a1dea2ca8be3306dcd5"
FOCUSED_EXECUTION = "866cd61e2553584dfd2cafb624a63c570d36bc20e56e508b76d5795b7d119ce5"
BASELINE_REPORT_ROOT = "tests/gameplay/development-runtime-baseline-0.20.0"
BASELINE_EXECUTION = "e0f4ac328336efd6ddaee5812a28629df9a440f85893283eaba07e084b66d1a8"
BASELINE_REPORTS = {
    "development-main": "8a6b3cd7247119dd4f78cde0ef6907a50e5efb6bc8b0c5ff7c17900ae0429aba",
    "development-supplement": "0756b80cf0945a2b15455276627157dd80baa04d9793b18dde6bc34bbf32d282",
    "application-controls": "e8dd4ae6ce9ea2c43509e04cb1988197579521d0e77a322c19776beedd116e2e",
}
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
    "src/game_text/hand_layout.rs",
    "src/game_text/shop_grid.rs",
    "src/game_text/relational_test_support.rs",
    "src/game_text/reader.rs",
    "tests/gameplay/relational-layout-fixtures-0.20.0.json",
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


def tree_paths(commit, expected_tree, expected_count):
    tree = subprocess.check_output(
        ["git", "rev-parse", f"{commit}^{{tree}}"], cwd=ROOT, text=True).strip()
    paths = subprocess.check_output(
        ["git", "ls-tree", "-r", "--name-only", "-z", commit], cwd=ROOT
    ).decode("utf-8").rstrip("\0").split("\0")
    if tree != expected_tree or len(paths) != expected_count:
        raise ValueError("A complete frozen source or evidence tree changed")
    return paths


def candidate_inputs():
    path = ROOT / CANDIDATE_RECORD / "source-freeze-v3.json"
    if digest(path) != CANDIDATE_FREEZE:
        raise ValueError("The approved candidate freeze changed")
    frozen = json.loads(path.read_text(encoding="utf-8"))
    if frozen["baseline_commit"] != SOURCE_BASE or frozen["candidate_revision"] != 3:
        raise ValueError("The candidate does not use the approved source baseline")
    pins = {}
    for name, pin in frozen["candidate_files"].items():
        relative = Path(name).relative_to("candidate")
        if relative.is_absolute() or ".." in relative.parts:
            raise ValueError("A candidate source path is invalid")
        path = ROOT / relative
        if digest(path) != pin:
            raise ValueError(f"Approved candidate bytes changed: {relative}")
        pins[relative.as_posix()] = pin
    if len(pins) != 9:
        raise ValueError("The frozen candidate file count changed")
    return pins


def source_snapshot():
    paths = tree_paths(SOURCE_BASE, SOURCE_TREE, SOURCE_LEAF_COUNT)
    evidence_paths = tree_paths(EVIDENCE_PARENT, EVIDENCE_TREE, EVIDENCE_LEAF_COUNT)
    pins = candidate_inputs()
    unchanged_source = sorted(set(paths) - set(pins))
    subprocess.run(["git", "diff", "--exit-code", SOURCE_BASE, "--", *unchanged_source],
                   cwd=ROOT, check=True, stdout=subprocess.DEVNULL)
    workflow = ".github/workflows/recognition-evaluation.yml"
    unchanged_evidence = sorted(set(evidence_paths) - set(pins) - {workflow})
    subprocess.run(["git", "diff", "--exit-code", EVIDENCE_PARENT, "--", *unchanged_evidence],
                   cwd=ROOT, check=True, stdout=subprocess.DEVNULL)
    subprocess.run(["git", "diff", "--exit-code", "HEAD", "--"],
                   cwd=ROOT, check=True, stdout=subprocess.DEVNULL)
    current_paths = subprocess.check_output(
        ["git", "ls-tree", "-r", "--name-only", "-z", "HEAD"], cwd=ROOT
    ).decode("utf-8").rstrip("\0").split("\0")
    additions = set(current_paths) - set(evidence_paths)
    allowed_added = set(pins) | {"tools/gameplay/replay_relational.py"}
    if any(path not in allowed_added and not path.startswith(CANDIDATE_RECORD + "/")
           for path in additions):
        raise ValueError("The candidate includes an unapproved added source path")
    commit = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip()
    return {
        "replay_revision": REPLAY_REVISION,
        "candidate_revision": 3,
        "candidate_freeze_sha256": CANDIDATE_FREEZE,
        "candidate_files_sha256": pins,
        "source_base_commit": SOURCE_BASE,
        "source_base_tree": SOURCE_TREE,
        "source_leaf_count": SOURCE_LEAF_COUNT,
        "evidence_parent_commit": EVIDENCE_PARENT,
        "evidence_parent_tree": EVIDENCE_TREE,
        "preserved_parent_leaves": len(unchanged_evidence),
        "checkout_commit": commit,
        "source_matches_base_except_frozen_candidate": True,
        "source_matches_approved_candidate": True,
        "prior_evidence_preserved": True,
        "live_reader_freshness_applied": False,
        "production_worker_deadline_ms": 2400,
        "deadline_scope": "The production source keeps its existing absolute deadline. This unchanged still-image accuracy evaluator does not apply that deadline or establish Reader freshness.",
        "source_sha256": {key: digest(ROOT / path) for key, path in SOURCE_FIELDS.items()},
        "supplemental_source_sha256": {path: digest(ROOT / path)
                                       for path in SUPPLEMENTAL_SOURCE_PATHS},
        "cargo_lock_sha256": digest(ROOT / "Cargo.lock"),
        "cargo_manifest_sha256": digest(ROOT / "Cargo.toml"),
        "harness_sha256": digest(Path(__file__)),
        "workflow_sha256": digest(ROOT / workflow),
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


def focused_test_names():
    path = ROOT / CANDIDATE_RECORD / "validation-v3-attempt1/execution.json"
    if digest(path) != FOCUSED_EXECUTION:
        raise ValueError("The preserved focused-test execution record changed")
    record = json.loads(path.read_text(encoding="utf-8"))
    names = record["test_names"]
    if (record["passed"] != 11 or record["failed"] != 0
            or len(names) != 11 or len(set(names)) != 11):
        raise ValueError("The approved focused-test inventory changed")
    return names


def verify_focused(output, build_artifacts):
    source = source_snapshot()
    binary = test_executable(build_artifacts)
    names = focused_test_names()
    listed = subprocess.check_output(
        [str(binary), "--list"], cwd=ROOT, text=True, timeout=30)
    with (output / "focused-test-list.txt").open("x", encoding="utf-8") as target:
        target.write(listed)
    available = {line.removesuffix(": test") for line in listed.splitlines()
                 if line.endswith(": test")}
    missing = sorted(set(names) - available)
    plan = {
        "version": VERSION, **source, "binary_sha256": digest(binary),
        "test_names": names, "missing_tests": missing,
        "scope": "Native recorded-line regressions only. No image inference or Reader claim.",
    }
    write_new(output / "focused-test-plan.json", plan)
    if missing:
        raise ValueError("Required tests are absent from the current native executable")
    results = []
    for index, name in enumerate(names):
        log = output / f"focused-test-{index + 1:02d}.txt"
        command = [str(binary), name, "--exact", "--nocapture", "--test-threads=1"]
        started = time.monotonic()
        timed_out = False
        with log.open("x", encoding="utf-8") as target:
            try:
                status = subprocess.run(command, cwd=ROOT, stdout=target,
                                        stderr=subprocess.STDOUT, timeout=120).returncode
            except subprocess.TimeoutExpired:
                status = None
                timed_out = True
        text = log.read_text(encoding="utf-8")
        result = {
            "name": name, "exit_code": status, "timed_out": timed_out,
            "passed": status == 0 and name in text and "1 passed; 0 failed" in text,
            "elapsed_seconds": time.monotonic() - started,
            "log": log.name, "log_sha256": digest(log),
        }
        write_new(output / f"focused-test-{index + 1:02d}.json", result)
        results.append(result)
        print(json.dumps(result), flush=True)
    passed = sum(result["passed"] for result in results)
    record = {**plan, "tests": results, "passed": passed, "failed": 11 - passed,
              "complete": passed == 11}
    write_new(output / "focused-tests.json", record)
    if passed != 11:
        raise RuntimeError("Native focused tests failed. All original logs were retained.")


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


def compare_baseline(output, source_hashes):
    baseline_root = ROOT / BASELINE_REPORT_ROOT
    baseline_execution = baseline_root / "execution.json"
    if digest(baseline_execution) != BASELINE_EXECUTION:
        raise ValueError("The preserved c24 execution record changed")
    baseline_source = json.loads(baseline_execution.read_text(encoding="utf-8"))["source_sha256"]
    target = {"Menu", "Planning"}
    rows = []
    for slug, _, manifest_hash, samples in manifests():
        baseline_path = baseline_root / f"{slug}-0.20.0.json"
        candidate_path = output / f"{slug}-0.20.0.json"
        if digest(baseline_path) != BASELINE_REPORTS[slug]:
            raise ValueError("A preserved c24 baseline report changed")
        baseline = json.loads(baseline_path.read_text(encoding="utf-8"))
        candidate = json.loads(candidate_path.read_text(encoding="utf-8"))
        validate_report(baseline, manifest_hash, samples, baseline_source)
        validate_report(candidate, manifest_hash, samples, source_hashes)
        current = {row["id"]: row for row in candidate["rows"]}
        for before in baseline["rows"]:
            after = current[before["id"]]
            if (before["source_sha256"] != after["source_sha256"]
                    or before["expected"] != after["expected"]
                    or before["split"] != after["split"]):
                raise ValueError("A baseline comparison changed identity or labels")
            rows.append({
                "dataset": slug, "id": before["id"],
                "source_sha256": before["source_sha256"], "expected": before["expected"],
                "baseline_predicted": before["predicted"], "candidate_predicted": after["predicted"],
                "baseline_matched": before["matched"], "candidate_matched": after["matched"],
            })
    targets = [row for row in rows if row["expected"] in target]
    controls = [row for row in rows if row["expected"] not in target]
    if (len(rows) != 265 or len(targets) != 144 or len(controls) != 121
            or sum(row["baseline_matched"] for row in targets) != 29):
        raise ValueError("The frozen c24 comparison denominator or result changed")
    report = {
        "version": VERSION, "candidate_revision": 3,
        "baseline_commit": SOURCE_BASE, "baseline_workflow_run": 49208134939,
        "candidate_freeze_sha256": CANDIDATE_FREEZE,
        "selected_total": 265, "target_cases": 144, "non_target_cases": 121,
        "baseline_target_matches": 29,
        "candidate_target_matches": sum(row["candidate_matched"] for row in targets),
        "candidate_false_targets": sum(row["candidate_predicted"] in target for row in controls),
        "gains": [row for row in targets if not row["baseline_matched"] and row["candidate_matched"]],
        "losses": [row for row in targets if row["baseline_matched"] and not row["candidate_matched"]],
        "new_false_targets": [row for row in controls if row["candidate_predicted"] in target
                              and row["baseline_predicted"] not in target],
        "all_changed_predictions": [row for row in rows
                                    if row["baseline_predicted"] != row["candidate_predicted"]],
        "baseline_reports_sha256": BASELINE_REPORTS,
        "candidate_reports_sha256": {slug: digest(output / f"{slug}-0.20.0.json")
                                     for slug, _, _, _ in DATASETS},
        "live_reader_freshness_applied": False,
        "scope": "Accuracy comparison with the separate c24 development baseline on unchanged originals. This does not compare the released 8ea tree or its 31/174 score. Diagnostic elapsed times are not live Reader eligibility. A separate actual Reader gate is required before integration.",
        "rows": rows,
    }
    write_new(output / "comparison-with-c24.json", report)


def replay(cache, output, build_artifacts):
    acquisition = json.loads((output / "acquisition.json").read_text(encoding="utf-8"))
    if acquisition["complete"] is not True:
        raise ValueError("Input verification must finish before evaluation")
    source = source_snapshot()
    binary = test_executable(build_artifacts)
    focused = json.loads((output / "focused-tests.json").read_text(encoding="utf-8"))
    if (focused["complete"] is not True or focused["passed"] != 11
            or focused["failed"] != 0 or focused["binary_sha256"] != digest(binary)
            or focused["test_names"] != focused_test_names()
            or focused["candidate_freeze_sha256"] != CANDIDATE_FREEZE):
        raise ValueError("The exact current binary must pass all eleven focused tests before replay")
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
    record["verified_report_frames"] = sum(row.get("frames", 0) for row in record["datasets"])
    record["baseline_comparison"] = {"complete": False, "not_run": failed}
    if not failed:
        try:
            compare_baseline(output, source["source_sha256"])
            record["baseline_comparison"] = {
                "complete": True,
                "report_sha256": digest(output / "comparison-with-c24.json"),
            }
        except (OSError, ValueError, KeyError, TypeError) as error:
            failed = True
            record["baseline_comparison"] = {"complete": False, "error": str(error)}
    record["complete"] = (not failed and len(record["datasets"]) == len(DATASETS)
                          and record["verified_report_frames"] == 265)
    write_new(output / "execution.json", record)
    if not record["complete"]:
        raise RuntimeError("One or more complete development reports or their baseline comparison failed verification. Original failures were retained.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("phase", choices=("prepare", "verify", "run"))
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
                raise ValueError("Native verification and replay require Cargo build artifacts")
            if args.phase == "verify":
                verify_focused(output, args.build_artifacts.resolve())
            else:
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
