#!/usr/bin/env python3
"""Bardwidth 0.20.1 native resolution evidence audit, revision 1.

Author: Haytam Elbouhmidi, Mechanical Engineer
This program reads completed evidence only and never runs a model.
"""

import argparse
import hashlib
import json
import math
from pathlib import Path
import struct


CAPS = (64, 96, 128)
EXPECTED_TOKENS = {64: 60, 96: 91, 128: 120}
LABELS = {"MAP", "MENU", "PLANNING", "OTHER"}
STEPS = ("cached_warmup_a", "uncached_a_reference", "cached_b_intervening_image", "cached_a_after_b")
HEADER = ["metadata", "prefix_preparation", "canary", "canary", "canary", "canary", "canary_equivalence"]


def digest(data):
    return hashlib.sha256(data).hexdigest()


def bounded_bytes(path, maximum=4 * 1024 * 1024):
    if path.stat().st_size > maximum:
        raise ValueError(f"Evidence file exceeds its bound: {path.name}")
    return path.read_bytes()


def reject_constant(value):
    raise ValueError(f"Non-finite JSON value: {value}")


def read_json(path):
    return json.loads(bounded_bytes(path), parse_constant=reject_constant)


def require(condition, message):
    if not condition:
        raise ValueError(message)


def write_new(path, value):
    with path.open("x", encoding="utf-8") as target:
        json.dump(value, target, indent=2, allow_nan=False)
        target.write("\n")


def verified_inputs(root):
    protocol_bytes = bounded_bytes(root / "protocol.json")
    protocol = json.loads(protocol_bytes, parse_constant=reject_constant)
    require(protocol["predeclared_caps"] == list(CAPS), "Predeclared cap order changed")
    verified = {}
    for entry in protocol["inputs"]:
        path = root / entry["file"]
        data = bounded_bytes(path)
        require(len(data) == entry["bytes"] and digest(data) == entry["sha256"],
                f"Frozen source changed: {entry['file']}")
        verified[entry["file"]] = entry["sha256"]
    return protocol, digest(protocol_bytes), verified


