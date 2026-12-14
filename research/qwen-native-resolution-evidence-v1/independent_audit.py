#!/usr/bin/env python3
"""Bardwidth v0.20.1 independent native resolution evidence review.

Author: Haytam Elbouhmidi, Mechanical Engineer
Read completed reports only. No model or image is opened or executed.
"""

import argparse
from collections import Counter
from datetime import datetime, timezone
import hashlib
import json
import math
from pathlib import Path
import struct


PROTOCOL_SHA = "a0f33289fd88adb4c845ba88fb266301c6a9d63f3d07300f7738daf80dba9e9f"
COMMIT = "72b98e89da81faec8ab1a77b86e1e1adb9ac0cf0"
RUN = "49223151443"
CAPS = (64, 96, 128)
TOKENS = {64: 60, 96: 91, 128: 120}
STEPS = ("cached_warmup_a", "uncached_a_reference", "cached_b_intervening_image", "cached_a_after_b")
LABELS = {b"MAP", b"MENU", b"PLANNING", b"OTHER"}


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def blob(path, expected=None):
    require(path.is_file() and not path.is_symlink(), f"Missing regular evidence: {path}")
    require(path.stat().st_size <= 8 * 1024 * 1024, f"Unbounded evidence: {path}")
    data = path.read_bytes()
    if expected:
        require(hashlib.sha256(data).hexdigest() == expected, f"Evidence checksum: {path}")
    return data


def sha(path):
    return hashlib.sha256(blob(path)).hexdigest()


def load(path, expected=None):
    return json.loads(blob(path, expected), parse_constant=lambda value: (_ for _ in ()).throw(ValueError(value)))


def close(left, right):
    return math.isclose(left, right, rel_tol=0, abs_tol=1e-6)


def observation(row, prefix, cap):
    tokens = row["selected_tokens"]
    require(len(tokens) <= 8 and [t["id"] for t in tokens] == row["generated_token_ids"], "Token identity or cap")
    require(all(type(t["id"]) is int and 0 <= t["id"] < 248320 for t in tokens), "Vocabulary bound")
    require(not any(t["end_of_generation"] for t in tokens[:-1]), "Tokens after EOG")
    for token in tokens:
        require(type(token["end_of_generation"]) is bool, "EOG type")
        require(math.isfinite(token["raw_logit"]) and math.isfinite(token["raw_log_probability"])
                and token["raw_log_probability"] <= 1e-9, "Invalid selected-token probability")
    raw = b"".join(bytes.fromhex(t["piece_hex"]) for t in tokens if not t["end_of_generation"])
    require(raw == bytes.fromhex(row["raw_output_hex"]), "Raw token bytes disagree")
    try:
        display = raw.decode("utf-8")
    except UnicodeDecodeError:
        require(row["diagnostic_label"] is None, "Malformed UTF-8 became an accepted label")
    else:
        require(display == row["raw_output"], "Raw output display disagrees")
    stop = row["stop_reason"]
    require(stop in {"end_of_generation", "max_tokens", "timeout", "error"}, "Unknown stop")
    if stop == "end_of_generation":
        require(tokens and tokens[-1]["end_of_generation"], "Missing EOG token")
    if stop == "max_tokens":
        require(len(tokens) == 8 and not tokens[-1]["end_of_generation"], "Invalid truncation")
    trimmed = raw.strip(b" \t\r\n")
    parsed = trimmed.decode("ascii") if stop == "end_of_generation" and trimmed in LABELS else None
    require(parsed == row["diagnostic_label"], "Strict literal parser mismatch")
    for key, value in row.items():
        if key.endswith("_ms"):
            require(type(value) in (int, float) and math.isfinite(value) and value >= 0, f"Invalid duration {key}")
    require(close(row["language_prefill_ms"], sum(row[k] for k in (
        "constant_prefix_prefill_ms", "image_embedding_prefill_ms", "trailing_text_prefill_ms"))), "Prefill sum")
    require(row["prefix_restore_ms"] <= row["native_preprocessing_and_input_ms"], "Restore outside preprocessing")
    require(row["log_probability_diagnostic_ms_included_in_generation"] <= row["generation_ms"], "Diagnostic time overlap")
    require(sum(row[k] for k in ("native_preprocessing_and_input_ms", "vision_encoder_ms",
                                "language_prefill_ms", "generation_ms")) <= row["model_pipeline_ms"] + 1e-6,
            "Components exceed total")
    total = row["capture_and_matte_ms"] + row["model_pipeline_ms"]
    require(close(total, row["summed_fixture_capture_and_model_ms"]), "Capture/model time sum")
    eligible = parsed is not None and total < 2400
    require(row["strict_reader_time_eligible"] is eligible
            and row["strict_reader_label"] == (parsed if eligible else None), "Strict deadline mismatch")
    if parsed is not None:
        require("error" not in row and row["image_chunks"] == 1 and 0 < row["actual_image_tokens"] <= cap,
                "Accepted output lacks valid fresh image")
        require(row["actual_image_tokens"] + row["text_tokens"] + 8 <= 1024, "Context capacity")
        require(row["prefix_n_past"] == prefix["prefix_n_past"]
                and row["prefix_memory_pos_max"] == prefix["prefix_memory_pos_max"], "Restored prefix position")
        require(row["trailing_text_tokens"] > 0 and row["final_prefill_n_past"] > row["prefix_n_past"]
                and row["first_step_logits_count"] == 248320, "Fresh final logits missing")
        require(row["evaluated_text_tokens"] == (row["trailing_text_tokens"] if row["prefix_cache_used"]
                                                else row["text_tokens"]), "Unexpected repeated text")
    return parsed, eligible


