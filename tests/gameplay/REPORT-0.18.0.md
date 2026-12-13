# Recognition configuration and delivery findings

Version 0.18.0

Haytam Elbouhmidi, Mechanical Engineer

## Final-source scope

The paired reports and seven queue configurations use the final queue-classifier hash `08047ef1178cab81b94b114c35db33f94ca288985fb1ce88c1379dba0d7ccc15`. Their exact commands, binary and source hashes, input identities and recorded outcomes are retained in [execution-0.18.0.json](execution-0.18.0.json). The local Reader record preserves the initial failure and both later repeats. The development CI evidence is identified separately by its commit and build profile.

## Paired configuration findings

I compared two configurations of the current classifier on the same 54 verified source images. The original detector and former landscape capture preset recognize **2 of 19 positive scenes**. The specialized detector, weight prepacking and current capture preset recognize **6 of 19**. All four added matches are SuperTuxKart menus. Both configurations produce **0 false scene triggers among 35 controls**, with no wrong scene assigned to a positive example. Thirteen positive scenes remain misses.

The conventional median timed pass decreases from **1406 ms to 1260 ms** on this evaluation host. The upper tail increases. Nearest-rank p95 rises from **2120 ms to 2852 ms**, and the maximum rises from **2909 ms to 8724 ms**. These observations support a narrower menu-recognition improvement and a lower median for this paired run. They do not establish uniformly lower latency, recognition of every supported situation, or broad live-game accuracy.

The complete observations, OCR text, dimensions and source hashes are preserved in [paired-baseline-0.18.0.json](paired-baseline-0.18.0.json) and [paired-optimized-0.18.0.json](paired-optimized-0.18.0.json).

## What this comparison measures

Both final runs use the same v0.18.0 application test binary, the recorded OCR normalization and scene classifiers, and the original corpus labels. Baseline mode selects the original model configuration and former ordinary landscape sampling preset inside that same binary. It does not run a frozen v0.17.1 or earlier executable.

| Configuration | Baseline mode | Optimized mode |
| --- | --- | --- |
| Classifiers and expected labels | Final recorded source snapshot | Same final recorded source snapshot |
| Detector input, NCHW | `[1, 1, 800, 600]` | `[1, 1, 384, 640]` |
| Ordinary landscape OCR capture | 384 × 216 px | 640 × 360 px |
| Weight prepacking | Disabled | Enabled |
| Original model file bytes | Pinned detector and recognizer | Same pinned detector and recognizer |
| Diagnostic size or scale override | None | None |
| OCR inference threads | 1 | 1 |
| Build profile | Test profile, OCR dependencies optimized at level 2 | Same binary and profile |

Detector dimensions are height before width. Capture dimensions are width before height. All 54 source images use the ordinary landscape preset in these reports. The implementation retains the other aspect-ratio presets, but this set does not measure them.

The detector adaptation changes the in-memory input and output spatial dimensions and twelve corresponding INT64 crop endpoints. Learned weights, biases and operator attributes remain unchanged. The source model files are verified before adaptation and remain unmodified on disk. The recognizer remains unchanged. The [adapter](../../src/game_text/detector_model.rs) and [third-party notices](../../THIRD-PARTY-NOTICES.md) record the change and its attribution.

The three configuration changes are evaluated together. This comparison does not isolate the contribution of capture resolution, detector dimensions or weight prepacking. The original configuration ran first and the optimized configuration ran second, with no other local build or inference work running during either pass. Each image has one recorded timing per configuration. The same-binary and no-concurrency conditions come from the recorded run procedure. The paired JSON files preserve matching embedded source hashes and settings. The execution record adds the binary digest, exact invocations and raw-log hashes. It does not claim a process inventory that excludes all other local work. The host remains shared, so these are measured observations rather than a hardware-independent performance guarantee.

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
| `stk-gui-0` | Menu | Abstain | Menu | 1739 ms | 1667 ms |
| `stk-gui-1-2026-12-13` | Menu | Abstain | Menu | 2909 ms | 2995 ms |
| `stk-gui-2` | Menu | Abstain | Menu | 1551 ms | 2441 ms |
| `stk-gui-5` | Menu | Abstain | Menu | 1607 ms | 1852 ms |

