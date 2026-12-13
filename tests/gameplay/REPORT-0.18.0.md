# Recognition configuration and delivery findings

Version 0.18.0

Haytam Elbouhmidi, Mechanical Engineer

## Report status

**Development diagnostic, pending the final source replay.** The paired JSON records below were completed before the final queue-parser review. Their embedded queue-classifier hash is `3b196108c79467b527b8bba71541e0e1776e21eb76d469c850d14732d4767470`. Subsequent queue runs exposed two OCR tokenization cases that are being corrected separately. The figures below describe that recorded source snapshot and are provisional for the v0.18.0 release. They will be refreshed only from complete reports generated after the source is frozen. The current JSON records are not relabeled as final-source measurements.

## Paired configuration findings

I compared two configurations of the current classifier on the same 54 verified source images. The original detector and former landscape capture preset recognize **2 of 19 positive scenes**. The specialized detector, weight prepacking and current capture preset recognize **6 of 19**. All four added matches are SuperTuxKart menus. Both configurations produce **0 false scene triggers among 35 controls**, with no wrong scene assigned to a positive example. Thirteen positive scenes remain misses.

The conventional median timed pass decreases from **1263.5 ms to 1042.0 ms** on this evaluation host. The upper tail increases. Nearest-rank p95 rises from **1882 ms to 2429 ms**, and the maximum rises from **2508 ms to 3254 ms**. These observations support a narrower menu-recognition improvement and a lower median for this paired run. They do not establish uniformly lower latency, recognition of every supported situation, or broad live-game accuracy.

The complete observations, OCR text, dimensions and source hashes are preserved in [paired-baseline-0.18.0.json](paired-baseline-0.18.0.json) and [paired-optimized-0.18.0.json](paired-optimized-0.18.0.json).

## What this comparison measures

Both development runs use the same v0.18.0 application test binary, the recorded OCR normalization and scene classifiers, and the original corpus labels. Baseline mode selects the original model configuration and former ordinary landscape sampling preset inside that same binary. It does not run a frozen v0.17.1 or earlier executable.

| Configuration | Baseline mode | Optimized mode |
| --- | --- | --- |
| Classifiers and expected labels | Recorded development snapshot | Same recorded development snapshot |
| Detector input, NCHW | `[1, 1, 800, 600]` | `[1, 1, 384, 640]` |
| Ordinary landscape OCR capture | 384 × 216 px | 640 × 360 px |
| Weight prepacking | Disabled | Enabled |
| Original model file bytes | Pinned detector and recognizer | Same pinned detector and recognizer |
| Diagnostic size or scale override | None | None |
| OCR inference threads | 1 | 1 |
| Build profile | Test profile, OCR dependencies optimized at level 2 | Same binary and profile |

Detector dimensions are height before width. Capture dimensions are width before height. All 54 source images use the ordinary landscape preset in these reports. The implementation retains the other aspect-ratio presets, but this set does not measure them.

The detector adaptation changes the in-memory input and output spatial dimensions and twelve corresponding INT64 crop endpoints. Learned weights, biases and operator attributes remain unchanged. The source model files are verified before adaptation and remain unmodified on disk. The recognizer remains unchanged. The [adapter](../../src/game_text/detector_model.rs) and [third-party notices](../../THIRD-PARTY-NOTICES.md) record the change and its attribution.

The three configuration changes are evaluated together. This comparison does not isolate the contribution of capture resolution, detector dimensions or weight prepacking. The original configuration ran first and the optimized configuration ran second, with no other local build or inference work running during either pass. Each image has one recorded timing per configuration. The same-binary and no-concurrency conditions come from the recorded run procedure. The JSON files preserve matching embedded source hashes and settings, but do not contain a whole-binary digest or process inventory. The host remains shared, so these are measured observations rather than a hardware-independent performance guarantee.

## Identical inputs and unchanged expectations

The selected manifest is [corpus-0.16.0.json](corpus-0.16.0.json), SHA-256:

```text
45d97bf767f1215293f5f4300400e0b0d3136b8b1a1948dd433ae800969dff92
```

It contains 54 distinct image hashes across 11 game titles. Both reports contain all 54 IDs in the same order, with identical expected labels, game identities and historical split labels. The evaluator verifies each file against its manifest SHA-256 before decoding. All embedded classifier, adapter, profile, capture-geometry, evaluator, visual-cue and original-model hashes also match between the two reports.

The manifest retains the 52 historical image files and the two separately named SuperTuxKart replacements introduced in v0.16.0. No image replacement or expected-label change was made for this comparison. Earlier reports remain intact.

These images and their previous failures were inspected during development. The manifest's calibration and evaluation labels record their earlier provenance. They do not make this an untouched holdout for v0.18.0. The controls check false event triggers on their recorded scenes. Correct abstention is not evidence that the application recognized exploration, ordinary gameplay or the full game state.

## Recognition by category

| Expected situation | Positive images | Baseline matches | Optimized matches | Remaining optimized misses |
| --- | ---: | ---: | ---: | ---: |
| Menu | 9 | 2 | 6 | 3 |
| Boss | 2 | 0 | 0 | 2 |
| Combat | 3 | 0 | 0 | 3 |
| Defeat | 1 | 0 | 0 | 1 |
| Loading | 1 | 0 | 0 | 1 |
| LowHealth | 1 | 0 | 0 | 1 |
| Victory | 1 | 0 | 0 | 1 |
| Waiting | 1 | 0 | 0 | 1 |
| **Total positives** | **19** | **2** | **6** | **13** |