def audit_observation(row, prefix, cap, synthetic, expected_input=None):
    require(row["type"] == ("canary" if synthetic else "prediction"), "Wrong observation type")
    for key, value in row.items():
        if key.endswith("_ms"):
            require(isinstance(value, (int, float)) and not isinstance(value, bool)
                    and math.isfinite(value) and value >= 0, f"Invalid timing: {key}")
    tokens = row["selected_tokens"]
    require(isinstance(tokens, list) and len(tokens) <= 8, "Generated-token limit changed")
    require([token["id"] for token in tokens] == row["generated_token_ids"], "Token IDs disagree")
    require(all(type(token["id"]) is int and 0 <= token["id"] < 248320 for token in tokens),
            "Token ID outside the pinned vocabulary")
    require(all(not token["end_of_generation"] for token in tokens[:-1]), "EOG before the final token")
    for token in tokens:
        require(type(token["end_of_generation"]) is bool, "Invalid EOG flag")
        require(all(math.isfinite(token[key]) for key in ("raw_logit", "raw_log_probability")),
                "Non-finite selected-token score")
        data = bytes.fromhex(token["piece_hex"])
        try:
            literal = data.decode("utf-8")
        except UnicodeDecodeError:
            pass
        else:
            require(literal == token["piece"], "Token display disagrees with its literal bytes")
    raw = b"".join(bytes.fromhex(token["piece_hex"]) for token in tokens if not token["end_of_generation"])
    require(raw == bytes.fromhex(row["raw_output_hex"]), "Raw output does not match selected tokens")
    try:
        text = raw.decode("utf-8")
    except UnicodeDecodeError:
        require(row["diagnostic_label"] is None, "Invalid UTF-8 became an accepted label")
    else:
        require(text == row["raw_output"], "Raw output display disagrees with literal bytes")
    stop = row["stop_reason"]
    require(stop in {"end_of_generation", "max_tokens", "timeout", "error"}, "Unknown stop reason")
    if stop == "end_of_generation":
        require(tokens and tokens[-1]["end_of_generation"], "End-of-generation record lacks EOG")
    elif stop == "max_tokens":
        require(len(tokens) == 8 and not tokens[-1]["end_of_generation"], "Invalid token-limit stop")
    trimmed = raw.strip(b" \t\r\n")
    literal_label = trimmed.decode("ascii") if trimmed.isascii() else None
    parsed = literal_label if stop == "end_of_generation" and literal_label in LABELS else None
    require(row["diagnostic_label"] == parsed, "Native strict parser disagrees with literal output")
    if parsed is not None:
        require("error" not in row, "Error record became a label")
        require(row["image_chunks"] == 1 and 0 < row["actual_image_tokens"] <= cap,
                "Accepted output exceeds the image contract")
        require(row["actual_image_tokens"] + row["text_tokens"] + 8 <= 1024,
                "Accepted output exceeds context capacity")
        require(row["prefix_n_past"] == prefix["prefix_n_past"], "Prefix token count changed")
        require(row["prefix_memory_pos_max"] == prefix["prefix_memory_pos_max"], "Prefix position changed")
        require(row["final_prefill_n_past"] > row["prefix_n_past"], "Fresh image was not evaluated")
        require(row["first_step_logits_count"] == 248320, "Fresh logits have the wrong vocabulary size")
        require(row["trailing_text_tokens"] > 0, "Fresh image lacks trailing template text")
        expected_text = row["trailing_text_tokens"] if row["prefix_cache_used"] else row["text_tokens"]
        require(row["evaluated_text_tokens"] == expected_text, "Text-token association changed")
    for key in ("constant_prefix_prefill_ms", "image_embedding_prefill_ms", "trailing_text_prefill_ms"):
        require(key in row, "Missing timing component")
    require(math.isclose(row["language_prefill_ms"], sum(row[key] for key in (
        "constant_prefix_prefill_ms", "image_embedding_prefill_ms", "trailing_text_prefill_ms",
    )), abs_tol=1e-6), "Prefill timing components do not sum")
    require(row["prefix_restore_ms"] <= row["native_preprocessing_and_input_ms"],
            "Prefix restoration falls outside preprocessing")
    require(row["log_probability_diagnostic_ms_included_in_generation"] <= row["generation_ms"],
            "Diagnostic token-score work falls outside generation")
    measured_sum = sum(row[key] for key in (
        "native_preprocessing_and_input_ms", "vision_encoder_ms", "language_prefill_ms", "generation_ms",
    ))
    require(measured_sum <= row["model_pipeline_ms"] + 1e-6, "Component timings exceed total time")
    total = row["capture_and_matte_ms"] + row["model_pipeline_ms"]
    require(math.isclose(total, row["summed_fixture_capture_and_model_ms"], abs_tol=1e-6),
            "Capture and model timings do not sum")
    eligible = parsed is not None and total < 2400.0
    require(row["strict_reader_time_eligible"] is eligible, "Strict freshness eligibility changed")
    require(row["strict_reader_label"] == (parsed if eligible else None), "Freshness label changed")
    if expected_input is not None:
        require(row["input_shape"] == expected_input["input_shape"], "Input shape association changed")
        require(row["input_sha256"] == expected_input["input_sha256"], "Input byte association changed")
        require(row["capture_and_matte_ms"] == expected_input["capture_and_matte_ms"],
                "Fresh capture timing association changed")
    if synthetic:
        require(row["input_shape"] == [1280, 720, 3] and row["capture_and_matte_ms"] == 0,
                "Synthetic input geometry changed")
        if parsed is not None:
            require(row["actual_image_tokens"] == EXPECTED_TOKENS[cap], "Synthetic resize budget changed")
    return parsed