The other 50 predicted labels are unchanged. Both previously recognized menu images remain matches. All six recognized positives are now from the inspected SuperTuxKart menu set. The other three menu positives, the broad-corpus VALORANT queue preview, the two boss examples, the three combat examples and the remaining lifecycle examples still abstain. Human-visible positive expectations remain misses even when the detector has no supported cue for them.

## Per-frame time and freshness

The [evaluator](evaluator.rs) starts the timed pass after file verification, image decoding and capture-size resizing. The recorded duration includes OCR, text normalization and classification, and the visual-cue check. It excludes model loading, native screen capture, asynchronous Reader scheduling, the UI and audio playback. It does not apply the Reader's freshness acceptance gate.

| Measure | Baseline | Optimized |
| --- | ---: | ---: |
| Timed observations | 54 | 54 |
| Median | 1406 ms | 1260 ms |
| Nearest-rank p95 | 2120 ms | 2852 ms |
| Minimum | 948 ms | 491 ms |
| Maximum | 2909 ms | 8724 ms |
| Observations exceeding 2500 ms | 2 | 5 |
| Observations exceeding 4000 ms | 0 | 1 |
| Model loading, measured separately once | 315 ms | 326 ms |

For 54 observations, the median is the mean of sorted values 27 and 28. Those values are 1406 and 1406 ms for baseline, and 1237 and 1283 ms for optimized. The p95 uses the nearest-rank definition, sorted value `ceil(0.95 × 54)`, which is value 52. An upper-middle observation is not used as the even-sample median.

The optimized maximum of **8724 ms** occurs on `valorant-interface-4`, the loading preview, which still abstains. This outlier is retained in the report. Its duration exceeds both runtime result-age limits. The observed upper tail prevents a claim that the optimized configuration makes every image faster or reliably meets a capture-to-result deadline on this host.

Two recognized optimized menus also exceed 2500 ms: `stk-gui-1-2026-12-13` at 2995 ms and `stk-gui-3` at 2852 ms. The latter was already recognized in baseline at 2120 ms. The six raw menu matches therefore do not establish six fresh accepted Reader results.

The [Reader](../../src/game_text/reader.rs) continues to measure result age from the source capture. Lifecycle and interruption results must arrive within 2500 ms, while other results have a 4000 ms limit. If those menu results reached the Reader with the same ages as these timed passes, the unchanged lifecycle gate would reject them. This evaluator does not perform that acceptance step, so its duration counts are not measured Reader rejection counts.

Model loading completes before the Reader accepts a frame. It delays readiness for the first capture, without consuming the result-age budget of a later frame. The source capture timestamp and subsequent delivery path determine result age. Native capture, scheduling and polling are outside this evaluator's timed pass. The separate Reader measurements below directly exercise acceptance for their own supplied-pixel cases.

## Final queue screenshot observations

The seven queue runs use the corrected parser, production crop geometry, one inference thread and the same optimized test binary. Original file hashes and expectations are preserved. The [Dota manifest](queue-corpus.json), [centered shooter manifest](shooter-queue-corpus-0.18.0.json), [supplementary League manifest](league-queue-corpus-0.16.0.json) and [legacy League manifest](league-legacy-corpus-0.16.0.json) keep the source provenance separate.

