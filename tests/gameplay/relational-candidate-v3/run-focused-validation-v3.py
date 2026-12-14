#!/usr/bin/env python3
"""Bardwidth 0.20.0 | Isolated relational candidate revision 3 validation."""

import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import time


ROOT = Path(__file__).resolve().parent
CHECKOUT = ROOT / "validation-checkout-v3"
OUTPUT = ROOT / "validation-v3-attempt1"
TESTS = [
    "game_text::menus::tests::recorded_reward_variants_need_distinct_boxes_and_an_independent_skip",
    "game_text::menus::tests::exact_functional_reward_actions_do_not_accept_instruction_fragments",
    "game_text::menus::tests::reward_extensions_keep_recorded_outcomes_and_all_non_target_controls",
    "game_text::shop_grid::tests::recorded_shop_requires_exit_distinct_prices_and_named_cells",
    "game_text::shop_grid::tests::all_recorded_non_target_passes_reject_the_shop_proof",
    "game_text::shop_grid::tests::shop_grid_keeps_outcome_and_sticky_opponent_precedence",
    "game_text::hand_layout::tests::recorded_rows_and_rails_keep_their_exact_turn_and_independent_support",
    "game_text::hand_layout::tests::physical_cells_cannot_reuse_one_cost_or_resource_as_two_observations",
    "game_text::hand_layout::tests::shifted_cost_boxes_do_not_create_independent_cells",
    "game_text::hand_layout::tests::all_non_target_frames_keep_empty_hand_and_outcome_guards",
    "game_text::hand_layout::tests::current_baseline_hand_recoveries_are_retained_without_new_gain_claims",
]


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def write_report(report):
    (OUTPUT / "execution.json").write_text(json.dumps(report, indent=2) + "\n")


def main():
    OUTPUT.mkdir()
    frozen = json.loads((ROOT / "source-freeze-v3.json").read_text())
    for name, expected in frozen["candidate_files"].items():
        actual = CHECKOUT / Path(name).relative_to("candidate")
        if sha(actual) != expected:
            raise RuntimeError(f"Candidate source changed before compilation: {name}")
    report = {
        "version": "0.20.0",
        "candidate_revision": 3,
        "baseline_commit": frozen["baseline_commit"],
        "source_freeze_sha256": sha(ROOT / "source-freeze-v3.json"),
        "baseline_pin_record_sha256": sha(ROOT / "validation-baseline-pins-v2.json"),
        "candidate_pin_record_sha256": sha(ROOT / "validation-candidate-pins-v3.json"),
        "validation_script_sha256": sha(Path(__file__)),
        "profile": "release, Cargo.toml opt-level 2",
        "target_directory": os.environ.get("CARGO_TARGET_DIR"),
        "compiler": subprocess.check_output(["rustc", "--version"], text=True).strip(),
        "cargo": subprocess.check_output(["cargo", "--version"], text=True).strip(),
        "test_names": TESTS,
        "independent_data_access": False,
        "scope": "Isolated compile and recorded-line unit checks. No original-image inference or asynchronous Reader run.",
    }
    command = [
        "cargo", "test", "--release", "--locked", "--offline", "--no-run",
        "--bin", "bardwidth", "--message-format=json-render-diagnostics",
    ]
    report["build_command"] = command
    write_report(report)
    started = time.monotonic()
    with (OUTPUT / "build.jsonl").open("w") as stdout, (OUTPUT / "build.stderr").open("w") as stderr:
        result = subprocess.run(command, cwd=CHECKOUT, stdout=stdout, stderr=stderr)
    report["build_exit_code"] = result.returncode
    report["build_elapsed_seconds"] = time.monotonic() - started
    report["build_stdout_sha256"] = sha(OUTPUT / "build.jsonl")
    report["build_stderr_sha256"] = sha(OUTPUT / "build.stderr")
    write_report(report)
    if result.returncode:
        print(json.dumps({"build_exit_code": result.returncode, "report": str(OUTPUT / "execution.json")}))
        return result.returncode
    executables = []
    for line in (OUTPUT / "build.jsonl").read_text().splitlines():
        entry = json.loads(line)
        if entry.get("reason") == "compiler-artifact" and entry.get("target", {}).get("name") == "bardwidth" and entry.get("profile", {}).get("test") and entry.get("executable"):
            executables.append(Path(entry["executable"]))
    if len(executables) != 1:
        raise RuntimeError(f"Expected one candidate test executable, found {executables}")
    executable = OUTPUT / "bardwidth-relational-tests-v3"
    shutil.copy2(executables[0], executable)
    report["binary_path"] = str(executable)
    report["binary_bytes"] = executable.stat().st_size
    report["binary_sha256"] = sha(executable)
    listed = subprocess.check_output([str(executable), "--list"], cwd=CHECKOUT, text=True)
    (OUTPUT / "test-list.txt").write_text(listed)
    available = {line.removesuffix(": test") for line in listed.splitlines() if line.endswith(": test")}
    missing = sorted(set(TESTS) - available)
    if missing:
        report["missing_tests"] = missing
        write_report(report)
        raise RuntimeError(f"Required tests absent from candidate executable: {missing}")
    report["tests"] = []
    for index, test in enumerate(TESTS):
        log = OUTPUT / f"test-{index + 1:02d}.txt"
        started = time.monotonic()
        with log.open("w") as output:
            result = subprocess.run([str(executable), test, "--exact", "--nocapture", "--test-threads=1"], cwd=CHECKOUT, stdout=output, stderr=subprocess.STDOUT)
        text = log.read_text()
        passed = result.returncode == 0 and "1 passed; 0 failed" in text
        report["tests"].append({"name": test, "passed": passed, "exit_code": result.returncode, "elapsed_seconds": time.monotonic() - started, "log": log.name, "log_sha256": sha(log)})
        write_report(report)
        print(json.dumps({"test": test, "passed": passed}), flush=True)
    report["passed"] = sum(test["passed"] for test in report["tests"])
    report["failed"] = len(TESTS) - report["passed"]
    report["post_validation_candidate_pins_match"] = all(sha(CHECKOUT / Path(name).relative_to("candidate")) == expected for name, expected in frozen["candidate_files"].items())
    write_report(report)
    print(json.dumps({"passed": report["passed"], "failed": report["failed"], "report": str(OUTPUT / "execution.json")}))
    return 0 if report["failed"] == 0 and report["post_validation_candidate_pins_match"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