def cache_proof(stage, observations, comparison, prefix):
    arrays = []
    for key, suffix in (("uncached_logits", ".uncached-a.f32"), ("cached_logits", ".cached-a.f32")):
        if key not in comparison:
            arrays.append(None)
            continue
        expected = stage / ("result.jsonl" + suffix)
        require(Path(comparison[key]["path"]) == expected, "Unexpected logit artifact path")
        data = bounded_bytes(expected, 248320 * 4)
        require(len(data) == comparison[key]["float32_values"] * 4 == 248320 * 4,
                "Incomplete full-logit array")
        require(digest(data) == comparison[key]["sha256"], "Logit artifact checksum mismatch")
        require(all(math.isfinite(value) for (value,) in struct.iter_unpack("<f", data)),
                "Non-finite first-step logit")
        arrays.append(data)
    uncached, cached = observations[1], observations[3]
    for array, row in zip(arrays, (uncached, cached)):
        if array is not None:
            require(digest(array) == row["first_step_logits_sha256"], "Logit row and artifact disagree")
    equal = arrays[0] is not None and arrays[0] == arrays[1]
    outputs_equal = uncached["stop_reason"] == cached["stop_reason"] == "end_of_generation" and (
        uncached["generated_token_ids"] == cached["generated_token_ids"]
        and uncached["raw_output_hex"] == cached["raw_output_hex"]
    )
    intervening = observations[2]
    completed_b = intervening["stop_reason"] == "end_of_generation" and "error" not in intervening and (
        intervening.get("image_chunks") == 1 and intervening.get("actual_image_tokens", 0) > 0
        and bool(intervening.get("first_step_logits_sha256"))
        and intervening.get("first_step_logits_count", 0) > 0
        and intervening.get("final_prefill_n_past", 0) > prefix["prefix_n_past"]
    )
    distinct_inputs = observations[2]["input_sha256"] != observations[1]["input_sha256"]
    require(comparison["first_step_logits_bit_identical"] is equal, "Native logit comparison disagrees")
    require(comparison["all_generated_tokens_and_stop_identical"] is outputs_equal,
            "Native output comparison disagrees")
    require(comparison["intervening_different_image_completed"] is completed_b,
            "Intervening-image completion disagrees")
    require(comparison["synthetic_input_hashes_distinct"] is distinct_inputs, "Synthetic hash comparison disagrees")
    unchanged = comparison["immutable_prefix_snapshot_unchanged"]
    require(type(unchanged) is bool, "Invalid prefix snapshot evidence")
    native_equivalent = equal and outputs_equal and unchanged and completed_b and distinct_inputs
    require(comparison["full_state_restore_equivalence_pass"] is native_equivalent,
            "Native complete cache-equivalence flag disagrees")
    if equal:
        require(comparison["first_step_logits_max_absolute_difference"] == 0
                and comparison["first_step_logits_rmse"] == 0, "Equal logits have nonzero difference")
    distinct_logits = bool(intervening.get("first_step_logits_sha256")) and (
        intervening.get("first_step_logits_sha256") != uncached.get("first_step_logits_sha256")
    )
    return native_equivalent, native_equivalent and distinct_logits


