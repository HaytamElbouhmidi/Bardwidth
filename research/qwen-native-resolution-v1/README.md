# Native synthetic resolution selection

Bardwidth 0.20.1, research protocol revision 1  
Haytam Elbouhmidi, Mechanical Engineer

This isolated experiment tests a bounded resolution budget for the same Qwen3.5 0.8B model and fixed 54 development images. It follows the rejected 32-cap pilot preserved on `f0434c7080677740f79fb95a9d8f723f50a6f6c0`. It does not modify Bardwidth production recognition or replace that failed result.

## Selection before prediction

The maximum image caps are fixed at 64, 96 and 128. The minimum remains 32. Each cap runs once in a fresh process with the same four synthetic observations, two CPU threads, native template, prompt, strict parser and cache proof.

The independent audit checks literal output bytes, EOG, full finite first-step logits, restored cache equality, a completed different intervening image and separate timing components. Both synthetic inputs must return OTHER. Both non-warmup cached observations must finish strictly below 1,600 ms. The existing audit requirement that the different image produces different first-step logits is also enforced before native gameplay execution, along with the source-derived synthetic token counts of 60, 91 and 120.

All three cap outcomes are retained, including blocked or incomplete stages. `select_cap.py` reads only their fixed calibration directories and chooses the largest complete pass. If none passes, no gameplay process runs. It writes `selection.json` and the exact selected candidate hash before the pilot directory exists.

The selected process repeats the same canary gate, then runs the unchanged 54 rows once. A failed recheck stops the experiment. There is no fallback, reselection or change after viewing gameplay predictions. The old quality gate still requires zero false controls, at least 16 of 19 correct positive events within the timing limit, all seven original positives and at least five exact timely labels in each of MAP, MENU and PLANNING.

## Preserved implementation

The native inference, input preparation, cache restore, strict parser and timing body are byte-identical to the original pilot apart from the version comment. The changes are in the outer mode and cap guard, metadata, a calibration-only completion path and pre-pilot contract checks. `source-body-proof.json` records the precise comparison.

The original prompt, manifest, capture reference, source URLs and capture helper are copied without byte changes. The scorer keeps the same logic and thresholds, with only its version and scope text updated to acknowledge synthetic resolution selection. No game identity or filename is passed as model text. All images retain their original source hashes and capture geometry.

The 15-second diagnostic cancellation cap remains distinct from strict capture-plus-model eligibility below 2,400 ms. Cold model loading and constant prefix setup are recorded separately. Physical capture-provider time and preceding OCR are outside this research timing. Passing this pilot would not establish a production Reader deadline or authorize model integration.

## Execution and evidence

The workflow is limited to `research-native-qwen-resolution-v0.20.1`, with read-only repository permissions. It uses the exact runtime revision in the protocol, runs the fixed stages serially and always uploads the report directory. A GitHub retry is refused before model work so that repeated timing attempts cannot select a more favorable cap.

The source-only contract tests use fabricated metadata. They do not read any original image or recorded model prediction:

```bash
python3 -B -m unittest discover -s research/qwen-native-resolution-v1 -p test_contract.py -v
```

Native execution requires a separate approval after review of the complete source freeze and repository tree. When authorized, the workflow invokes:

```bash
python3 research/qwen-native-resolution-v1/run.py \
  --work "$RUNNER_TEMP/qwen-resolution-build" \
  --output "$RUNNER_TEMP/qwen-resolution-report"
```

The artifact includes source pins, all calibration configurations and raw records, complete cache-comparison logit arrays, cap audits, the immutable selection, the selected-process recheck, every observed pilot row and explicit unexecuted rows when a run stops. It excludes original screenshots, captured RGB arrays, model weights, native executables and user diagnostics. Independent recognition sets remain unopened.