| Control or error measure | Baseline | Optimized |
| --- | ---: | ---: |
| Correct abstentions on controls | 35 / 35 | 35 / 35 |
| False scene triggers on controls | 0 / 35 | 0 / 35 |
| Wrong scene assigned to a positive image | 0 / 19 | 0 / 19 |

The four changed predictions are:

| Image ID | Original expected label | Baseline result | Optimized result | Baseline timed pass | Optimized timed pass |
| --- | --- | --- | --- | ---: | ---: |
| `stk-gui-0` | Menu | Abstain | Menu | 1404 ms | 1064 ms |
| `stk-gui-1-2026-12-13` | Menu | Abstain | Menu | 2407 ms | 2396 ms |
| `stk-gui-2` | Menu | Abstain | Menu | 1705 ms | 1245 ms |
| `stk-gui-5` | Menu | Abstain | Menu | 1437 ms | 938 ms |

The other 50 predicted labels are unchanged. Both previously recognized menu images remain matches. All six recognized positives are now from the inspected SuperTuxKart menu set. The other three menu positives, the broad-corpus VALORANT queue preview, the two boss examples, the three combat examples and the remaining lifecycle examples still abstain. Human-visible positive expectations remain misses even when the detector has no supported cue for them.

## Per-frame time and freshness

The [evaluator](evaluator.rs) starts the timed pass after file verification, image decoding and capture-size resizing. The recorded duration includes OCR, text normalization and classification, and the visual-cue check. It excludes model loading, native screen capture, asynchronous Reader scheduling, the UI and audio playback. It does not apply the Reader's freshness acceptance gate.

| Measure | Baseline | Optimized |
| --- | ---: | ---: |
| Timed observations | 54 | 54 |
| Median | 1263.5 ms | 1042.0 ms |
| Nearest-rank p95 | 1882 ms | 2429 ms |
| Minimum | 888 ms | 643 ms |
| Maximum | 2508 ms | 3254 ms |
| Observations exceeding 2500 ms | 1 | 2 |
| Model loading, measured separately once | 201 ms | 207 ms |

For 54 observations, the median is the mean of sorted values 27 and 28. Those values are 1263 and 1264 ms for baseline, and 1026 and 1058 ms for optimized. The p95 uses the nearest-rank definition, sorted value `ceil(0.95 × 54)`, which is value 52. An upper-middle observation is not used as the even-sample median.

The two optimized observations above 2500 ms are the VALORANT defeat and loading previews, at 3254 and 2745 ms. Both remain misses. Even among recognized menus, `stk-gui-3` takes 2223 ms in the optimized pass compared with 1864 ms in baseline. These rows prevent a claim that every image became faster.

The [Reader](../../src/game_text/reader.rs) continues to measure result age from the source capture. Lifecycle and interruption results must arrive within 2500 ms, while other results have a 4000 ms limit. A correct single-frame menu prediction at 2396 ms does not by itself prove that the complete asynchronous path can deliver it inside the lifecycle limit. Model loading completes before the Reader accepts a frame. It delays readiness for the first capture, without consuming the result-age budget of a later frame. The source capture timestamp and subsequent delivery path determine result age. Native capture, scheduling and polling are outside this evaluator's timed pass. The row counts above 2500 ms are descriptive timing counts, not measured Reader rejection counts.

## Queue and asynchronous Reader delivery

The v0.18.0 queue screenshot and asynchronous Reader runs are being recorded separately. This draft does not treat a single-frame prediction, a historical Reader result or a test timeout as a new accepted-delivery measurement. The completed records and their exact source-image provenance will be added here before this report is finalized.

## Reproduction and provenance

Run the two configurations sequentially with the same verified image and model cache:

```sh
python tools/gameplay/run.py --cache-dir ../bardwidth-gameplay-cache \
  --baseline --report tests/gameplay/paired-baseline-0.18.0.json
python tools/gameplay/run.py --cache-dir ../bardwidth-gameplay-cache \
  --report tests/gameplay/paired-optimized-0.18.0.json
```

The [evaluation guide](../../tools/gameplay/README.md) records dependency optimization, model paths, capture modes and the separate queue and Reader commands. Source images remain outside the repository. Their public availability does not establish permission to redistribute them.

| Paired report | SHA-256 of the recorded JSON |
| --- | --- |
| `paired-baseline-0.18.0.json` | `3e4142badc539084581eb5557e7832e174248749e3a45b403bafa8ac27cd4b44` |
| `paired-optimized-0.18.0.json` | `77bdbcd22b48989e912797e239c0e99448022f8bb50e9ed31ee9a6b8fc80a3cb` |

The source hashes inside each JSON identify the compiled recognition configuration. This report does not rewrite historical evidence to look like a replay of different source.

## Evidence limits

The measured gain is four additional menu matches on inspected development images. Thirteen of the 19 positive scenes remain unrecognized. Zero false triggers in 35 controls does not establish a universal false-trigger rate. These static observations do not measure current native League clients, other languages, unfamiliar HUDs, live occlusion and monitor changes, sustained gameplay sequences, playback decisions or coverage across the Steam catalog.

The unchanged [v0.16.0 report](REPORT-0.16.0.md) retains the earlier resolution experiment, queue misses and failed Reader attempts. Those results remain separate from this current-classifier configuration comparison.