def audit(root, stage, cap, mode):
    require(cap in CAPS and mode in {"calibration", "pilot"}, "Unsupported stage")
    protocol, protocol_sha, verified = verified_inputs(root)
    execution = read_json(stage / "execution.json")
    freeze = read_json(stage / "stage-freeze.json")
    require(freeze["cap"] == cap and freeze["mode"] == mode, "Stage freeze association changed")
    require(freeze["protocol_sha256"] == protocol_sha, "Stage protocol changed after freezing")
    original = read_json(root / "candidate-original.json")
    config_bytes = bounded_bytes(stage / "candidate-relocated.json")
    config = json.loads(config_bytes)
    expected_mode = "synthetic_calibration" if mode == "calibration" else "selected_native_pilot"
    allowed = {"model_path", "projector_path", "experiment_mode", "candidate_id", "image_max_tokens", "hard_image_token_cap"}
    require(set(config) == set(original), "Candidate schema changed")
    require(all(config[key] == value for key, value in original.items() if key not in allowed),
            "An inference setting outside the approved cap changed")
    require(config["image_max_tokens"] == config["hard_image_token_cap"] == cap, "Candidate cap changed")
    require(config["image_min_tokens"] == 32 and config["threads"] == 2 and config["context_tokens"] == 1024,
            "Fixed candidate settings changed")
    require(config["experiment_mode"] == expected_mode, "Candidate mode changed")
    require(config["candidate_id"] == f"qwen35-08b-q4_0-q8-projector-resolution-cap{cap}",
            "Unexpected candidate identity")
    require(freeze["candidate_config_sha256"] == digest(config_bytes), "Candidate changed after stage freeze")
    if mode == "pilot":
        selection_bytes = bounded_bytes(root / "selection.json")
        selection = json.loads(selection_bytes)
        require(selection["selected_cap"] == cap and selection["status"] == "selected", "Pilot selection changed")
        require(freeze["selection_sha256"] == digest(selection_bytes), "Selection changed after pilot freeze")
        require(selection["selected_candidate_config_sha256"] == digest(config_bytes),
                "Pilot configuration differs from the immutable selection")
        require(selection["executable_sha256"] == freeze["executable_sha256"],
                "Pilot executable differs from the immutable selection")
    raw_path = stage / "result.jsonl"
    raw = bounded_bytes(raw_path) if raw_path.exists() else b""
    raw_sha = digest(raw) if raw_path.exists() else None
    require(execution.get("raw_sha256") == raw_sha, "Execution record has a different raw output hash")
    records = []
    truncated = False
    for index, line in enumerate(raw.splitlines()):
        try:
            records.append(json.loads(line, parse_constant=reject_constant))
        except (ValueError, UnicodeDecodeError):
            require(index == len(raw.splitlines()) - 1 and not raw.endswith(b"\n"),
                    "Malformed complete native record")
            truncated = True
    types = [row.get("type") for row in records]
    if mode == "calibration":
        require("prediction" not in types, "Calibration emitted a gameplay prediction")
    leading = types[:len(HEADER)]
    require(leading == HEADER[:len(leading)], "Native record order changed")
    result = {
        "version": "0.20.1", "author": "Haytam Elbouhmidi, Mechanical Engineer",
        "audit_script_sha256": digest(Path(__file__).read_bytes()), "verified_inputs": verified,
        "protocol_sha256": protocol_sha, "cap": cap, "mode": mode,
        "candidate_config_sha256": digest(config_bytes), "stage_freeze_sha256": digest(bounded_bytes(stage / "stage-freeze.json")),
        "execution_sha256": digest(bounded_bytes(stage / "execution.json")), "raw_sha256": raw_sha,
        "status": "incomplete", "integrity_passed": True, "canary_gate_passed": False,
        "pilot_advancement_passed": False, "truncated_final_record": truncated,
        "process_exit_code": execution["exit_code"], "process_timed_out": execution["timed_out"],
        "observed_canaries": sum(row.get("type") == "canary" for row in records),
        "observed_predictions": sum(row.get("type") == "prediction" for row in records),
        "scope": "Evidence-only audit. Calibration reads only synthetic observations. Pilot evidence is read only after an immutable selection exists.",
    }
    if records:
        metadata = records[0]
        require(metadata["candidate"] == config and metadata["candidate_config_sha256"] == digest(config_bytes),
                "Native candidate metadata disagrees")
        require(metadata["runtime_revision"] == protocol["runtime_revision"], "Native runtime revision changed")
        require(metadata["chat_template_sha256"] == config["chat_template_sha256"], "Template changed")
        require(metadata["prompt_sha256"] == protocol["prompt_sha256"], "Prompt changed")
        require(metadata["rendered_prompt_sha256"] == digest(metadata["rendered_prompt"].encode())
                == protocol["rendered_prompt_sha256"], "Native rendered prompt changed")
        require(metadata["capture_inputs_sha256"] == digest(bounded_bytes(root / "capture-inputs.json")),
                "Capture metadata changed")
        require(metadata["reported_decoder_threads"] == metadata["reported_batch_threads"] == 2,
                "Native thread count changed")
    if len(records) > 1:
        prefix = records[1]
        require(prefix["prefix_text_tokens"] == len(prefix["prefix_token_ids"]) == prefix["prefix_n_past"],
                "Invalid prefix token count")
        require(prefix["prefix_token_ids"] == protocol["prefix_token_ids"], "Constant prefix tokens changed")
        require(prefix["prefix_memory_pos_max"] == prefix["prefix_n_past"] - 1, "Invalid prefix positions")
        require(0 < prefix["serialized_state_bytes"] <= 256 * 1024 * 1024, "Invalid prefix state size")
        observations = records[2:min(6, len(records))]
        for index, row in enumerate(observations):
            require(row["canary_step"] == STEPS[index], "Synthetic order changed")
            require(row["prefix_cache_used"] is (index != 1), "Synthetic cache mode changed")
            expected_hash = protocol["synthetic_input_sha256"]["b" if index == 2 else "a"]
            require(row["input_sha256"] == expected_hash, "Frozen synthetic pixels changed")
            audit_observation(row, prefix, cap, True)
        result["observations"] = [{key: row.get(key) for key in (
            "canary_step", "input_sha256", "actual_image_tokens", "raw_output", "stop_reason",
            "model_pipeline_ms", "strict_reader_time_eligible", "error",
        )} for row in observations]
    if len(records) >= len(HEADER):
        observations = records[2:6]
        comparison = records[6]
        native_equivalent, audited_equivalent = cache_proof(stage, observations, comparison, prefix)
        sanity = all(row["diagnostic_label"] == "OTHER" and row["stop_reason"] == "end_of_generation"
                     and "error" not in row for row in observations)
        timing = all(row["model_pipeline_ms"] < 1600.0 for row in observations[2:])
        budget = all(row.get("image_chunks") == 1 and row.get("actual_image_tokens") == EXPECTED_TOKENS[cap]
                     for row in observations)
        native_pass = audited_equivalent and sanity and timing and budget
        gate_pass = native_pass
        result.update({"cache_equivalence_passed": audited_equivalent, "synthetic_OTHER_EOG_passed": sanity,
                       "cached_1600ms_passed": timing, "synthetic_image_budget_passed": budget,
                       "canary_gate_passed": gate_pass,
                       "non_warmup_cached_ms": [row["model_pipeline_ms"] for row in observations[2:]]})
        tail = records[len(HEADER):]
        if not native_pass:
            require(not any(row["type"] == "prediction" for row in tail), "Failed canary was followed by gameplay")
            if tail:
                require(len(tail) == 1 and tail[0]["type"] == "pilot_blocked", "Invalid failed-canary ending")
                require(execution["exit_code"] == 2 and not execution["timed_out"], "Blocked stage exit disagrees")
                result["status"] = "blocked"
        elif mode == "calibration":
            if tail:
                require(len(tail) == 1 and tail[0]["type"] == "complete", "Calibration emitted extra records")
                require(tail[0]["mode"] == "synthetic_calibration" and tail[0]["rows"] == 0
                        and tail[0]["synthetic_observations"] == 4, "Calibration completion changed")
                require(execution["exit_code"] == 0 and not execution["timed_out"], "Calibration exit disagrees")
                result["status"] = "complete"
        else:
            audit_pilot(root, stage, cap, records, prefix, freeze, result)
    if truncated or result["status"] == "incomplete":
        result["canary_gate_passed"] = False
    if mode == "pilot" and "row_status" not in result:
        manifest = read_json(root / "pilot-manifest.json")
        result["row_status"] = [{"index": row["index"], "id": row["id"], "status": "unexecuted"}
                                for row in manifest["samples"]]
    return result