| Image set and production region | Waiting matches | False queue phases on controls | Median OCR and classification | Recorded range |
| --- | ---: | ---: | ---: | --- |
| [Dota, full frame](dota-queue-full-0.18.0.json) | 0 / 4 | 0 / 5 | 1475 ms | 882 to 2018 ms |
| [Dota, bottom right](dota-queue-bottom-0.18.0.json) | 4 / 4 | 0 / 5 | 943 ms | 732 to 2277 ms |
| [VALORANT preview, top center](shooter-queue-center-0.18.0.json) | 1 / 1 | 0 / 4 | 744 ms | 588 to 1049 ms |
| [Legacy League preview, top right](league-legacy-top-0.18.0.json) | 1 / 1 | No controls | 1194 ms | One observation |
| [Supplementary League clip, full frame](league-queue-full-0.18.0.json) | 0 / 1 | 0 / 1 | 1897 ms | 1680 to 2114 ms |
| [Supplementary League clip, bottom right](league-queue-bottom-0.18.0.json) | 0 / 1 | 0 / 1 | 861 ms | 534 to 1188 ms |
| [Supplementary League clip, top right](league-queue-top-0.18.0.json) | 0 / 1 | 0 / 1 | 759.5 ms | 710 to 809 ms |

The Dota bottom-right pass recognizes the same four original player screenshots while the full-frame pass still misses all four. Their focused positive samples are 640 × 176, 640 × 176, 640 × 159 and 640 × 194 px. The focused pass checks the five existing gameplay controls for any false Waiting, ReadyCheck or Selection phase.

The centered shooter pass recognizes one original VALORANT interface preview with an explicit Searching status and elapsed clock. It rejects a queue phase on the other four original previews. Its sample is 640 × 158 px. These are inspected interface previews, including the same Waiting image used in the broad corpus, rather than a new recording of the current client.

Two bounded OCR tokenization cases surfaced during this work. A close glyph appended to Dota's queue status was read as a separate `3`, and the shooter clock included an isolated `x` before its digits. The final [queue parser](../../src/game_text/queue.rs) handles those forms with the existing genre, status, clock and position checks. Adversarial supplied-text regressions remain separate from the original-image measurements.

The successful legacy League image is a designer preview visibly labeled V7.20. It has no negative controls in its separate manifest. The 498 × 281 px supplementary League clip remains a miss in all three regions. Its lobby and queue frames come from one public upload with an unknown native capture date and client build. Success on the legacy preview does not convert that low-resolution miss into a pass or establish current League client coverage.

These rows reuse images across regions, and the VALORANT previews overlap the broad corpus. They must not be summed into an independent-image accuracy estimate. Queue timings begin after image decoding, crop selection and resizing. They cover OCR and classification, without native capture, asynchronous scheduling, temporal acceptance or playback.

## Actual asynchronous Reader delivery

The [Reader record](reader-test-profile-0.18.0.json) preserves three local attempts, including their complete raw logs, SHA-256 values and exact timing objects. All attempts keep the 2500 ms lifecycle limit, 4000 ms other-result limit, one in-flight frame, source-capture timestamps and 125 ms polling. Supplied pixels pass through the actual asynchronous worker and result-age acceptance logic.

The initial all-five run passed four cases and failed the legacy League sequence at the 20 s test deadline. Its log does not identify partial or age-rejected observations. That failure is retained. It is not a measured 20 s inference time, and the cause of the first failure was not established from that log.

A subsequent isolated legacy run added test-only completion tracing without changing production behavior. It passed both expected readings, with traced capture ages of 1504 and 1506 ms and inference times of 1435 and 1475 ms. The final all-five replay then passed all five cases, and all ten traced readings were accepted. These successful repeats do not erase the initial failure or prove that every host will meet the same timing.

### Final serial replay

| Supplied-pixel case | Expected sequence | First observation after first capture | Second observation after first capture | Second observation's own capture age |
| --- | --- | ---: | ---: | ---: |
| Original legacy League V7.20 preview, top right | Waiting, Waiting | 2132.3 ms | 4015.4 ms | 1757.9 ms |
| Original Dota queue screenshot, bottom right | Waiting, Waiting | 1126.9 ms | 3133.5 ms | 1379.3 ms |
| Original VALORANT queue preview, top center | Waiting, Waiting | 876.6 ms | 2129.1 ms | 751.8 ms |
| Original Dota screenshot, full frame then bottom right | Unknown, Waiting | 1631.9 ms | 3267.5 ms | 1260.0 ms |
| Rendered Final Lap control at 640 × 360 px | RacePressure, RacePressure | 628.1 ms | 1507.3 ms | 627.8 ms |

