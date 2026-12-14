"""Bardwidth 0.20.0 immutable c24 replay comparison."""

from pathlib import Path
import hashlib
import json

ROOT = Path('/workspace/scratch/4afd4ce4a810')
CURRENT = ROOT / 'v020-runtime-replay-ci-49208134939/reports'
PREVIOUS = ROOT / 'v020-reader-repair-ci-49198338261/reports'
REPO = ROOT / 'Bardwidth'
TARGETS = {'Menu', 'Planning'}
CONFIGS = [
    ('development-main-0.20.0.json', 'layout-development-corpus-0.20.0.json', 211),
    ('development-supplement-0.20.0.json', 'layout-development-supplement-0.20.0.json', 36),
    ('application-controls-0.20.0.json', 'application-controls-0.20.0.json', 18),
]


def sha(data):
    return hashlib.sha256(data).hexdigest()


def metrics(rows):
    values = list(rows)
    target = [r for r in values if r['expected'] in TARGETS]
    other = [r for r in values if r['expected'] not in TARGETS]
    abstain = [r for r in values if r['expected'] == 'Abstain']
    events = [r for r in other if r['expected'] != 'Abstain']
    return {
        'rows': len(values),
        'target_cases': len(target),
        'exact_targets': sum(r['matched'] for r in target),
        'non_target_cases': len(other),
        'false_target_scenes': sum(r['predicted'] in TARGETS for r in other),
        'abstention_cases': len(abstain),
        'false_abstention_scenes': sum(r['predicted'] != 'Abstain' for r in abstain),
        'other_event_cases': len(events),
        'other_exact_events': sum(r['matched'] for r in events),
    }


def family(sample):
    value = sample.get('layout_family', 'other_event')
    return ' + '.join(sorted(value)) if isinstance(value, list) else value


current, previous, samples = {}, {}, {}
files = []
for name, manifest_name, count in CONFIGS:
    current_bytes = (CURRENT / name).read_bytes()
    previous_bytes = (PREVIOUS / name).read_bytes()
    manifest_bytes = (REPO / 'tests/gameplay' / manifest_name).read_bytes()
    current_report = json.loads(current_bytes)
    previous_report = json.loads(previous_bytes)
    manifest = json.loads(manifest_bytes)
    assert len(current_report['rows']) == len(previous_report['rows']) == len(manifest['samples']) == count
    assert current_report['manifest_sha256'] == previous_report['manifest_sha256'] == sha(manifest_bytes)
    for row in manifest['samples']:
        assert row['id'] not in samples
        samples[row['id']] = row
    for rows, target in [(current_report['rows'], current), (previous_report['rows'], previous)]:
        for row in rows:
            assert row['id'] not in target
            sample = samples[row['id']]
            assert row['source_sha256'] == sample['sha256']
            assert row['expected'] == sample['label']
            assert row['matched'] == (row['predicted'] == row['expected'])
            target[row['id']] = row
    files.append({
        'path': name,
        'sha256': sha(current_bytes),
        'previous_sha256': sha(previous_bytes),
        'manifest': manifest_name,
        'manifest_sha256': sha(manifest_bytes),
        'rows': count,
    })

assert len(current) == len(previous) == len(samples) == 265
assert current.keys() == previous.keys()
for sample_id in current:
    for key in ['source_sha256', 'expected', 'original_size', 'previous_label', 'label_migration_reason']:
        assert current[sample_id].get(key) == previous[sample_id].get(key), (sample_id, key)

changes = [
    {'id': sample_id, 'expected': row['expected'], 'before': previous[sample_id]['predicted'], 'after': row['predicted']}
    for sample_id, row in current.items()
    if previous[sample_id]['predicted'] != row['predicted']
]
families = []
for name in sorted({family(s) for s in samples.values() if s['label'] in TARGETS}):
    ids = [sample_id for sample_id, sample in samples.items() if sample['label'] in TARGETS and family(sample) == name]
    families.append({
        'family': name,
        'cases': len(ids),
        'previous_matches': sum(previous[sample_id]['matched'] for sample_id in ids),
        'current_matches': sum(current[sample_id]['matched'] for sample_id in ids),
    })

original_path = REPO / 'tests/gameplay/followup-corpus-0.19.0.json'
original_rows = []
for sample in json.loads(original_path.read_text())['samples']:
    row = current[sample['id']]
    assert row['source_sha256'] == sample['sha256']
    assert row['expected'] == sample['label']
    original_rows.append({
        'id': sample['id'],
        'source_sha256': row['source_sha256'],
        'expected': row['expected'],
        'predicted': row['predicted'],
        'matched': row['matched'],
    })

summary = {
    'version': '0.20.0',
    'author': 'Haytam Elbouhmidi, Mechanical Engineer',
    'scope': 'Exposed development baseline. All 265 original images and frozen labels retained. No live Reader or independent generalization claim.',
    'source_commit': 'c24cda8cea3c299fc6b1befa10b1892171dd001a',
    'source_tree': '8ad579adc0ca7b14b5651869b7e8106ff623518a',
    'source_leaves': 346,
    'evaluation_commit': 'be3ed32c0f5a2579827ddb07ef58efdca7708b04',
    'workflow_run': 49208134939,
    'previous_source_commit': 'd52bc10f0e42363e87b065b740ee51cd7bc9b3c9',
    'previous_workflow_run': 49198338261,
    'files': files,
    'before': metrics(previous.values()),
    'after': metrics(current.values()),
    'changed_predictions': changes,
    'family_grouping': 'Each row appears once under its exact family or sorted combination of frozen family labels.',
    'families': families,
    'original12_manifest_sha256': sha(original_path.read_bytes()),
    'original12': {'metrics': metrics(original_rows), 'rows': original_rows},
    'label_and_original_byte_associations_unchanged': True,
    'selected_rows_missing': 0,
}
path = CURRENT / 'comparison-with-d52bc.json'
with path.open('x') as output:
    output.write(json.dumps(summary, indent=2) + '\n')
print(json.dumps({key: summary[key] for key in ['before', 'after', 'changed_predictions', 'families']}, indent=2))
print('comparison_sha256', sha(path.read_bytes()))