def audit_pilot(root, stage, cap, records, prefix, freeze, result):
    selection_bytes = bounded_bytes(root / "selection.json")
    selection = json.loads(selection_bytes)
    require(selection["selected_cap"] == cap and selection["status"] == "selected", "Pilot selection changed")
    require(freeze["selection_sha256"] == digest(selection_bytes), "Selection changed after pilot freeze")
    require(selection["selected_candidate_config_sha256"] == result["candidate_config_sha256"],
            "Pilot configuration differs from the selected configuration")
    require(selection["executable_sha256"] == freeze["executable_sha256"], "Pilot executable changed after selection")
    capture = read_json(root / "capture-inputs.json")
    reference = read_json(root / "capture-reference.json")
    manifest = read_json(root / "pilot-manifest.json")
    remote = read_json(root / "sources.json")
    require(len(capture["samples"]) == len(reference["samples"]) == len(manifest["samples"]) == len(remote["samples"]) == 54,
            "Frozen pilot row count changed")
    tail = records[len(HEADER):]
    complete = tail[-1] if tail and tail[-1]["type"] == "complete" else None
    predictions = tail[:-1] if complete else tail
    require(len(predictions) <= 54 and all(row["type"] == "prediction" for row in predictions),
            "Unexpected pilot record or too many predictions")
    keys = ("index", "source_sha256", "source_shape", "capture_shape", "capture_rgb_sha256",
            "viewport", "input_shape", "input_bytes", "input_layout", "input_sha256")
    status = []
    for index, sample in enumerate(manifest["samples"]):
        captured, original, source = capture["samples"][index], reference["samples"][index], remote["samples"][index]
        require(sample["index"] == captured["index"] == original["index"] == source["index"] == index,
                "Frozen pilot order changed")
        require(captured["source_sha256"] == sample["sha256"] == source["sha256"], "Original image association changed")
        require(all(captured[key] == original[key] for key in keys), "Frozen capture bytes or geometry changed")
        if index < len(predictions):
            row = predictions[index]
            require(row["index"] == index and row["prefix_cache_used"] is True, "Pilot row or cache association changed")
            label = audit_observation(row, prefix, cap, False, captured)
            status.append({"index": index, "id": sample["id"], "status": "observed",
                           "stop_reason": row["stop_reason"], "diagnostic_label": label})
        else:
            status.append({"index": index, "id": sample["id"], "status": "unexecuted"})
    result["row_status"] = status
    if complete is None:
        return
    require(len(predictions) == complete["rows"] == 54 and complete["mode"] == "selected_native_pilot",
            "Incomplete pilot claimed completion")
    require(result["process_exit_code"] == 0 and not result["process_timed_out"], "Pilot completion exit disagrees")
    score = read_json(stage / "score.json")
    require(score["raw_sha256"] == result["raw_sha256"], "Score raw checksum mismatch")
    require(score["manifest_sha256"] == digest(bounded_bytes(root / "pilot-manifest.json")), "Score manifest mismatch")
    require(len(score["comparisons"]) == 54, "Score omitted pilot rows")
    exact = {label: 0 for label in ("MAP", "MENU", "PLANNING")}
    false_controls = correct_positives = original_positives = 0
    for index, (sample, row, comparison) in enumerate(zip(manifest["samples"], predictions, score["comparisons"])):
        expected = sample["expected_pilot_label"]
        label = row["diagnostic_label"]
        require(comparison["index"] == index and comparison["id"] == sample["id"]
                and comparison["source_sha256"] == sample["sha256"] and comparison["expected"] == expected,
                "Score identity or label changed")
        require(comparison["diagnostic_label"] == label
                and comparison["strict_reader_time_eligible"] == row["strict_reader_time_eligible"],
                "Score output association changed")
        event = lambda value: {"MAP": "Menu", "MENU": "Menu", "PLANNING": "Planning"}.get(value, "Abstain")
        live = row["strict_reader_time_eligible"]
        if expected == "OTHER":
            false_controls += label in {"MAP", "MENU", "PLANNING"}
        elif live and event(label) == event(expected):
            correct_positives += 1
            original_positives += index < 12
        if live and expected == label and expected in exact:
            exact[expected] += 1
    require(score["all54"]["rows"] == 54 and score["all54"]["positive_count"] == 19
            and score["all54"]["control_count"] == 35, "Score denominators changed")
    require(score["all54"]["false_positive_controls"] == false_controls
            and score["all54"]["positive_event_correct_within_timing_budget"] == correct_positives
            and score["original12"]["positive_event_correct_within_timing_budget"] == original_positives,
            "Independent gate count disagrees with scorer")
    result.update({"status": "complete", "pilot_score": score["all54"], "original12": score["original12"],
                   "class_correct_within_budget": exact, "source_and_capture_hash_matches": 54,
                   "pilot_advancement_passed": result["canary_gate_passed"] and false_controls == 0
                   and correct_positives >= 16 and original_positives == 7 and all(value >= 5 for value in exact.values()),
                   "production_integration_authorized": False})


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", type=Path, required=True)
    parser.add_argument("--stage", type=Path, required=True)
    parser.add_argument("--cap", type=int, choices=CAPS, required=True)
    parser.add_argument("--mode", choices=("calibration", "pilot"), required=True)
    args = parser.parse_args()
    root, stage = args.root.resolve(), args.stage.resolve()
    require(stage.is_relative_to(root), "Stage must be inside its report root")
    try:
        result = audit(root, stage, args.cap, args.mode)
    except Exception as error:
        result = {"version": "0.20.1", "author": "Haytam Elbouhmidi, Mechanical Engineer",
                  "cap": args.cap, "mode": args.mode, "status": "integrity_error",
                  "integrity_passed": False, "canary_gate_passed": False,
                  "pilot_advancement_passed": False, "error": str(error)}
    write_new(stage / "audit.json", result)
    print(json.dumps({key: result[key] for key in ("cap", "mode", "status", "canary_gate_passed", "pilot_advancement_passed")}))
    return 0 if result["integrity_passed"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
