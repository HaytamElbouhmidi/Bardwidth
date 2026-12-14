#!/usr/bin/env python3
"""Bardwidth 0.20.1 source-contract tests using fabricated metadata only.

Author: Haytam Elbouhmidi, Mechanical Engineer
No checkpoint, image, native executable or recorded prediction is read.
"""

import copy
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import audit
import select_cap


def stage(cap, passed=True):
    return {
        "cap": cap, "mode": "calibration", "status": "complete", "integrity_passed": True,
        "observed_predictions": 0, "observed_canaries": 4, "process_exit_code": 0,
        "process_timed_out": False, "canary_gate_passed": passed,
        "cache_equivalence_passed": True, "synthetic_OTHER_EOG_passed": True,
        "synthetic_image_budget_passed": True, "cached_1600ms_passed": passed,
        "non_warmup_cached_ms": [1000.0, 1100.0] if passed else [1600.0, 1700.0],
    }


def observation(total=2399.0, output="OTHER"):
    prefix = {"prefix_n_past": 10, "prefix_memory_pos_max": 9}
    literal = output.encode()
    label = output if output in audit.LABELS else None
    row = {
        "type": "canary", "raw_output": output, "raw_output_hex": literal.hex(),
        "diagnostic_label": label, "stop_reason": "end_of_generation", "generated_token_ids": [3, 248046],
        "selected_tokens": [
            {"id": 3, "piece": output, "piece_hex": literal.hex(), "end_of_generation": False,
             "raw_logit": 1.0, "raw_log_probability": -1.0},
            {"id": 248046, "piece": "", "piece_hex": "", "end_of_generation": True,
             "raw_logit": 1.0, "raw_log_probability": -1.0},
        ],
        "input_shape": [1280, 720, 3], "image_chunks": 1, "actual_image_tokens": 60,
        "text_tokens": 12, "prefix_n_past": 10, "prefix_memory_pos_max": 9,
        "final_prefill_n_past": 20, "first_step_logits_count": 248320,
        "trailing_text_tokens": 2, "evaluated_text_tokens": 2, "prefix_cache_used": True,
        "constant_prefix_prefill_ms": 0.0, "image_embedding_prefill_ms": 10.0,
        "trailing_text_prefill_ms": 5.0, "language_prefill_ms": 15.0,
        "prefix_restore_ms": 1.0, "native_preprocessing_and_input_ms": 2.0,
        "vision_encoder_ms": 10.0, "generation_ms": 5.0,
        "log_probability_diagnostic_ms_included_in_generation": 1.0,
        "model_pipeline_ms": total, "capture_and_matte_ms": 0.0,
        "summed_fixture_capture_and_model_ms": total,
        "strict_reader_time_eligible": label is not None and total < 2400.0,
        "strict_reader_label": label if label is not None and total < 2400.0 else None,
    }
    return row, prefix


class SelectionContract(unittest.TestCase):
    def test_largest_complete_pass_ignores_failed_larger_cap(self):
        self.assertEqual(select_cap.select_policy([stage(64), stage(96), stage(128, False)]), 96)

    def test_reject_all_is_an_explicit_valid_result(self):
        self.assertIsNone(select_cap.select_policy([stage(cap, False) for cap in select_cap.CAPS]))

    def test_incomplete_cannot_claim_pass(self):
        rows = [stage(cap) for cap in select_cap.CAPS]
        rows[-1]["status"] = "incomplete"
        with self.assertRaisesRegex(ValueError, "incomplete"):
            select_cap.select_policy(rows)

    def test_exact_1600ms_never_passes(self):
        rows = [stage(cap) for cap in select_cap.CAPS]
        rows[-1]["non_warmup_cached_ms"][-1] = 1600.0
        with self.assertRaisesRegex(ValueError, "strict1600"):
            select_cap.select_policy(rows)

    def test_gameplay_evidence_cannot_enter_selection(self):
        rows = [stage(cap) for cap in select_cap.CAPS]
        rows[1]["observed_predictions"] = 1
        with self.assertRaisesRegex(ValueError, "synthetic-only"):
            select_cap.select_policy(rows)

    def test_cap_order_and_completeness_are_fixed(self):
        with self.assertRaisesRegex(ValueError, "predeclared"):
            select_cap.select_policy([stage(96), stage(64), stage(128)])
        with self.assertRaisesRegex(ValueError, "predeclared"):
            select_cap.select_policy([stage(64), stage(128)])

    def test_selection_is_refused_before_reading_any_post_pilot_evidence(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            (root / "pilot").mkdir()
            with patch.object(select_cap, "read_json", side_effect=AssertionError("Unexpected evidence read")):
                with self.assertRaisesRegex(ValueError, "before the pilot"):
                    select_cap.select(root)

    def test_existing_selection_cannot_be_replaced(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            (root / "selection.json").write_text("retained first selection\n")
            with patch.object(select_cap, "read_json", side_effect=AssertionError("Unexpected evidence read")):
                with self.assertRaisesRegex(ValueError, "only occur once"):
                    select_cap.select(root)
            self.assertEqual((root / "selection.json").read_text(), "retained first selection\n")


class ObservationContract(unittest.TestCase):
    def test_exact_2400ms_is_ineligible(self):
        below, prefix = observation(2399.999)
        self.assertEqual(audit.audit_observation(below, prefix, 64, True), "OTHER")
        boundary, prefix = observation(2400.0)
        self.assertEqual(audit.audit_observation(boundary, prefix, 64, True), "OTHER")
        forged = copy.deepcopy(boundary)
        forged["strict_reader_time_eligible"] = True
        forged["strict_reader_label"] = "OTHER"
        with self.assertRaisesRegex(ValueError, "freshness"):
            audit.audit_observation(forged, prefix, 64, True)

    def test_malformed_whole_output_is_an_abstention(self):
        row, prefix = observation(output="OTHER extra")
        self.assertIsNone(audit.audit_observation(row, prefix, 64, True))
        row["diagnostic_label"] = "OTHER"
        with self.assertRaisesRegex(ValueError, "strict parser"):
            audit.audit_observation(row, prefix, 64, True)

    def test_expiry_cannot_keep_an_other_label(self):
        row, prefix = observation()
        row.update({"stop_reason": "timeout", "diagnostic_label": None,
                    "strict_reader_time_eligible": False, "strict_reader_label": None})
        self.assertIsNone(audit.audit_observation(row, prefix, 64, True))


if __name__ == "__main__":
    unittest.main()