Model loading completes before the Reader accepts its first frame. In this final run it took 251.7 to 462.1 ms across the five cases, separately from the table's capture-relative times. The exact values remain in the JSON record.

The Dota discovery case first receives a full-frame Unknown result. It submits the focused frame 2007.5 ms after the first capture and receives Waiting at 3267.5 ms. The accepted focused result is about 1260.0 ms old relative to its own capture. The full discovery interval can exceed 2500 ms while the focused result still satisfies its capture-relative freshness gate.

Each passing case checks both expected outputs, original viewport mapping and exact capture identity. The rendered Final Lap case is a generated timing control, not real-game validation. The other repeated observations reuse their original screenshots. These tests do not time native Windows, X11 or Wayland capture, monitor selection, occlusion handling, UI rendering, music selection or audio transitions. They also do not replay sustained changing gameplay.

The same test-profile binary and one inference thread were used for the final queue and Reader recordings, without concurrent local builds or inference during measurement. Other lightweight local work and remote CI were not excluded, and the host was shared. Release-profile CI results are separate evidence and are not substituted for these local attempts.

## Separate development CI evidence

[Development workflow 49138434970](https://github.com/HaytamElbouhmidi/Bardwidth/actions/runs/49138434970) completed successfully for commit `c9f57d53c308a2331de05d6dfbff38ed1a5f3b8e`. Its Ubuntu 22.04 and Windows jobs each passed the five required Reader cases in the release profile with one inference thread. These are separate runner measurements, not a controlled speed comparison against the local test profile and not a record of the final release publication workflow.

The five-case step records these first and second observation times, both measured from the first capture:

| Supplied-pixel case | Ubuntu release profile, first / second | Windows release profile, first / second |
| --- | ---: | ---: |
| Legacy League, top right | 625.8 / 1626.5 ms | 752.7 / 1880.3 ms |
| Dota, bottom right | 625.5 / 1501.1 ms | 626.7 / 1629.4 ms |
| VALORANT preview, top center | 375.3 / 1125.8 ms | 376.0 / 1253.3 ms |
| Dota, full to bottom discovery | 875.7 / 1876.5 ms | 1003.1 / 2130.8 ms |
| Rendered Final Lap control | 250.3 / 1000.8 ms | 376.7 / 1129.5 ms |

Each platform also ran a separate packaged-model Final Lap check earlier in the job. That duplicate fixture is retained in the execution record, but is not counted as a sixth independent Reader case. The original-image inputs remain development fixtures, including a legacy League design preview and the older VALORANT interface preview.

The Linux job passed 554 unit tests with 21 intentional ignores, the native X11, PulseAudio and UI checks, the strict Rust validator on the actual built Linux archive, and all 11 installer tests with that archive. The Windows job passed 511 unit tests with 18 intentional ignores before its packaged-model and required Reader checks. The [execution record](execution-0.18.0.json) embeds the exact CI Reader objects, job IDs and development commit separately from the local attempts. The earlier local legacy timeout remains visible.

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
| `paired-baseline-0.18.0.json` | `b959301a9d29cc8bd38e46cbbc22db393d1aeca26bcecb830246da5f4147fbcd` |
| `paired-optimized-0.18.0.json` | `69ba8ba5d643427f12beadeaf47b2bb526fd30845ec3cafacfa4194c91e920e1` |

The source hashes inside each JSON identify the compiled recognition configuration. This report does not rewrite historical evidence to look like a replay of different source.

## Evidence limits

The measured gain is four additional menu matches on inspected development images. Thirteen of the 19 positive scenes remain unrecognized. Zero false triggers in 35 controls does not establish a universal false-trigger rate. These static observations do not measure current native League clients, other languages, unfamiliar HUDs, live occlusion and monitor changes, sustained gameplay sequences, playback decisions or coverage across the Steam catalog.

The unchanged [v0.16.0 report](REPORT-0.16.0.md) retains the earlier resolution experiment, queue misses and failed Reader attempts. Those results remain separate from this current-classifier configuration comparison.
