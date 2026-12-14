#!/usr/bin/env python3
"""Bardwidth 0.20.0 | Independent native-CI pilot audit v1 by Haytam Elbouhmidi."""

import hashlib
import json
import math
from pathlib import Path
import statistics
import struct
import sys


ROOT = Path(sys.argv[1]).resolve()
OUTPUT = ROOT / "audit.json"
PROTOCOL = json.loads((ROOT / "protocol.json").read_text())
PINS = {entry["file"]: entry["sha256"] for entry in PROTOCOL["inputs"]}


def digest(value):
    return hashlib.sha256(value).hexdigest()


def main():
    verified = {}
    for name, expected in PINS.items():
        raw = (ROOT / name).read_bytes()
        assert len(raw) <= 4 * 1024 * 1024
        assert digest(raw) == expected, name
        verified[name] = expected
    records = [json.loads(line) for line in (ROOT / "result.jsonl").read_bytes().splitlines()]
    assert [row["type"] for row in records] == [
        "metadata", "prefix_preparation", "canary", "canary", "canary", "canary",
        "canary_equivalence",
    ] + ["prediction"] * 54 + ["complete"]
    metadata, prefix = records[:2]
    observations = records[2:6]
    comparison, complete = records[6], records[-1]
    predictions = records[7:-1]
    config_bytes = (ROOT / "candidate-relocated.json").read_bytes()
    config = json.loads(config_bytes)
    original = json.loads((ROOT / "candidate-original.json").read_bytes())
    assert set(config) == set(original)
    assert all(config[key] == value for key, value in original.items() if key not in ("model_path", "projector_path", "experiment_mode"))
    assert config["experiment_mode"] == "frozen_native_pilot"
    assert metadata["candidate"] == config
    assert metadata["candidate_config_sha256"] == digest(config_bytes)
    assert metadata["capture_inputs_sha256"] == digest((ROOT / "capture-inputs.json").read_bytes())
    assert metadata["runtime_revision"] == "0f8f3d7b93ffb4db5b0ab5b159fe94b13d6593c9"
    assert metadata["chat_template_sha256"] == config["chat_template_sha256"]
    assert digest(metadata["rendered_prompt"].encode()) == metadata["rendered_prompt_sha256"]
    assert config["threads"] == metadata["reported_decoder_threads"] == metadata["reported_batch_threads"] == 2
    assert config["image_min_tokens"] == config["image_max_tokens"] == config["hard_image_token_cap"] == 32
    assert config["context_tokens"] == 1024
    assert prefix["prefix_text_tokens"] == len(prefix["prefix_token_ids"]) == prefix["prefix_n_past"]
    assert prefix["prefix_memory_pos_max"] == prefix["prefix_n_past"] - 1
    assert 0 < prefix["serialized_state_bytes"] <= 256 * 1024 * 1024
    expected_steps = [
        "cached_warmup_a", "uncached_a_reference", "cached_b_intervening_image", "cached_a_after_b",
    ]
    assert [row["canary_step"] for row in observations] == expected_steps
    audit_rows = []
    for index, row in enumerate(observations):
        cached = index != 1
        assert row["prefix_cache_used"] is cached
        assert row["input_shape"] == [1280, 720, 3]
        assert row["image_chunks"] == 1
        assert row["actual_image_tokens"] == 28
        assert row["actual_image_tokens"] + row["text_tokens"] + 8 <= 1024
        assert row["prefix_n_past"] == prefix["prefix_n_past"]
        assert row["prefix_memory_pos_max"] == prefix["prefix_memory_pos_max"]
        assert row["trailing_text_tokens"] > 0
        assert row["evaluated_text_tokens"] == (row["trailing_text_tokens"] if cached else row["text_tokens"])
        assert row["final_prefill_n_past"] > row["prefix_n_past"]
        assert row["first_step_logits_count"] == 248320
        tokens = row["selected_tokens"]
        assert 0 < len(tokens) <= 8
        assert [token["id"] for token in tokens] == row["generated_token_ids"]
        assert all(not token["end_of_generation"] for token in tokens[:-1])
        assert tokens[-1]["end_of_generation"] is True
        assert all(math.isfinite(token[key]) for token in tokens for key in ("raw_logit", "raw_log_probability"))
        raw_output = b"".join(bytes.fromhex(token["piece_hex"]) for token in tokens[:-1])
        assert raw_output == bytes.fromhex(row["raw_output_hex"]) == row["raw_output"].encode()
        label = row["raw_output"].strip(" \t\r\n")
        assert label in {"MAP", "MENU", "PLANNING", "OTHER"}
        assert row["stop_reason"] == "end_of_generation" and "error" not in row
        assert row["diagnostic_label"] == label == "OTHER"
        for key, value in row.items():
            if key.endswith("_ms"):
                assert math.isfinite(value) and value >= 0, (key, value)
        assert math.isclose(row["language_prefill_ms"], sum(row[key] for key in (
            "constant_prefix_prefill_ms", "image_embedding_prefill_ms", "trailing_text_prefill_ms",
        )), abs_tol=1e-6)
        assert row["prefix_restore_ms"] <= row["native_preprocessing_and_input_ms"]
        assert row["log_probability_diagnostic_ms_included_in_generation"] <= row["generation_ms"]
        component_sum = sum(row[key] for key in (
            "native_preprocessing_and_input_ms", "vision_encoder_ms", "language_prefill_ms", "generation_ms",
        ))
        assert component_sum <= row["model_pipeline_ms"] + 1e-6
        total = row["model_pipeline_ms"] + row["capture_and_matte_ms"]
        assert row["capture_and_matte_ms"] == 0
        assert math.isclose(total, row["summed_fixture_capture_and_model_ms"], abs_tol=1e-6)
        eligible = total < 2400.0
        assert row["strict_reader_time_eligible"] is eligible
        assert row["strict_reader_label"] == (label if eligible else None)
        audit_rows.append({key: row[key] for key in (
            "canary_step", "input_sha256", "actual_image_tokens", "text_tokens",
            "evaluated_text_tokens", "first_step_logits_sha256", "raw_output", "stop_reason",
            "strict_reader_time_eligible", "model_pipeline_ms", "prefix_restore_ms",
            "constant_prefix_prefill_ms", "image_embedding_prefill_ms", "trailing_text_prefill_ms",
            "vision_encoder_ms", "generation_ms", "process_cpu_ms",
        )})
    assert observations[0]["input_sha256"] == observations[1]["input_sha256"] == observations[3]["input_sha256"]
    assert observations[2]["input_sha256"] != observations[1]["input_sha256"]
    assert observations[2]["first_step_logits_sha256"] != observations[1]["first_step_logits_sha256"]
    arrays = []
    for key, suffix in (("uncached_logits", ".uncached-a.f32"), ("cached_logits", ".cached-a.f32")):
        expected_path = ROOT / ("result.jsonl" + suffix)
        assert Path(comparison[key]["path"]) == expected_path
        data = expected_path.read_bytes()
        assert len(data) == comparison[key]["float32_values"] * 4 == 248320 * 4
        assert digest(data) == comparison[key]["sha256"]
        assert all(math.isfinite(value) for (value,) in struct.iter_unpack("<f", data))
        arrays.append(data)
    assert arrays[0] == arrays[1]
    assert digest(arrays[0]) == observations[1]["first_step_logits_sha256"] == observations[3]["first_step_logits_sha256"]
    assert observations[1]["generated_token_ids"] == observations[3]["generated_token_ids"]
    assert observations[1]["raw_output_hex"] == observations[3]["raw_output_hex"]
    for key in (
        "first_step_logits_bit_identical", "all_generated_tokens_and_stop_identical",
        "immutable_prefix_snapshot_unchanged", "intervening_different_image_completed",
        "synthetic_input_hashes_distinct", "full_state_restore_equivalence_pass",
    ):
        assert comparison[key] is True
    assert comparison["first_step_logits_max_absolute_difference"] == comparison["first_step_logits_rmse"] == 0
    assert complete["mode"] == "frozen_native_pilot" and complete["rows"] == 54
    cached_times = [row["model_pipeline_ms"] for row in observations if row["prefix_cache_used"]]
    result = {
        "version": "0.20.0", "author": "Haytam Elbouhmidi, Mechanical Engineer",
        "audit_script_sha256": digest(Path(__file__).read_bytes()),
        "verified_inputs": verified, "audit_passed": True,
        "scope": "Four synthetic observations and54 frozen exposed pilot rows. This audit reads reports only, with no inference or model-weight reads.",
        "cache_equivalence": "All 248320 finite first-step float32 logits are byte-identical and generated tokens/EOG match after a successfully processed different image. Runtime source review establishes the snapshot contains only constant text memory.",
        "prefix_state_bytes": prefix["serialized_state_bytes"],
        "prefix_prepare_ms": prefix["prefix_prepare_ms"],
        "prefix_text_tokens": prefix["prefix_text_tokens"],
        "cached_model_ms": {"minimum": min(cached_times), "median": statistics.median(cached_times), "maximum": max(cached_times)},
        "strict_2400_ms_eligible": sum(row["strict_reader_time_eligible"] for row in observations),
        "synthetic_sanity": "Both distinct synthetic inputs return exact OTHER at native end-of-generation. This does not demonstrate gameplay accuracy.",
        "advancement_1600_ms": all(row["model_pipeline_ms"] < 1600 for row in observations[2:]),
        "non_warmup_cached_ms": [row["model_pipeline_ms"] for row in observations[2:]],
        "performance_result": ("Passed this native synthetic timing gate only." if all(row["model_pipeline_ms"] < 1600 for row in observations[2:]) else "Rejected by the unchanged 1600 ms advancement gate."),
        "raw_sha256": digest((ROOT / "result.jsonl").read_bytes()),
        "prior_local_failure_preserved": True,
        "gameplay_accuracy": "Reported separately below. These inputs are development-exposed.",
        "timing_accounting": "Prefix restoration is included in preprocessing. The three prefill subfields sum to language prefill. They are not additive to their parent fields.",
        "observations": audit_rows,
    }
    capture = json.loads((ROOT / "capture-inputs.json").read_text())
    reference = json.loads((ROOT / "capture-reference.json").read_text())
    source = json.loads((ROOT / "sources.json").read_text())
    manifest_bytes = (ROOT / "pilot-manifest.json").read_bytes()
    assert digest(manifest_bytes) == "7e1de8889ca9af294d8b994e4277075cd10007d6bf56ff79093b5d54bd5a6b83"
    manifest = json.loads(manifest_bytes)
    assert len(capture["samples"]) == len(reference["samples"]) == len(predictions) == 54
    capture_keys = ("index", "source_sha256", "source_shape", "capture_shape", "capture_rgb_sha256",
                    "viewport", "input_shape", "input_bytes", "input_layout", "input_sha256")
    for index, (row, captured, original, sample, remote) in enumerate(zip(
            predictions, capture["samples"], reference["samples"], manifest["samples"], source["samples"])):
        assert row["index"] == captured["index"] == original["index"] == sample["index"] == remote["index"] == index
        assert captured["source_sha256"] == sample["sha256"] == remote["sha256"]
        assert all(captured[key] == original[key] for key in capture_keys)
        assert row["input_sha256"] == captured["input_sha256"]
        assert row["input_shape"] == captured["input_shape"]
        assert row["capture_and_matte_ms"] == captured["capture_and_matte_ms"]
        assert row["prefix_cache_used"] is True
        tokens = row["selected_tokens"]
        assert len(tokens) <= 8
        assert [token["id"] for token in tokens] == row["generated_token_ids"]
        assert all(0 <= token["id"] < 248320 for token in tokens)
        assert all(not token["end_of_generation"] for token in tokens[:-1])
        assert all(math.isfinite(token[key]) for token in tokens
                   for key in ("raw_logit", "raw_log_probability"))
        for token in tokens:
            try:
                literal = bytes.fromhex(token["piece_hex"]).decode("utf-8")
            except UnicodeDecodeError:
                # Hex bytes remain authoritative when the native JSON display replaces invalid UTF-8.
                continue
            assert literal == token["piece"]
        generated_bytes = b"".join(bytes.fromhex(token["piece_hex"]) for token in tokens
                                   if not token["end_of_generation"])
        assert generated_bytes == bytes.fromhex(row["raw_output_hex"])
        try:
            literal_output = generated_bytes.decode("utf-8")
        except UnicodeDecodeError:
            assert row["diagnostic_label"] is None
        else:
            assert literal_output == row["raw_output"]
        if row["stop_reason"] == "end_of_generation":
            assert tokens and tokens[-1]["end_of_generation"] is True
        elif row["stop_reason"] == "max_tokens":
            assert len(tokens) == 8 and not tokens[-1]["end_of_generation"]
        else:
            assert row["stop_reason"] in {"timeout", "error"}
            assert row["diagnostic_label"] is None
        for key, value in row.items():
            if key.endswith("_ms"):
                assert math.isfinite(value) and value >= 0
        if row["diagnostic_label"] is not None:
            assert row["stop_reason"] == "end_of_generation" and "error" not in row
            assert 0 < row["actual_image_tokens"] <= 32
            assert row["image_chunks"] == 1
            assert row["evaluated_text_tokens"] == row["trailing_text_tokens"]
            assert row["prefix_n_past"] == prefix["prefix_n_past"]
            assert row["final_prefill_n_past"] > row["prefix_n_past"]
        assert math.isclose(row["language_prefill_ms"], sum(row[key] for key in (
            "constant_prefix_prefill_ms", "image_embedding_prefill_ms", "trailing_text_prefill_ms",
        )), abs_tol=1e-6)
    score = json.loads((ROOT / "score.json").read_text())
    assert score["raw_sha256"] == digest((ROOT / "result.jsonl").read_bytes())
    assert score["manifest_sha256"] == digest(manifest_bytes)
    class_correct = {label: sum(row["expected"] == label and row["exact_class_correct"]
                     and row["strict_reader_time_eligible"] for row in score["comparisons"])
                     for label in ("MAP", "MENU", "PLANNING")}
    pilot_pass = (
        result["advancement_1600_ms"]
        and score["all54"]["false_positive_controls"] == 0
        and score["all54"]["positive_event_correct_within_timing_budget"] >= 16
        and score["original12"]["positive_event_correct_within_timing_budget"] == 7
        and all(value >= 5 for value in class_correct.values())
    )
    result.update({"pilot_advancement_passed": pilot_pass,
                   "pilot_score": score["all54"], "original12": score["original12"],
                   "class_correct_within_budget": class_correct,
                   "source_and_capture_hash_matches": 54,
                   "production_integration_authorized": False,
                   "recognition_scope": "This is a development screening gate. Even a pass requires the full265, separate controls, independent inputs, live Reader timing and portability gates."})
    with OUTPUT.open("x", encoding="utf-8") as target:
        json.dump(result, target, indent=2)
        target.write("\n")
    print(json.dumps({"output": str(OUTPUT), "sha256": digest(OUTPUT.read_bytes()), "audit_passed": True,
                      "cached_model_ms": result["cached_model_ms"], "strict_2400_ms_eligible": result["strict_2400_ms_eligible"],
                      "advancement_1600_ms": result["advancement_1600_ms"]}))


if __name__ == "__main__":
    main()