def stage(root, directory, cap, protocol, binary_sha, mode):
    frozen = load(directory / "stage-freeze.json")
    execution = load(directory / "execution.json")
    recorded = load(directory / "audit.json")
    config = load(directory / "candidate-relocated.json")
    original = load(root / "candidate-original.json")
    allowed = {"model_path", "projector_path", "experiment_mode", "candidate_id",
               "image_max_tokens", "hard_image_token_cap"}
    require(set(config) == set(original)
            and all(config[key] == value for key, value in original.items() if key not in allowed),
            "Inference setting changed outside the approved cap")
    require(config["candidate_id"] == f"qwen35-08b-q4_0-q8-projector-resolution-cap{cap}"
            and config["experiment_mode"] == ("synthetic_calibration" if mode == "calibration" else "selected_native_pilot"),
            "Candidate identity or execution mode")
    require(frozen["source_commit"] == COMMIT and frozen["workflow_run"] == RUN, "Source/run association")
    require(frozen["protocol_sha256"] == PROTOCOL_SHA and frozen["cap"] == cap and frozen["mode"] == mode,
            "Stage mode or protocol")
    require(frozen["executable_sha256"] == binary_sha, "Executable changed between caps")
    require(frozen["candidate_config_sha256"] == sha(directory / "candidate-relocated.json"), "Configuration freeze")
    require(config["threads"] == 2 and config["image_min_tokens"] == 32 and config["context_tokens"] == 1024
            and config["hard_image_token_cap"] == config["image_max_tokens"] == cap, "Frozen runtime settings")
    for field, filename in (("stage_freeze_sha256", "stage-freeze.json"),
                            ("execution_sha256", "execution.json"),
                            ("candidate_config_sha256", "candidate-relocated.json")):
        require(recorded[field] == sha(directory / filename), "Recorded audit input mismatch")
    raw = blob(directory / "result.jsonl")
    raw_sha = hashlib.sha256(raw).hexdigest()
    require(raw_sha == execution["raw_sha256"] == recorded["raw_sha256"], "Raw report hash")
    records = [json.loads(line) for line in raw.splitlines()]
    header = ["metadata", "prefix_preparation", "canary", "canary", "canary", "canary", "canary_equivalence"]
    require([r["type"] for r in records[:7]] == header, "Incomplete or reordered canary")
    metadata, prefix = records[:2]
    require(metadata["candidate"] == config and metadata["candidate_config_sha256"] == frozen["candidate_config_sha256"],
            "Native configuration association")
    require(metadata["runtime_revision"] == protocol["runtime_revision"]
            and metadata["chat_template_sha256"] == protocol["model"]["chat_template_sha256"]
            and metadata["prompt_sha256"] == protocol["prompt_sha256"], "Runtime/model/template pin")
    require(hashlib.sha256(metadata["rendered_prompt"].encode()).hexdigest()
            == metadata["rendered_prompt_sha256"] == protocol["rendered_prompt_sha256"], "Rendered prompt pin")
    require(metadata["capture_inputs_sha256"] == sha(root / "capture-inputs.json"), "Capture registry pin")
    require(metadata["reported_decoder_threads"] == metadata["reported_batch_threads"] == 2, "Actual threads")
    require(prefix["prefix_token_ids"] == protocol["prefix_token_ids"]
            and prefix["prefix_text_tokens"] == prefix["prefix_n_past"] == len(prefix["prefix_token_ids"]), "Prefix tokens")
    require(prefix["prefix_memory_pos_max"] == prefix["prefix_n_past"] - 1, "Prefix position bound")
    require(0 < prefix["serialized_state_bytes"] <= 256 * 1024 * 1024, "Prefix state bound")
    canaries = records[2:6]
    parsed = []
    for index, row in enumerate(canaries):
        require(row["canary_step"] == STEPS[index] and row["prefix_cache_used"] is (index != 1), "Canary order/cache mode")
        require(row["input_shape"] == [1280, 720, 3] and row["capture_and_matte_ms"] == 0, "Synthetic geometry")
        require(row["input_sha256"] == protocol["synthetic_input_sha256"]["b" if index == 2 else "a"], "Synthetic hash")
        parsed.append(observation(row, prefix, cap)[0])
    comparison = records[6]
    arrays = []
    for key, name in (("uncached_logits", "result.jsonl.uncached-a.f32"),
                      ("cached_logits", "result.jsonl.cached-a.f32")):
        data = blob(directory / name, comparison[key]["sha256"])
        require(Path(comparison[key]["path"]).name == name, "Logit file association")
        require(len(data) == 248320 * 4 == comparison[key]["float32_values"] * 4, "Full logit count")
        require(all(math.isfinite(v[0]) for v in struct.iter_unpack("<f", data)), "Non-finite full logits")
        arrays.append(data)
    require(hashlib.sha256(arrays[0]).hexdigest() == canaries[1]["first_step_logits_sha256"]
            and hashlib.sha256(arrays[1]).hexdigest() == canaries[3]["first_step_logits_sha256"], "Logit row hash")
    equal = arrays[0] == arrays[1]
    outputs_equal = canaries[1]["stop_reason"] == canaries[3]["stop_reason"] == "end_of_generation" and (
        canaries[1]["generated_token_ids"] == canaries[3]["generated_token_ids"]
        and canaries[1]["raw_output_hex"] == canaries[3]["raw_output_hex"])
    middle = canaries[2]
    completed_b = middle["stop_reason"] == "end_of_generation" and "error" not in middle and (
        middle["image_chunks"] == 1 and middle["actual_image_tokens"] > 0
        and middle["first_step_logits_count"] == 248320 and middle["final_prefill_n_past"] > prefix["prefix_n_past"])
    distinct = middle["input_sha256"] != canaries[1]["input_sha256"]
    native_cache = equal and outputs_equal and completed_b and distinct and comparison["immutable_prefix_snapshot_unchanged"]
    require(comparison["first_step_logits_bit_identical"] == equal
            and comparison["all_generated_tokens_and_stop_identical"] == outputs_equal
            and comparison["intervening_different_image_completed"] == completed_b
            and comparison["synthetic_input_hashes_distinct"] == distinct
            and comparison["full_state_restore_equivalence_pass"] == native_cache, "Cache comparison flags")
    cache = native_cache and middle["first_step_logits_sha256"] != canaries[1]["first_step_logits_sha256"]
    sanity = all(value == "OTHER" for value in parsed)
    budget = all(r.get("image_chunks") == 1 and r.get("actual_image_tokens") == TOKENS[cap] for r in canaries)
    timing = all(r["model_pipeline_ms"] < 1600 for r in canaries[2:])
    gate = cache and sanity and budget and timing
    for key, value in (("cache_equivalence_passed", cache), ("synthetic_OTHER_EOG_passed", sanity),
                       ("synthetic_image_budget_passed", budget), ("cached_1600ms_passed", timing),
                       ("canary_gate_passed", gate)):
        require(recorded[key] == value, f"Independent gate mismatch {key}")
    require(not execution["timed_out"], "Process timeout retained for separate incomplete audit")
    if mode == "calibration":
        require(not any(r["type"] == "prediction" for r in records), "Calibration read gameplay")
        require(len(records) == 8, "Extra calibration records")
        require(records[-1]["type"] == ("complete" if gate else "pilot_blocked"), "Calibration terminal record")
        require(execution["exit_code"] == (0 if gate else 2), "Calibration process exit")
    result = {"cap": cap, "mode": mode, "raw_sha256": raw_sha, "cache_equivalence_passed": cache,
              "synthetic_OTHER_EOG_passed": sanity, "image_budget_passed": budget,
              "cached_1600ms_passed": timing, "canary_gate_passed": gate,
              "non_warmup_cached_ms": [r["model_pipeline_ms"] for r in canaries[2:]],
              "actual_tokens": [r["actual_image_tokens"] for r in canaries],
              "outputs": [r["raw_output"] for r in canaries],
              "cold_model_load_ms": metadata.get("model_load_ms"),
              "prefix_prepare_ms": prefix.get("prefix_prepare_ms"),
              "execution_exit_code": execution["exit_code"], "audit_sha256": sha(directory / "audit.json")}
    return result, records, prefix


