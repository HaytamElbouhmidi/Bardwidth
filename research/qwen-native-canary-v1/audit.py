#!/usr/bin/env python3
"""Bardwidth 0.20.0 | Independent native-CI cache audit v1 by Haytam Elbouhmidi."""

import hashlib
import json
import math
from pathlib import Path
import statistics
import struct
import sys


ROOT = Path(sys.argv[1]).resolve()
OUTPUT = ROOT / "audit.json"
PINS = {'screen_probe.cpp': 'b9dacd02566669308ec661507f002a92609b9ad57dc8973f8278bebf8cb403fb', 'CMakeLists.txt': '3a717c0e677b4132dc3a7f16228ecb143cb67fe781aa308106c11a3d7d4327ed', 'candidate-original.json': '1d97a30ff4c6c117f1e1f5dca95ef8e1be2a7a2ee2b476c3e678c2b06e58366f', 'capture-inputs.json': '85bae6e30255527b3e98b7a495acde28cffc548b27f7701e3629e4fce2468329', 'prompt.txt': '2ca145555c7b402a3d72e4e2f92621bde939a3cf165d02e65acd489ac3999d69'}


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
        "canary_equivalence", "complete",
    ]
    metadata, prefix = records[:2]
    observations = records[2:6]
    comparison, complete = records[6:]
    config_bytes = (ROOT / "candidate-relocated.json").read_bytes()
    config = json.loads(config_bytes)
    original = json.loads((ROOT / "candidate-original.json").read_bytes())
    assert set(config) == set(original)
    assert all(config[key] == value for key, value in original.items() if key not in ("model_path", "projector_path"))
    assert metadata["candidate"] == config
    assert metadata["candidate_config_sha256"] == digest(config_bytes)
    assert metadata["capture_inputs_sha256"] == PINS["capture-inputs.json"]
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
    assert complete["mode"] == "synthetic_canary" and complete["rows"] == 4
    cached_times = [row["model_pipeline_ms"] for row in observations if row["prefix_cache_used"]]
    result = {
        "version": "0.20.0", "author": "Haytam Elbouhmidi, Mechanical Engineer",
        "audit_script_sha256": digest(Path(__file__).read_bytes()),
        "verified_inputs": verified, "audit_passed": True,
        "scope": "Four fixed synthetic observations only. No gameplay predictions, independent images, model execution or model-weight reads in this audit.",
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
        "gameplay_accuracy": None,
        "timing_accounting": "Prefix restoration is included in preprocessing. The three prefill subfields sum to language prefill. They are not additive to their parent fields.",
        "observations": audit_rows,
    }
    with OUTPUT.open("x", encoding="utf-8") as target:
        json.dump(result, target, indent=2)
        target.write("\n")
    print(json.dumps({"output": str(OUTPUT), "sha256": digest(OUTPUT.read_bytes()), "audit_passed": True,
                      "cached_model_ms": result["cached_model_ms"], "strict_2400_ms_eligible": result["strict_2400_ms_eligible"],
                      "advancement_1600_ms": result["advancement_1600_ms"]}))


if __name__ == "__main__":
    main()
