#!/usr/bin/env python3
"""Bardwidth 0.20.1 synthetic-only resolution selection, revision 1.

Author: Haytam Elbouhmidi, Mechanical Engineer
No gameplay output path is read by this program.
"""

import argparse
import datetime
import hashlib
import json
import math
from pathlib import Path


CAPS = (64, 96, 128)


def digest(path):
    value = hashlib.sha256()
    with path.open("rb") as source:
        for block in iter(lambda: source.read(1024 * 1024), b""):
            value.update(block)
    return value.hexdigest()


def read_json(path):
    if path.stat().st_size > 4 * 1024 * 1024:
        raise ValueError("Selection evidence exceeds its bound")
    return json.loads(path.read_text())


def write_new(path, value):
    with path.open("x", encoding="utf-8") as target:
        json.dump(value, target, indent=2, allow_nan=False)
        target.write("\n")


def select_policy(records):
    if [row["cap"] for row in records] != list(CAPS):
        raise ValueError("All three predeclared caps must be present once and in order")
    eligible = []
    for row in records:
        if row["mode"] != "calibration" or row["observed_predictions"] != 0:
            raise ValueError("Selection is restricted to synthetic-only evidence")
        if not row["integrity_passed"]:
            raise ValueError("Source or evidence integrity failure prevents selection")
        if row["status"] not in {"complete", "blocked", "incomplete"}:
            raise ValueError("Unexpected synthetic audit status")
        if row["canary_gate_passed"]:
            times = row.get("non_warmup_cached_ms", [])
            if row["status"] != "complete" or row["observed_canaries"] != 4:
                raise ValueError("An incomplete stage cannot claim a passing gate")
            if row["process_exit_code"] != 0 or row["process_timed_out"]:
                raise ValueError("A failed process cannot claim a passing gate")
            if not (row["cache_equivalence_passed"] and row["synthetic_OTHER_EOG_passed"]
                    and row["synthetic_image_budget_passed"]
                    and row["cached_1600ms_passed"]):
                raise ValueError("A passing gate is missing required evidence")
            if len(times) != 2 or any(not math.isfinite(value) or value < 0 or value >= 1600 for value in times):
                raise ValueError("A passing gate violates the strict1600ms threshold")
            eligible.append(row["cap"])
    return max(eligible) if eligible else None


def select(root):
    if (root / "selection.json").exists() or (root / "pilot").exists():
        raise ValueError("Selection may only occur once before the pilot directory exists")
    protocol = read_json(root / "protocol.json")
    if protocol["predeclared_caps"] != list(CAPS):
        raise ValueError("The fixed cap list changed")
    pins = {entry["file"]: entry["sha256"] for entry in protocol["inputs"]}
    if digest(Path(__file__)) != pins["select_cap.py"]:
        raise ValueError("Selector source changed")
    protocol_sha = digest(root / "protocol.json")
    records = []
    evidence = []
    configs = {}
    executable_sha = None
    for cap in CAPS:
        stage = root / "calibration" / f"cap-{cap}"
        audit = read_json(stage / "audit.json")
        if audit["cap"] != cap or audit["audit_script_sha256"] != pins["audit.py"]:
            raise ValueError("Synthetic audit source or cap changed")
        if audit["protocol_sha256"] != protocol_sha:
            raise ValueError("Synthetic audit used a different protocol")
        checks = (
            ("candidate_config_sha256", "candidate-relocated.json"),
            ("stage_freeze_sha256", "stage-freeze.json"),
            ("execution_sha256", "execution.json"),
        )
        for key, name in checks:
            if audit[key] != digest(stage / name):
                raise ValueError("Synthetic evidence changed after its audit")
        raw = stage / "result.jsonl"
        if audit["raw_sha256"] != (digest(raw) if raw.exists() else None):
            raise ValueError("Synthetic output changed after its audit")
        freeze = read_json(stage / "stage-freeze.json")
        if freeze["cap"] != cap or freeze["mode"] != "calibration" or freeze["protocol_sha256"] != protocol_sha:
            raise ValueError("Synthetic execution freeze changed")
        if executable_sha is None:
            executable_sha = freeze["executable_sha256"]
        elif executable_sha != freeze["executable_sha256"]:
            raise ValueError("Caps used different executable bytes")
        config = read_json(stage / "candidate-relocated.json")
        if config["image_max_tokens"] != config["hard_image_token_cap"] or config["image_max_tokens"] != cap:
            raise ValueError("Candidate cap disagrees with selection evidence")
        records.append(audit)
        configs[cap] = config
        evidence.append({
            "cap": cap, "status": audit["status"], "canary_gate_passed": audit["canary_gate_passed"],
            "cache_equivalence_passed": audit.get("cache_equivalence_passed", False),
            "synthetic_OTHER_EOG_passed": audit.get("synthetic_OTHER_EOG_passed", False),
            "synthetic_image_budget_passed": audit.get("synthetic_image_budget_passed", False),
            "cached_1600ms_passed": audit.get("cached_1600ms_passed", False),
            "non_warmup_cached_ms": audit.get("non_warmup_cached_ms"),
            "raw_sha256": audit["raw_sha256"], "audit_sha256": digest(stage / "audit.json"),
            "candidate_config_sha256": audit["candidate_config_sha256"],
            "stage_freeze_sha256": audit["stage_freeze_sha256"],
            "execution_sha256": audit["execution_sha256"],
        })
    chosen = select_policy(records)
    selected_sha = None
    if chosen is not None:
        candidate = dict(configs[chosen])
        candidate["experiment_mode"] = "selected_native_pilot"
        selected_path = root / "selected-candidate.json"
        write_new(selected_path, candidate)
        selected_sha = digest(selected_path)
    selection = {
        "version": "0.20.1", "author": "Haytam Elbouhmidi, Mechanical Engineer",
        "selected_at_utc": datetime.datetime.now(datetime.timezone.utc).isoformat(),
        "selector_sha256": digest(Path(__file__)), "protocol_sha256": protocol_sha,
        "status": "selected" if chosen is not None else "no_synthetic_pass",
        "predeclared_caps": list(CAPS), "selected_cap": chosen,
        "selected_candidate_config_sha256": selected_sha, "executable_sha256": executable_sha,
        "rule": "Largest complete audited synthetic pass, fixed before any gameplay prediction.",
        "evidence": evidence,
        "gameplay_outputs_read": 0,
        "pilot_directory_existed_at_selection": False,
        "post_selection_policy": "One selected pilot only. Any recheck or pilot failure stops without fallback or reselection.",
    }
    write_new(root / "selection.json", selection)
    return selection


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("report_root", type=Path)
    args = parser.parse_args()
    selection = select(args.report_root.resolve())
    print(json.dumps({key: selection[key] for key in ("status", "selected_cap", "selected_candidate_config_sha256")}))


if __name__ == "__main__":
    main()
