"""Bardwidth v0.20.1 frozen pilot scoring.

Author: Haytam Elbouhmidi, Mechanical Engineer
No threshold fitting or output repair is performed.
"""

import hashlib
import json
import math
from collections import Counter
from pathlib import Path
import sys


MANIFEST_SHA = "7e1de8889ca9af294d8b994e4277075cd10007d6bf56ff79093b5d54bd5a6b83"
LABELS = {"MAP", "MENU", "PLANNING", "OTHER"}


def event(label):
    return {"MAP": "Menu", "MENU": "Menu", "PLANNING": "Planning"}.get(label, "Abstain")


def percentile(values, quantile):
    values = sorted(values)
    position = (len(values) - 1) * quantile
    lower = int(position)
    upper = min(lower + 1, len(values) - 1)
    return values[lower] + (values[upper] - values[lower]) * (position - lower)


def main():
    manifest_path, raw_path, output_path = map(Path, sys.argv[1:])
    manifest_bytes = manifest_path.read_bytes()
    if hashlib.sha256(manifest_bytes).hexdigest() != MANIFEST_SHA:
        raise ValueError("Pilot manifest checksum mismatch")
    samples = json.loads(manifest_bytes)["samples"]
    raw_bytes = raw_path.read_bytes()
    records = [json.loads(line) for line in raw_bytes.splitlines()]
    metadata = [row for row in records if row["type"] == "metadata"]
    predictions = [row for row in records if row["type"] == "prediction"]
    complete = [row for row in records if row["type"] == "complete"]
    if len(metadata) != 1 or len(complete) != 1 or complete[0]["rows"] != 54 or len(predictions) != len(samples):
        raise ValueError("Incomplete pilot output cannot produce a complete score")
    if metadata[0]["manifest_sha256"] != MANIFEST_SHA:
        raise ValueError("Raw output manifest mismatch")
    comparisons = []
    confusion = Counter()
    for index, (sample, prediction) in enumerate(zip(samples, predictions)):
        if prediction["index"] != index or sample["index"] != index:
            raise ValueError("Prediction association mismatch")
        raw = bytes.fromhex(prediction["raw_output_hex"])
        trimmed = raw.strip(b" \t\r\n")
        label = trimmed.decode("ascii") if trimmed.isascii() else None
        accepted = prediction["stop_reason"] == "end_of_generation" and label in LABELS
        parsed = label if accepted else None
        if prediction["diagnostic_label"] != parsed:
            raise ValueError("Native parser disagrees with strict independent parser")
        capture_ms = prediction["capture_and_matte_ms"]
        model_ms = prediction["model_pipeline_ms"]
        total_ms = prediction["summed_fixture_capture_and_model_ms"]
        if any(not math.isfinite(value) or value < 0 for value in [capture_ms, model_ms, total_ms]):
            raise ValueError("Invalid capture or model timing")
        if abs(total_ms - (capture_ms + model_ms)) > 0.000001:
            raise ValueError("Reported timing sum is inconsistent")
        live = accepted and total_ms < 2400.0
        if prediction["strict_reader_time_eligible"] != live or prediction["strict_reader_label"] != (label if live else None):
            raise ValueError("Native timing eligibility mismatch")
        expected = sample["expected_pilot_label"]
        confusion[(expected, label if accepted else "ABSTAIN")] += 1
        comparisons.append({"index": index, "id": sample["id"], "source_sha256": sample["sha256"],
                            "expected": expected, "original_label": sample["label"], "diagnostic_label": parsed,
                            "diagnostic_event": event(parsed), "strict_timing_event": event(parsed) if live else "Abstain",
                            "exact_class_correct": parsed == expected, "event_correct": event(parsed) == event(expected),
                            "positive_control_error": expected == "OTHER" and parsed in {"MAP", "MENU", "PLANNING"},
                            "strict_reader_time_eligible": live, "stop_reason": prediction["stop_reason"],
                            "summed_fixture_capture_and_model_ms": prediction["summed_fixture_capture_and_model_ms"]})

    def score(rows):
        positives = [r for r in rows if r["expected"] != "OTHER"]
        controls = [r for r in rows if r["expected"] == "OTHER"]
        return {"rows": len(rows), "positive_count": len(positives), "control_count": len(controls),
                "exact_four_class_correct": sum(r["exact_class_correct"] for r in rows),
                "positive_event_correct": sum(r["event_correct"] for r in positives),
                "positive_event_correct_within_timing_budget": sum(r["strict_timing_event"] == event(r["expected"]) for r in positives),
                "false_positive_controls": sum(r["positive_control_error"] for r in controls),
                "false_positive_controls_within_timing_budget": sum(r["positive_control_error"] and r["strict_reader_time_eligible"] for r in controls),
                "malformed_timeout_or_error_abstentions": sum(r["diagnostic_label"] is None for r in rows),
                "valid_outputs_within_timing_budget": sum(r["strict_reader_time_eligible"] for r in rows)}

    durations = [r["summed_fixture_capture_and_model_ms"] for r in comparisons]
    report = {"version": "0.20.1", "author": "Haytam Elbouhmidi, Mechanical Engineer",
              "raw_file": str(raw_path), "raw_sha256": hashlib.sha256(raw_bytes).hexdigest(),
              "manifest_sha256": MANIFEST_SHA, "scorer_sha256": hashlib.sha256(Path(__file__).read_bytes()).hexdigest(),
              "candidate": metadata[0]["candidate"], "all54": score(comparisons), "original12": score(comparisons[:12]),
              "ordinary_applications19": score(comparisons[28:47]), "graph_applications7": score(comparisons[47:54]),
              "stop_reasons": dict(Counter(r["stop_reason"] for r in comparisons)),
              "diagnostic_confusion": [{"expected": a, "predicted": b, "count": n} for (a, b), n in sorted(confusion.items())],
              "summed_fixture_capture_and_model_ms": {"median": percentile(durations, 0.5), "p95": percentile(durations, 0.95), "maximum": max(durations)},
              "cold_model_and_context_load_ms": metadata[0]["cold_model_and_context_load_ms"],
              "cold_load_scope": metadata[0]["cold_load_scope"], "final_memory": complete[0]["final_memory"],
              "scope": "Development-only diagnostic after separately recorded synthetic resolution selection. No label-based calibration, held-out inference, production integration or native Reader delivery is established. Prior OCR and physical provider time remain outside these timings.",
              "comparisons": comparisons}
    with output_path.open("x") as output:
        json.dump(report, output, indent=2)
        output.write("\n")
    print(json.dumps({"candidate": metadata[0]["candidate"]["candidate_id"], "all54": report["all54"],
                      "original12": report["original12"], "timing_ms": report["summed_fixture_capture_and_model_ms"]}))


if __name__ == "__main__":
    main()
