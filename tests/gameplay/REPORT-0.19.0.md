# Gameplay recognition findings

Version 0.19.0

Haytam Elbouhmidi, Mechanical Engineer

**Broad scene recognition remains incomplete.** The final independent 12-image follow-up recognizes **0 of 7 positive scenes**, including four Menu and three Planning examples. All seven produce Abstain, while all five controls remain free of false scenes. The targeted development improvements and successful native tests below do not establish general recognition across games.

The final production source is `44930e04329e558799cfe9e4f0df75f8f1654cbe`. Its Windows and Linux native jobs pass in [workflow run 49165187599](https://github.com/HaytamElbouhmidi/Bardwidth/actions/runs/49165187599). This report keeps the earlier snapshots, first unseen failures, later inspected-image repairs, final independent follow-up, Reader delivery and component investigations separate.

## Evidence and label policy

| Evidence | Inputs and exposure | What it measures |
| --- | --- | --- |
| [Final Full report](evaluation-final-full-0.19.0.json) and [final discovery report](evaluation-final-discovery-0.19.0.json) | 54 retained development images, with the original 19 positive labels and 35 controls | Final guarded source on both still-image methods |
| [Pre-card Full report](evaluation-precard-full-0.19.0.json) | 54 retained development images, 19 positive labels and 35 controls | One Full OCR pass and the existing original-image visual entry path |
| [Pre-card discovery report](evaluation-precard-discovery-0.19.0.json) | The same 54 images and unchanged labels | Sequential production text regions and a 384 × 216 px visual sample from each still image |
| [First unseen report](evaluation-first-unseen-0.19.0.json) | 24 independently selected and labeled images before their first evaluation | Initial discovery behavior on three Menu examples and 21 controls |
| [Final inspected-24 report](evaluation-final-inspected24-0.19.0.json) | The same 24 images after their misses were examined | A development regression after two menu structures were supported |
| [Final follow-up report](evaluation-final-followup12-0.19.0.json) | A separate independently frozen selection of 12 publisher images | First evaluation after the final menu repair was frozen |
| [Final native Reader record](reader-final-0.19.0.json) | Nine supplied-pixel cases on each native platform | Final compiled Reader behavior, capture timestamps and accepted result age |
| [Native Reader development record](reader-development-0.19.0.json) | Nine supplied-pixel cases on each native platform | Worker scheduling, original capture timestamps, region coordinates and accepted result age |
| [Visual component report](VISUAL-REPORT-0.19.0.md) | Original screenshots and genuine successive video frames | Static health and boss cues, temporal meter evidence and explicit negative controls |

The broad manifest remains [corpus-0.16.0.json](corpus-0.16.0.json), with SHA-256 `45d97bf767f1215293f5f4300400e0b0d3136b8b1a1948dd433ae800969dff92`. It retains 52 earlier image files and the two separately reviewed SuperTuxKart replacements already introduced in v0.16.0. None of its 19 positive labels is weakened or removed for this release. Its historical calibration and evaluation splits remain provenance, not a claim that these development images are fresh holdouts.

An exact positive match requires the recorded label. In particular, `Results` does not count as an exact match for an image labeled `Victory` or `Defeat`. A control is an image labeled `Abstain`. Returning a scene on such an image is a false trigger. Abstaining on a positive image remains a miss. Counts from different input sets are kept separate.

## Final 54-image development results

The [final Full](evaluation-final-full-0.19.0.json) and [final discovery](evaluation-final-discovery-0.19.0.json) runs use the release profile at optimization level 2 and one RTen thread. The final menu classifier hash is `45390e9d897476c05bd87621848bb40ba91cdd9d076fcaf927c2ce5d97409842`. The four final corpus runs used the same local release test executable, SHA-256 `affffd79066b6201b5f1aec00689b354f9625110071c3049c9842eae2b8d5ccb`.

| Measure | One Full pass | Production-region discovery |
| --- | ---: | ---: |
| Exact positive matches | 11 / 19 | 12 / 19 |
| Coarse Results mismatches | 2 / 19 | 2 / 19 |
| Positive abstentions | 6 / 19 | 5 / 19 |
| False scenes on controls | 0 / 35 | 0 / 35 |

The preserved pre-card reports have the same aggregate results, 11 / 19 for Full and 12 / 19 for discovery, with two Results mismatches and no false control scenes in each. Their earlier menu source hash is `242299c14eb223d792c3f28d4f10bc1c65d8f247e0b2208bc76a0f5ccfe6710b`. Those JSON files remain unchanged and are not relabeled as measurements of the final guard.

| Original positive label | Cases | Full exact matches | Discovery exact matches |
| --- | ---: | ---: | ---: |
| Boss | 2 | 1 | 1 |
| Combat | 3 | 0 | 0 |
| Defeat | 1 | 0 | 0 |
| Loading | 1 | 1 | 1 |
| LowHealth | 1 | 1 | 1 |
| Menu | 9 | 7 | 8 |
| Victory | 1 | 0 | 0 |
| Waiting | 1 | 1 | 1 |

Both modes recognize the original Hades LowHealth and split Boss examples, all six SuperTuxKart menus, and the VALORANT menu, queue and loading previews. Discovery additionally recognizes the Euro Truck Simulator 2 menu through its focused left control panel.

The remaining nonexact discovery observations are retained individually:

| Image | Original label | Recorded output |
| --- | --- | --- |
| `367520-2`, Hollow Knight | Boss | Abstain |
| `367520-4`, Hollow Knight | Menu | Abstain |
| `570-0`, Dota 2 | Combat | Abstain |
| `570-4`, Dota 2 | Combat | Abstain |
| `1145360-2`, Hades | Combat | Abstain |
| `valorant-interface-1` | Victory | Results |
| `valorant-interface-2` | Defeat | Results |

The two scorecards corroborate a completed match but do not supply a readable winner heading. Their coarse output is useful context, while the original exact-label expectations remain unmet. The combat-labeled stills do not exercise temporal health loss. Their misses cannot be counted as successful combat recognition merely because a separate video component test passes.

## First unseen selection and subsequent exposure

The [24-image manifest](fresh-corpus-0.19.0.json) was frozen before predictions were inspected. Its SHA-256 is `5ef12e9f80917418b3f41bb400b92a42ccad008a096848a6c2f3393137fd4435`. The selection retains all first six publisher screenshots from Dead Cells, Risk of Rain 2 and Hades II, plus all six fixed-order Slay the Spire supplement screenshots. Every selected image was retained regardless of its eventual label.

The first discovery evaluation recognized **0 of 3 Menu examples** and produced **0 false scenes on 21 controls**. All three positive cases were missed. The [first-run JSON](evaluation-first-unseen-0.19.0.json) is preserved without rewriting its predictions, source hashes, exposure declaration or labels.

After that result, the recognized text and geometry of two missed interfaces were examined to develop general rules for opposed choice controls and an inventory filter row with a separate return control. The weak shop fragments did not justify a fuzzy label repair. From that point onward, these 24 images are development-exposed.

The [final inspected-image replay](evaluation-final-inspected24-0.19.0.json) recognizes **2 of 3 Menu examples**, with **0 false scenes on 21 controls**. The opposed-choice image `646570-3` and card-library image `646570-4` now match Menu. The shop image `646570-5` still produces Abstain. The report records `unseen_declared: false`. This is a targeted development repair, not a second unseen success, and the initial 0 / 3 result remains part of the release evidence.

## Independent follow-up and generalization gap

The [12-image follow-up selection](followup-corpus-0.19.0.json) is separate. Its selection and visible-pixel labels were frozen before any follow-up prediction. The parser implementer was not given those images or predictions during the repair. Its manifest SHA-256 is `b408c26614a8d4f4c2bfb2bad9e21c0c45f0d1d304c3c58cb777141fa40c3d65`.

The [first follow-up evaluation](evaluation-final-followup12-0.19.0.json) recognizes **0 of 7 positives** and produces **0 false scenes on 5 controls**. All four Menu and all three Planning examples abstain. The six Monster Train positives and the Inscryption menu remain misses under their original labels. No parser change or retuning follows this result in the released source.

| Follow-up expectation | Cases | Exact matches | Abstentions |
| --- | ---: | ---: | ---: |
| Menu | 4 | 0 | 4 |
| Planning | 3 | 0 | 3 |
| Abstain control | 5 | 5 | 5 |

This negative result limits the claim that the two repaired menu structures generalize to other card-game interfaces. Zero false triggers on five controls does not compensate for missing all seven positives. The supported rules remain narrow, and the release does not claim complete menu, planning or gameplay recognition.

The first 24-image selection has no positive Boss, LowHealth, Combat, Victory or Defeat label. Even perfect behavior on its controls would not establish recall for those events. Both selections use publisher-chosen promotional screenshots rather than a random sample of live play.

## Evaluation method and timing boundary

The single-Full method preserves the existing comparison path. Ordinary landscape OCR uses a 640 × 360 px capture. Other aspect-ratio presets remain governed by `text_sample_size`. The original image is passed to the bounded visual detector, preserving the earlier single-Full method.

Discovery starts at Full and follows the production `TextRegion::next` order while the OCR classification is `Unknown`. It stops on a scene, inactivity or the return to Full. Each region crops the same unchanged original using `text_sample_geometry`, applies its production target size and restores its original viewport for `classify_region`. Focused queue crops never upscale the source. The visual input is a 384 × 216 px Triangle sample.

Every discovery row retains its ordered regions, crop, viewport, OCR dimensions, recognized lines, output, timing and stopping reason. This exposes an early scene stop as well as a completed unsuccessful cycle. `inference_ms` sums region OCR, diagnostic line reporting, classification and visual detection. It excludes crop and resize. `discovery_elapsed_ms` includes those sampling and reporting costs. Initial detector and primary model construction are separate. The embedded English fallback loads lazily, so the first attempted initialization is included in that region's inference measurement.

These are still-image measurements. They do not include native screen capture, new live frames, Reader scheduling, its freshness rejection, temporal combat tracking, song selection or physical audio playback. Neither still-image duration is a live discovery-latency or frame-rate measurement. The report's `--unseen` field records the operator's exposure declaration, not an automatic proof of independence.

## Final native validation and Reader delivery

[Workflow run 49165187599](https://github.com/HaytamElbouhmidi/Bardwidth/actions/runs/49165187599) passes both native jobs at final production source `44930e04329e558799cfe9e4f0df75f8f1654cbe`. The [final record](reader-final-0.19.0.json) preserves the exact source hashes, job IDs, unit counts and Reader observations.

| Platform | Unit tests passed | Failed | Ignored by the general unit run | Required Reader cases | Accepted observations |
| --- | ---: | ---: | ---: | ---: | ---: |
| Windows | 585 | 0 | 25 | 9 | 18 |
| Linux | 628 | 0 | 28 | 9 | 18 |

The separate required gates explicitly run the ignored Reader cases and packaged-model checks. Both native jobs also pass Clippy and their applicable package and integration gates. Windows validates the built full bundle and frozen v0.13 compatibility ZIP. Linux validates and installs its built portable archive in a disposable user directory, checks native capture and audio context, and renders the interface fixtures. These are concrete native CI checks, not a claim that every supported desktop or physical audio device was exercised.

The earlier [development Reader record](reader-development-0.19.0.json) remains attributed to source `a52c9f93a0039f82a135971755c31fd62e98f17e` and [run 49162830625](https://github.com/HaytamElbouhmidi/Bardwidth/actions/runs/49162830625). Its maximum accepted ages were 502.079 ms on Windows and 500.525 ms on Linux. That snapshot is retained separately rather than rewritten with the final source identifier.

Each test warms the actual asynchronous Reader and submits two observations with capture timestamps. The Dota discovery case expects Full `Unknown` followed by focused `Waiting`. Other positive cases require two accepted readings. The supplementary lobby requires two `Unknown` readings. Tests retain the 125 ms application polling interval and one inference in flight.

| Case | Expected output | Maximum capture-to-observation age, Windows | Maximum capture-to-observation age, Linux |
| --- | --- | ---: | ---: |
| Legacy League V7.20 top region | Waiting | 501.445 ms | 375.453 ms |
| Dota original bottom region | Waiting | 376.773 ms | 250.228 ms |
| VALORANT original center region | Waiting | 376.404 ms | 250.277 ms |
| VALORANT result preview 1 | Results | 627.258 ms | 500.542 ms |
| VALORANT result preview 2 | Results | 628.094 ms | 375.378 ms |
| Supplementary League frame 79 | Waiting | 501.523 ms | 375.339 ms |
| Dota Full to bottom discovery | Unknown, then Waiting | 626.654 ms | 500.454 ms |
| Rendered Final Lap control | RacePressure | 376.287 ms | 250.259 ms |
| Supplementary League frame 0 | Unknown | 376.306 ms | 250.244 ms |

These ages subtract each observation's own capture time. The maximum final ages are **628.094 ms on Windows** and **500.542 ms on Linux**. The JSON's `second_reading_ms` is measured from the first capture and includes the gap before the second capture. It must not be mistaken for the second observation's inference age. In the Dota discovery case, the first Waiting output arrives 1,253.248 ms after the first capture on Windows and 1,000.943 ms on Linux.

Lifecycle readings retain the **2,500 ms** acceptance limit. The 498 × 281 px League originals produce a 249 × 61 px top crop without upscaling. Their GIF, decoded RGB and canonical PNG hashes are verified. Both images come from one low-resolution clip with unknown native capture date and client build. They are supplementary same-session evidence, not two independent client observations. The rendered Final Lap fixture is a control, not publisher gameplay evidence.

Native operating-system execution validates the compiled Reader and its accepted ages on those runners. These Reader tests still receive supplied pixels. Their timings do not establish native screen-capture latency, current-client coverage, live UI behavior or audio transitions. Separate capture and audio integration gates do not turn the supplied-pixel Reader timings into live-game latency measurements.

## Visual and temporal component evidence

The [visual report](VISUAL-REPORT-0.19.0.md) and its [static record](visual-native-0.19.0.json) demonstrate the original Hades LowHealth and split Boss recoveries through both the original-image and 384 × 216 px paths. That component replay preserves all 35 controls and has no wrong visual scene assignment. Its timing observations overlapped compilation and are excluded from performance claims.

The [combat development record](combat-video-development-0.19.0.json) retains the genuine official Dota ability videos, all intermediate failures and the final scoped component checks. The final Lich Chain Frost replay produces Combat at 3.75 s, 4.00 s and 4.25 s, representing one confirmed damage event. The unchanged depleted meter does not renew the event. Reset-history and repeated-timestamp controls produce zero Combat decisions across all 65 final Axe and Lich observations.

Axe remains a genuine combat miss. Risk of Rain 2 remains ambiguous because extraction and identity do not establish the required damage reliably. The component harness passes 30 scoped tests, but it does not exercise native capture, automatic game identity, complete scene arbitration or playback. The same video examined during development is not a holdout, and three positive observations from one event are not three independent successes.

## Failed checks and repairs retained

The initial [Windows run 49162318072](https://github.com/HaytamElbouhmidi/Bardwidth/actions/runs/49162318072) failed `pinned_dictionaries_keep_the_model_class_indices` after checkout newline conversion changed the pinned dictionary bytes. The `.gitattributes` repair marks both dictionaries and embedded ONNX assets with `-text`. Exact SHA-256 checks remain in place. Neither a new checksum for converted text nor a disabled integrity test was used.

A local release-unit run also exposed a test-isolation failure. The queued-link fixture reused a process-ID temporary path whose previous synthetic backup remained after the primary file had gone. Production recovery correctly opened that state for recovery without writing over it. The fixture now uses a unique `TempDir`, retaining its assertions and avoiding deletion of a shared backup. This was temporary test-state contamination, not a reason to weaken library recovery.

Independent review of the later opposed-choice rule found a separate precedence issue: valid Accept and Refuse controls alongside an explicit Skip dialogue control could return Menu before the already-recognized Dialogue phase. The repair is restricted to the new choice path and preserves explicit Dialogue and Cinematic evidence. The final four corpus replays and successful native run include this guard. These repairs retain the model integrity checks, corpus labels, Reader freshness limits and required validation gates.

## Model and source integrity

| Component | Location | Bytes | SHA-256 |
| --- | --- | ---: | --- |
| Robert Knight text detector | `vision/text-detection.onnx` | 2,499,479 | `a917b23dbd9524b465df7e922641b3ff2981623df4ded5a0234004ef2fee7cfe` |
| Official PP-OCRv6 tiny primary recognizer | `vision/text-recognition.onnx` | 4,462,639 | `9ef676d6ed3c88256a2d92c640c44f25b0c40947e111b14b8be8f594091563e6` |
| Official English PP-OCRv5 fallback | Embedded from `assets/models/en-ppocrv5-rec.onnx` | 7,848,423 | `b5f833dfc5d0eb71da397b4efa06ebeee9b431b690a47d6af40d77d8eabc557f` |

The primary revision is `2612ab37152ae0a677521bae4e1e3d4fb4cf7c30`. The fallback revision is `3fafbc3b5dcf93dd72add9f48368be8a3a2cd33b`. Both upstream recognizers retain their original model bytes. The detector's validated in-memory shape specialization changes its permitted dimensions and crop endpoints while preserving learned tensors. The source file remains unchanged.

The primary dictionary hash is `c5cbe34ef40c29c4df07ed012bf96569cb69a2d2a01a07027e9f13cb832bd9cd`. The English dictionary hash is `e025a66d31f327ba0c232e03f407ae8d105e1e709e7ccb3f408aa778c24e70d6`. Dictionary ordering and bytes are part of the model contract. Packaging pins are recorded in [store-assets.json](../../windows/store-assets.json), with attribution and licenses in [THIRD-PARTY-NOTICES.md](../../THIRD-PARTY-NOTICES.md).

Every evaluation JSON additionally records source hashes for the main classifier, lifecycle, menu and queue rules, recognizer wrapper, line layout, sidebar mapping, capture geometry, detector specialization, visual modules and evaluator. A report belongs to those bytes. Merely changing its version label does not make it evidence for a later revision.

## Reproduction

Use the recorded source revision and the project's normal native build dependencies. Run from the repository root, keep downloaded media outside the checkout, and avoid concurrent builds or inference when collecting timings. The wrappers default to one RTen thread unless the environment explicitly overrides `RTEN_NUM_THREADS`.

```sh
python tools/gameplay/fetch.py --cache-dir ../bardwidth-gameplay-cache --models
python tools/gameplay/run.py --release --cache-dir ../bardwidth-gameplay-cache --report ../bardwidth-gameplay-cache/replay-full.json
python tools/gameplay/run.py --release --cache-dir ../bardwidth-gameplay-cache --discovery --report ../bardwidth-gameplay-cache/replay-discovery.json
```

These commands invoke `cargo test --release --locked` and record `release opt-level 2`. They do not add development-profile optimization overrides. The default report-generation test can complete while positive cases remain missed. `--strict` additionally fails on every missed or wrong scene. The retained positive misses therefore remain meaningful failures under strict evaluation.

For subsequent development replays of the original 24-image selection, omit `--unseen`:

```sh
python tools/gameplay/fetch.py --cache-dir ../bardwidth-first-selection --manifest tests/gameplay/fresh-corpus-0.19.0.json --models
python tools/gameplay/run.py --release --cache-dir ../bardwidth-first-selection --manifest tests/gameplay/fresh-corpus-0.19.0.json --discovery --report ../bardwidth-first-selection/replay-development.json
```

The independently frozen follow-up selection uses its own cache and manifest. `--unseen` is appropriate only for the recorded first evaluation made before its outputs are used in development:

```sh
python tools/gameplay/fetch.py --cache-dir ../bardwidth-followup-selection --manifest tests/gameplay/followup-corpus-0.19.0.json --models
python tools/gameplay/run.py --release --cache-dir ../bardwidth-followup-selection --manifest tests/gameplay/followup-corpus-0.19.0.json --discovery --unseen --report ../bardwidth-followup-selection/first-evaluation.json
```

For the native Reader cases, use CPython 3.12 x64 on the supported Windows or Linux CI environment and the pinned Pillow wheels:

```sh
python -m pip install --require-hashes --only-binary=:all: -r tools/gameplay/requirements-reader-ci.txt
python tools/gameplay/fetch_reader_fixtures.py --directory ../bardwidth-reader-frames
```

Set `BARDWIDTH_QUEUE_DIR` and `BARDWIDTH_LEAGUE_LEGACY_DIR` to that verified frame directory, `BARDWIDTH_TEST_VISION_DIR` to the model directory and `RTEN_NUM_THREADS=1`. Then run:

```sh
cargo test --release --locked warmed_reader_ -- --ignored --nocapture --test-threads=1
```

The fixture fetcher verifies five original images and two deterministic GIF extractions. It serializes the shared GIF source and leaves independent image downloads parallel. Preserve the complete native output and its nonzero test count, including failed sequences. Screenshots and videos remain copyrighted source media and are not committed or embedded in the diagnostic logs.
