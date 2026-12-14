#!/usr/bin/env python3
"""Bardwidth 0.20.1 source-only Qwen input-budget review, revision 1."""

import collections
import hashlib
import json
import math
from pathlib import Path
import statistics
import struct


ROOT = Path('/workspace/scratch/4afd4ce4a810')
REPORTS = ROOT / 'v020-qwen-native-pilot-ci-49216159296/reports'
PILOT = ROOT / 'v020-qwen-native-pilot-publication/files/research/qwen-native-pilot-v1'
RUNTIME = ROOT / 'v020-vlm-research/runtime/llama.cpp'
OUTPUT = Path(__file__).with_name('input-budget-review-v1.json')
CAPS = (64, 96, 128)


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def f32(value):
    return struct.unpack('<f', struct.pack('<f', value))[0]


def native_size(width, height, cap):
    """Mirror the pinned still-image float32 size calculation without pixels."""
    factor = 32
    bounded_width = max(factor, round(f32(f32(width) / factor)) * factor)
    bounded_height = max(factor, round(f32(f32(height) / factor)) * factor)
    if bounded_width * bounded_height > cap * 1024:
        beta = f32(math.sqrt(f32(f32(f32(height) * width) / (cap * 1024))))
        bounded_height = max(factor, math.floor(f32(f32(f32(height) / beta) / factor)) * factor)
        bounded_width = max(factor, math.floor(f32(f32(f32(width) / beta) / factor)) * factor)
    elif bounded_width * bounded_height < 32 * 1024:
        beta = f32(math.sqrt(f32(32 * 1024 / f32(f32(height) * width))))
        bounded_height = math.ceil(f32(f32(f32(height) * beta) / factor)) * factor
        bounded_width = math.ceil(f32(f32(f32(width) * beta) / factor)) * factor
    return [bounded_width, bounded_height, bounded_width * bounded_height // 1024]


def summary(values):
    ordered = sorted(values)
    position = 0.95 * (len(ordered) - 1)
    lower = math.floor(position)
    upper = math.ceil(position)
    p95 = ordered[lower] if lower == upper else (
        ordered[lower] * (upper - position) + ordered[upper] * (position - lower)
    )
    return {'minimum': min(values), 'median': statistics.median(values), 'p95': p95, 'maximum': max(values)}


def project(row, new_tokens):
    ratio = new_tokens / row['actual_image_tokens']
    linear = row['summed_fixture_capture_and_model_ms'] + (
        row['vision_encoder_ms'] + row['image_embedding_prefill_ms']
    ) * (ratio - 1)
    vision_ratio = ratio * (6 * 768 + 4 * new_tokens) / (6 * 768 + 4 * row['actual_image_tokens'])
    attention_adjusted = row['summed_fixture_capture_and_model_ms'] + (
        row['image_embedding_prefill_ms'] * (ratio - 1)
        + row['vision_encoder_ms'] * (vision_ratio - 1)
    )
    return {'linear_stage_projection_ms': linear, 'vision_dense_flop_adjusted_projection_ms': attention_adjusted}


def main():
    raw_path = REPORTS / 'result.jsonl'
    assert digest(raw_path) == '9e5abe12a2c4a9f221ef4843565f324a39ba8a3d8011d3d483c0611f5c1b5ff1'
    raw = [json.loads(line) for line in raw_path.read_text().splitlines()]
    predictions = [row for row in raw if row['type'] == 'prediction']
    assert len(predictions) == 54
    manifest_path = PILOT / 'pilot-manifest.json'
    assert digest(manifest_path) == '7e1de8889ca9af294d8b994e4277075cd10007d6bf56ff79093b5d54bd5a6b83'
    scores = json.loads((REPORTS / 'score.json').read_text())
    associations = {row['index']: row for row in scores['comparisons']}
    result_rows = []
    for index, row in enumerate(predictions):
        assert row['index'] == index
        width, height, channels = row['input_shape']
        assert channels == 3
        old = native_size(width, height, 32)
        sizes = {cap: native_size(width, height, cap) for cap in CAPS}
        assert old[2] == row['actual_image_tokens']
        for cap, new in sizes.items():
            assert new[2] <= cap
            assert new[0] <= width and new[1] <= height
        result_rows.append({
            'index': index,
            'id': associations[index]['id'],
            'source_sha256': associations[index]['source_sha256'],
            'capture_rgb_sha256': row['input_sha256'],
            'capture_shape': row['input_shape'],
            'calculated_32cap_shape_and_tokens': old,
            'observed_32cap_tokens': row['actual_image_tokens'],
            'calculated_shape_and_tokens_by_cap': sizes,
            'projection_by_cap': {cap: project(row, new[2]) for cap, new in sizes.items()},
        })
    fields = [
        'capture_and_matte_ms', 'prefix_restore_ms', 'native_preprocessing_and_input_ms',
        'vision_encoder_ms', 'image_embedding_prefill_ms', 'trailing_text_prefill_ms',
        'generation_ms', 'model_pipeline_ms', 'summed_fixture_capture_and_model_ms',
    ]
    source_paths = [
        'tools/mtmd/mtmd-image.cpp', 'tools/mtmd/mtmd-image.h',
        'tools/mtmd/mtmd-model.cpp', 'tools/mtmd/mtmd-model.h',
        'tools/mtmd/models/qwen3vl.cpp', 'tools/mtmd/mtmd.cpp',
    ]
    record = {
        'version': '0.20.1',
        'review_revision': 1,
        'author': 'Haytam Elbouhmidi, Mechanical Engineer',
        'scope': 'Source inspection and arithmetic over an already completed development run. No model execution, image decoding, capture, build or new prediction.',
        'runtime_revision': '0f8f3d7b93ffb4db5b0ab5b159fe94b13d6593c9',
        'native_run': 49216159296,
        'native_source_commit': '90d2ce0e9b918aec81c404d43088d8052f91a33c',
        'raw_sha256': digest(raw_path),
        'manifest_sha256': digest(manifest_path),
        'calculator_sha256': digest(Path(__file__)),
        'source_sha256': {path: digest(RUNTIME / path) for path in source_paths},
        'formula_matches_native_token_counts': len(result_rows),
        'current_token_counts': dict(collections.Counter(row['actual_image_tokens'] for row in predictions)),
        'proposed_shape_counts_by_cap': {
            cap: {
                str(shape): count for shape, count in collections.Counter(
                    tuple(row['calculated_shape_and_tokens_by_cap'][cap]) for row in result_rows
                ).items()
            } for cap in CAPS
        },
        'measured_32cap_ms': {field: summary([row[field] for row in predictions]) for field in fields},
        'projection_assumptions': {
            'linear_stage': 'Scale vision encoding and image-embedding prefill by new_tokens/old_tokens. Hold every other measured row component fixed.',
            'vision_dense_flops': 'Also scale the vision term by (6*768 + 4*new_tokens)/(6*768 + 4*old_tokens), from a simplified dense-transformer linear-plus-attention operation model. This is not a runtime fit.',
            'limitations': 'Only one measured image budget exists on this native host. Kernel efficiency, scheduling, allocation, suffix attention and changed generated output are not fitted. These are sensitivity estimates, not latency bounds or confidence intervals. Prior OCR and physical capture-provider time are excluded.',
        },
        'projection_summary_by_cap': {
            cap: {
                method: summary([row['projection_by_cap'][cap][method] for row in result_rows])
                for method in ('linear_stage_projection_ms', 'vision_dense_flop_adjusted_projection_ms')
            } for cap in CAPS
        },
        'canary_projections': [
            {
                'step': row['canary_step'],
                'projection_by_cap': {
                    cap: project(row, native_size(*row['input_shape'][:2], cap)[2]) for cap in CAPS
                },
            }
            for row in raw if row['type'] == 'canary' and row['canary_step'] in (
                'cached_b_intervening_image', 'cached_a_after_b'
            )
        ],
        'proposal': 'Three fixed synthetic caps64/96/128, followed by at most one54-row run at the largest complete passing cap. Detailed proposal is synthetic-resolution-protocol-v1.json. No execution is authorized by this review.',
        'rows': result_rows,
    }
    OUTPUT.write_text(json.dumps(record, indent=2) + '\n')
    print(json.dumps({'file': str(OUTPUT), 'sha256': digest(OUTPUT), 'rows': len(result_rows)}))


if __name__ == '__main__':
    main()