def event(label):
    return {"MAP": "Menu", "MENU": "Menu", "PLANNING": "Planning"}.get(label, "Abstain")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("report_root", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    root = args.report_root
    protocol = load(root / "protocol.json", PROTOCOL_SHA)
    require(protocol["predeclared_caps"] == list(CAPS), "Predeclared caps")
    verified = {}
    for item in protocol["inputs"]:
        data = blob(root / item["file"], item["sha256"])
        require(len(data) == item["bytes"], "Source byte count")
        verified[item["file"]] = item["sha256"]
    before = load(root / "before.json")
    require(before["source_commit"] == COMMIT and before["workflow_run"] == RUN, "Run provenance")
    frozen = load(root / "experiment-execution-freeze.json")
    require(frozen["source_commit"] == COMMIT and frozen["protocol_sha256"] == PROTOCOL_SHA, "Execution freeze")
    binary_sha = frozen["executable_sha256"]
    for field, name in (("cmake_cache_sha256", "CMakeCache.txt"), ("compile_commands_sha256", "compile_commands.json"),
                        ("capture_inputs_sha256", "capture-inputs.json")):
        require(frozen[field] == sha(root / name), "Execution dependency hash")
    caps = [stage(root, root / "calibration" / f"cap-{cap}", cap, protocol, binary_sha, "calibration")[0]
            for cap in CAPS]
    passing = [row["cap"] for row in caps if row["canary_gate_passed"]]
    selected = max(passing) if passing else None
    selection = load(root / "selection.json")
    require(selection["selected_cap"] == selected and selection["gameplay_outputs_read"] == 0
            and selection["pilot_directory_existed_at_selection"] is False, "Selection independence")
    require(selection["executable_sha256"] == binary_sha and selection["protocol_sha256"] == PROTOCOL_SHA, "Selection pin")
    require([row["cap"] for row in selection["evidence"]] == list(CAPS), "Failed-cap retention")
    for calculated, evidence in zip(caps, selection["evidence"]):
        require(calculated["raw_sha256"] == evidence["raw_sha256"]
                and calculated["audit_sha256"] == evidence["audit_sha256"]
                and calculated["canary_gate_passed"] == evidence["canary_gate_passed"], "Selection evidence hash")
    result = {"version": "0.20.1", "author": "Haytam Elbouhmidi, Mechanical Engineer",
              "reviewed_at_utc": datetime.now(timezone.utc).isoformat(), "source_commit": COMMIT,
              "workflow_run": RUN, "protocol_sha256": PROTOCOL_SHA, "binary_sha256": binary_sha,
              "audit_script_sha256": sha(Path(__file__)), "verified_source_files": verified,
              "calibration": caps, "selected_cap": selected, "selection_sha256": sha(root / "selection.json"),
              "scope": "Completed native research evidence only. Synthetic model timing excludes physical capture and prior OCR. Pilot fixture timing excludes preceding OCR and Reader delivery. No production acceptance or independent-game claim.",
              "pilot": None}
    outcome = load(root / "outcome.json")
    require(outcome["selection_sha256"] == result["selection_sha256"], "Outcome selection changed")
    if selected is None:
        require(not (root / "pilot").exists() and outcome["gameplay_predictions"] == 0, "Unexpected unselected pilot")
    else:
        pilot = root / "pilot"
        require(sha(root / "selected-candidate.json") == selection["selected_candidate_config_sha256"]
                == sha(pilot / "candidate-relocated.json"), "Selected pilot configuration")
        require(load(pilot / "stage-freeze.json")["selection_sha256"] == result["selection_sha256"], "Pilot before selection")
        summary, records, prefix = stage(root, pilot, selected, protocol, binary_sha, "pilot")
        predictions = [row for row in records if row["type"] == "prediction"]
        manifest = load(root / "pilot-manifest.json")["samples"]
        capture = load(root / "capture-inputs.json")["samples"]
        reference = load(root / "capture-reference.json")["samples"]
        sources = load(root / "sources.json")["samples"]
        require(len(manifest) == len(capture) == len(reference) == len(sources) == 54, "Fixed pilot denominator")
        if not summary["canary_gate_passed"]:
            require(not predictions and records[-1]["type"] == "pilot_blocked", "Failed recheck ran original images")
            summary.update({"status": "blocked", "observed_predictions": 0, "unexecuted_predictions": 54})
        else:
            require(len(predictions) == 54 and records[-1]["type"] == "complete"
                    and records[-1]["rows"] == 54 and summary["execution_exit_code"] == 0, "Incomplete pilot")
            score = load(pilot / "score.json")
            require(score["raw_sha256"] == summary["raw_sha256"], "Score raw hash")
            rows = []
            keys = ("source_sha256", "source_shape", "capture_shape", "capture_rgb_sha256", "viewport",
                    "input_shape", "input_bytes", "input_layout", "input_sha256")
            for i, row in enumerate(predictions):
                expected = manifest[i]
                require(row["index"] == expected["index"] == capture[i]["index"] == reference[i]["index"]
                        == sources[i]["index"] == i, "Pilot row order")
                require(expected["sha256"] == capture[i]["source_sha256"] == sources[i]["sha256"], "Original hash")
                require(all(capture[i][k] == reference[i][k] for k in keys), "Capture bytes or geometry")
                require(row["input_sha256"] == capture[i]["input_sha256"] and row["input_shape"] == capture[i]["input_shape"]
                        and row["capture_and_matte_ms"] == capture[i]["capture_and_matte_ms"]
                        and row["prefix_cache_used"] is True, "Native input association")
                label, eligible = observation(row, prefix, selected)
                comparison = score["comparisons"][i]
                require(comparison["id"] == expected["id"] and comparison["source_sha256"] == expected["sha256"]
                        and comparison["expected"] == expected["expected_pilot_label"]
                        and comparison["diagnostic_label"] == label, "Scorer association")
                rows.append({"index": i, "id": expected["id"], "source_sha256": expected["sha256"],
                             "expected": expected["expected_pilot_label"], "label": label, "eligible": eligible,
                             "total_ms": row["summed_fixture_capture_and_model_ms"], "raw_output": row["raw_output"],
                             "stop_reason": row["stop_reason"], "actual_image_tokens": row["actual_image_tokens"]})
            positives = [row for row in rows if row["expected"] != "OTHER"]
            controls = [row for row in rows if row["expected"] == "OTHER"]
            require(len(positives) == 19 and len(controls) == 35, "Fixed target/control denominator")
            diagnostic = sum(event(row["label"]) == event(row["expected"]) for row in positives)
            timely = sum(row["eligible"] and event(row["label"]) == event(row["expected"]) for row in positives)
            false = sum(row["label"] in {"MAP", "MENU", "PLANNING"} for row in controls)
            original = sum(row["index"] < 12 and row["eligible"] and event(row["label"]) == event(row["expected"])
                           for row in positives)
            exact = {label: sum(row["expected"] == row["label"] == label and row["eligible"] for row in positives)
                     for label in ("MAP", "MENU", "PLANNING")}
            require(score["all54"]["positive_event_correct"] == diagnostic
                    and score["all54"]["positive_event_correct_within_timing_budget"] == timely
                    and score["all54"]["false_positive_controls"] == false
                    and score["original12"]["positive_event_correct_within_timing_budget"] == original, "Score count mismatch")
            advancement = false == 0 and timely >= 16 and original == 7 and all(n >= 5 for n in exact.values())
            require(outcome["pilot_advancement_passed"] == advancement, "Pilot advancement rule")
            summary.update({"status": "complete", "observed_predictions": 54, "unexecuted_predictions": 0,
                            "diagnostic_correct_targets": diagnostic, "timely_correct_targets": timely,
                            "false_controls": false, "original7_timely_correct": original, "class_timely_exact": exact,
                            "output_distribution": dict(Counter(row["label"] or "INVALID" for row in rows)),
                            "advancement_passed": advancement, "rows": rows})
        result["pilot"] = summary
    result["independent_audit_passed"] = True
    result["outcome_sha256"] = sha(root / "outcome.json")
    with args.output.open("x", encoding="utf-8") as target:
        json.dump(result, target, indent=2, allow_nan=False)
        target.write("\n")
    print(json.dumps({"output": str(args.output), "sha256": sha(args.output), "selected_cap": selected,
                      "pilot_status": result["pilot"]["status"] if result["pilot"] else None}))


if __name__ == "__main__":
    main()
