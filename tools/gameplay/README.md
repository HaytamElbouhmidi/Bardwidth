# Gameplay recognition evaluation

Version 0.19.0

Haytam Elbouhmidi, Mechanical Engineer

I use this corpus to measure what the built-in detector reads from real publisher screenshots and to retain its misses as visible engineering work. These results do not establish reliable scene recognition across the supported game catalog.

The source images and downloaded external OCR models stay outside the repository. The pinned English fallback model is embedded from `assets/models/en-ppocrv5-rec.onnx`. The manifest records an HTTPS source, publisher page, SHA-256, genre, expected output, label reason, and calibration or evaluation split for each frame. It includes game screenshots, developer menu screenshots, and clearly identified interface previews. No synthetic bars or title metadata are counted as real gameplay validation.

## Run the evaluation

Install the project's normal Rust build dependencies first. On Linux, that includes the audio, windowing, PipeWire, and Clang development packages required by the application. Python 3.9 or later is sufficient for the helper scripts.

Run from the repository root. Choose a cache path outside the checkout.

```sh
python tools/gameplay/fetch.py --cache-dir ../bardwidth-gameplay-cache --models
python tools/gameplay/run.py --cache-dir ../bardwidth-gameplay-cache --report tests/gameplay/local-results.json
```

The fetcher verifies every downloaded file against its recorded hash. Changed, oversized or unavailable sources fail verification while independent valid downloads finish. It exits with a failure if any requested input cannot be verified. It does not use account cookies. Downloaded images remain copyrighted by their respective owners. Their presence on a public publisher page does not establish a redistribution license.

The default input set is [corpus-0.16.0.json](../../tests/gameplay/corpus-0.16.0.json). It preserves 52 original byte-identical inputs and introduces two separately named SuperTuxKart PNG replacements after the publisher URLs stopped returning the old bytes. Each replacement was visually reviewed, keeps the previous image hash and has a separate label review record. The original `corpus.json` and historical reports are unchanged. Pass `--manifest tests/gameplay/corpus.json` to request the historical set. Comparing code versions on different image bytes is not a valid before-and-after measurement.

The runner compiles the complete application crate and explicitly runs its ignored `publisher_gameplay_corpus` test. By default, the OCR and numeric dependencies use optimization level 2 while the application keeps its test profile. It requests one OCR inference thread by default. Existing `RTEN_NUM_THREADS` settings take precedence. This runner does not use the earlier stand-alone recognition harness.

Use `--release` to reproduce results with the application's release profile at optimization level 2. The runner invokes `cargo test --release --locked`, adds no development-profile optimization overrides, and records `build_profile` as `release opt-level 2`. The default remains unchanged when the flag is omitted. A release-profile single-`Full` evaluation is:

```sh
python tools/gameplay/run.py --release --cache-dir ../bardwidth-gameplay-cache --report tests/gameplay/local-full-release.json
```

For an existing model installation, pass `--models-dir /path/to/vision`. Use `--filter stk-gui` to examine only the SuperTuxKart fixtures. The report contains the recognized text and normalized bounding boxes as well as the detector result. Coordinates use thousandths of the visible game viewport.

Use `--size 640x360` for an explicitly labeled full-frame resolution diagnostic. This does not change runtime capture settings. The report records diagnostic dimensions and the selected manifest hash.

```sh
python tools/gameplay/run.py --cache-dir ../bardwidth-gameplay-cache --report tests/gameplay/strict-results.json --strict
```

The default evaluation test succeeds when it can load the verified inputs and generate a report. It does **not** claim every scene was recognized. `--strict` additionally fails on every positive miss or false trigger. The checked-in corpus currently contains known positive misses, so strict mode is expected to fail.

## Matchmaking queue evaluation

The separate [queue manifest](../../tests/gameplay/queue-corpus.json) contains four original player screenshots attached to Valve's public Dota 2 issue tracker and five publisher gameplay controls from the existing corpus. The four queue images are development examples used to refine OCR handling. The manifest distinguishes those player images from publisher screenshots and retains the original source page, asset URL and SHA-256 for every image.

Use the same release OCR models as the main corpus. The queue helper can retrieve its public source images with `--fetch`. It uses the existing bounded, hash-verified downloader and stores the images outside the repository.

```sh
python tools/gameplay/evaluate_queue.py --fetch --frames-dir ../bardwidth-gameplay-cache/queue-frames --models-dir ../bardwidth-gameplay-cache/vision --region full --report tests/gameplay/local-queue-full.json
python tools/gameplay/evaluate_queue.py --frames-dir ../bardwidth-gameplay-cache/queue-frames --models-dir ../bardwidth-gameplay-cache/vision --region bottom --report tests/gameplay/local-queue-bottom.json
python tools/gameplay/evaluate_queue.py --frames-dir ../bardwidth-gameplay-cache/queue-frames --models-dir ../bardwidth-gameplay-cache/vision --region top --report tests/gameplay/local-queue-top.json
```

The queue runner accepts the same `--release` flag and records the same build-profile field. For example:

```sh
python tools/gameplay/evaluate_queue.py --release --frames-dir ../bardwidth-gameplay-cache/queue-frames --models-dir ../bardwidth-gameplay-cache/vision --region bottom --report tests/gameplay/local-queue-bottom-release.json
```

Each mode uses production `text_sample_geometry` and the same region-aware OCR classifier as the application. A focused pass samples the original screenshot before resizing. Coordinates are restored to the original viewport before applying the queue rules. The bottom region spans 50 to 100 percent of the width and 78 to 100 percent of the height. The top region spans 50 to 100 percent of the width and 0 to 22 percent of the height. The center region spans 25 to 75 percent of the width and 0 to 22 percent of the height. Focused samples preserve aspect ratio, stay within 640 by 216 pixels, and do not upscale.

Partial regions can return `Waiting`, `ReadyCheck`, `Selection` or `Unknown`. Each accepted phase still needs its specific status, geometry and supporting controls. They cannot establish another gameplay situation from an isolated caption. Full frames retain the normal scene classifier. The queue evaluator fails if any queue-control image produces any of those three queue phases. Positive misses remain visible in the report's `positive_matches` and individual rows.

The [centered shooter manifest](../../tests/gameplay/shooter-queue-corpus-0.18.0.json) reuses the five original VALORANT interface previews. One shows an explicit searching status and elapsed clock at the top center. The other four are queue controls, with their original full-scene labels retained in the manifest. These are development fixtures inspected while adding the center crop and its compact status rule. They do not establish current-client or live-game coverage.

```sh
python tools/gameplay/evaluate_queue.py --fetch --manifest tests/gameplay/shooter-queue-corpus-0.18.0.json --frames-dir ../bardwidth-gameplay-cache/frames --models-dir ../bardwidth-gameplay-cache/vision --region center --report tests/gameplay/local-shooter-queue-center.json
```

The ignored Reader test below requires two accepted `Waiting` observations from that unchanged original image. It uses production center-region sampling, original viewport coordinates and the normal lifecycle freshness limit. Its results concern asynchronous delivery from retained pixels.

```sh
BARDWIDTH_QUEUE_DIR=../bardwidth-gameplay-cache/frames \
BARDWIDTH_TEST_VISION_DIR=../bardwidth-gameplay-cache/vision \
RTEN_NUM_THREADS=1 cargo test --release --locked \
  warmed_reader_confirms_recorded_shooter_queue_with_original_viewport \
  -- --ignored --nocapture --test-threads=1
```

The [v0.16 capture and recognition findings](../../tests/gameplay/REPORT-0.16.0.md) separate raw screenshot recognition from accepted Reader delivery and preserve the earlier supplementary League queue miss. In v0.19, that same queue frame and its lobby control have separate required Reader cases with original pixels and freshness checks. They remain low-resolution evidence from one session and do not validate a current native League client. The [v0.15 lifecycle findings](../../tests/gameplay/REPORT-0.15.0.md), [v0.14.1 queue findings](../../tests/gameplay/QUEUE-0.14.1.md) and all earlier reports remain unchanged.

The two ignored Reader tests named `warmed_reader_discovers_recorded_queue_after_full_scan` and `warmed_reader_confirms_recorded_queue_with_original_viewport` exercise actual asynchronous delivery and result-age acceptance. Set `BARDWIDTH_QUEUE_DIR` and `BARDWIDTH_TEST_VISION_DIR` to the same verified inputs and use `RTEN_NUM_THREADS=1`. The following command runs those two Dota tests in the release profile. The complete nine-case procedure appears below.

```sh
BARDWIDTH_QUEUE_DIR=../bardwidth-gameplay-cache/queue-frames \
BARDWIDTH_TEST_VISION_DIR=../bardwidth-gameplay-cache/vision \
RTEN_NUM_THREADS=1 cargo test --release --locked \
  recorded_queue_ -- --ignored --nocapture --test-threads=1
```

These tests measure model warmup, capture-relative inference and Reader scheduling using supplied pixels. They do not time native screen capture, monitor selection, the UI or audio playback.

## Supplementary League client evidence

The [League manifest](../../tests/gameplay/league-queue-corpus-0.16.0.json) contains a pre-click lobby control and a visible queue frame from one public client GIF uploaded in May 2026. It is a separate set from the four Dota queue examples. The upload date is known, while the native capture date and client build are unknown. The available source is only 498 by 281 pixels. These observations do not validate a user's current native client layout or different languages.

GIF extraction requires Pillow, installed with `python -m pip install Pillow`. The fetcher verifies the complete original GIF hash, decodes the recorded frame index, checks the exact RGB pixel hash and writes a deterministic PNG. It performs no crop, resize, sharpening or text replacement during extraction.

```sh
python tools/gameplay/evaluate_queue.py --fetch --manifest tests/gameplay/league-queue-corpus-0.16.0.json --frames-dir ../bardwidth-gameplay-cache/league-queue-frames --models-dir ../bardwidth-gameplay-cache/vision --region top --report tests/gameplay/local-league-queue-top.json
```

Repeat with `--region full` and `--region bottom` to compare the same original pixels. Both observations come from the same short clip and are not independent sessions.

A separate [legacy League preview](../../tests/gameplay/league-legacy-corpus-0.16.0.json) preserves a designer's original 1280 by 720 image with visible client version V7.20. Its top crop supplies the status and clock, with an adjacent icon on the clock's OCR line. A narrow timer rule now recognizes that unchanged image, while the missing-colon, prose, button, genre and layout exclusions remain. The [report](../../tests/gameplay/REPORT-0.16.0.md#separate-legacy-league-preview) retains the before and after evidence. This is not current-client validation and is not merged into the Dota count.

The separate legacy Reader test uses this exact original PNG and production top-region geometry. Fetch it with the queue helper, then run the ignored Reader test in the release profile:

```sh
python tools/gameplay/evaluate_queue.py --fetch --manifest tests/gameplay/league-legacy-corpus-0.16.0.json --frames-dir ../bardwidth-gameplay-cache/league-legacy-frames --models-dir ../bardwidth-gameplay-cache/vision --region top --report tests/gameplay/local-league-legacy-top.json
BARDWIDTH_LEAGUE_LEGACY_DIR=../bardwidth-gameplay-cache/league-legacy-frames \
BARDWIDTH_TEST_VISION_DIR=../bardwidth-gameplay-cache/vision \
RTEN_NUM_THREADS=1 cargo test --release --locked \
  warmed_reader_confirms_legacy_league_queue_with_original_viewport \
  -- --ignored --nocapture --test-threads=1
```



For all nine Reader cases on a CI runner, use CPython 3.12 x64 and fetch the seven pinned source images. The dependency file pins the exact Windows x64 and Linux glibc 2.27 or newer Pillow wheels used for canonical GIF extraction:

```sh
python -m pip install --require-hashes --only-binary=:all: -r tools/gameplay/requirements-reader-ci.txt
python tools/gameplay/fetch_reader_fixtures.py --directory artifacts/reader/frames
```

Set both `BARDWIDTH_QUEUE_DIR` and `BARDWIDTH_LEAGUE_LEGACY_DIR` to that resolved directory, `BARDWIDTH_TEST_VISION_DIR` to the verified release model folder and `RTEN_NUM_THREADS=1`. Run `cargo test --release --locked warmed_reader_ -- --ignored --nocapture --test-threads=1`. Preserve the full output and its nonzero test count, including failed diagnostic sequences. The fetcher verifies five original images and the two canonical frames from the pinned League GIF. Shared-GIF extraction is serialized, while independent image downloads can run concurrently. It does not fetch the broad corpus. Images stay out of uploaded diagnostic logs.

The nine cases cover Final Lap, two Dota queue paths, the legacy League preview, the VALORANT queue, the supplementary League queue and lobby control, and both original VALORANT result previews. The result previews require `Results`, without inferring the obscured winner. The broad corpus keeps their original `Victory` and `Defeat` labels, so those coarse readings still count as mismatches there. Lifecycle results must meet the unchanged 2,500 ms freshness limit.

## Version 0.19 final results

**The independent 12-image follow-up recognizes none of its seven positive scenes.** All four Menu and three Planning examples produce Abstain, with **zero false scenes on five controls**. This held-out result limits generalization claims. The parser was not retuned after this evaluation.

The final release-profile runs retain all 54 inputs, 19 positive labels and 35 `Abstain` controls from the existing development manifest. One `Full` pass produces **11 of 19 exact positive matches**, **two coarse Results mismatches**, **six positive abstentions** and **zero false scenes on 35 controls**. Sequential discovery produces **12 of 19 exact matches**, the same **two Results mismatches**, **five positive abstentions** and **zero false scenes on 35 controls**. The pre-card snapshots preserve the same aggregate counts under their earlier source hashes.

Discovery adds the Euro Truck Simulator 2 menu through its focused left controls. The remaining abstentions are the Hollow Knight boss and menu and three combat-labeled stills. The VALORANT `Victory` and `Defeat` expectations remain unchanged and are not counted as exact matches. Both runs use `release opt-level 2` and one RTen thread. The [v0.19 report](../../tests/gameplay/REPORT-0.19.0.md) records exact source provenance and individual results. These are development-exposed still-image regressions. They do not apply Reader deadlines, validate temporal combat or measure live capture latency.

The original 24-image selection retains its first unseen **0 of 3 Menu** result and **zero false scenes on 21 controls**. After inspection and targeted repair, its final development replay recognizes **2 of 3 menus**, with the shop still missed and controls unchanged. This improvement is explicitly development-exposed. The separate 12-image follow-up is the subsequent independent check.

Final native [run 49165187599](https://github.com/HaytamElbouhmidi/Bardwidth/actions/runs/49165187599), source `44930e04329e558799cfe9e4f0df75f8f1654cbe`, passes both platform jobs. Windows passes 585 unit tests and Linux passes 628, with zero failures. Each platform passes the nine required Reader cases. Their 18 accepted observations per platform have maximum capture-to-observation ages of 628.094 ms on Windows and 500.542 ms on Linux. The [final Reader record](../../tests/gameplay/reader-final-0.19.0.json) preserves those observations separately from the [earlier development record](../../tests/gameplay/reader-development-0.19.0.json). Supplied-pixel Reader timing is not native capture latency or broad gameplay accuracy.

## Version 0.16 results and provenance

The same 54 inputs produce 2 of 19 positive matches and no false scene on 35 controls in both the v0.15 baseline and the v0.16 candidate at 384 by 216 pixels. The [candidate report](../../tests/gameplay/candidate-384-0.16.0.json) preserves its actual compiled hashes. It predates removal of a visual-detail experiment that produced no additional event on any input. It is not relabeled as a final-source replay.

A separate 640 by 360 diagnostic recognizes all six inspected SuperTuxKart menu examples, compared with two at 384 by 216. That diagnostic contains no negative controls. Its 3.72 to 6.76 second test-profile observations exceeded the unchanged 2.5 second lifecycle freshness limit, so a larger runtime capture retry was not enabled. The broader recognition gap remains visible.

The [report](../../tests/gameplay/REPORT-0.16.0.md) and [execution provenance](../../tests/gameplay/execution-0.16.0.json) preserve the input replacements, candidate-to-release source change, timing conditions and failed asynchronous test attempts. Screenshot inference and accepted live Reader delivery are separate measurements.

## What is measured

The default evaluator keeps its single `Full` OCR pass. It calls the production `game::text_sample_size` function, which selects 640 by 360 pixels for the ordinary landscape preset. Portrait, square, 4:3 and ultrawide presets retain their previous dimensions. It resizes each verified screenshot with a triangle filter and runs the production OCR normalization and classifier. For compatibility with earlier comparisons, this default path still passes the original image to the visual detector, which applies its own bounded thumbnail. Recognized menu, loading and lifecycle text takes precedence over visual event cues, with `Abstain` recorded when neither supplies a cue.

Every new report records the classifier, lifecycle rules, profile, evaluator, detector adapter, capture geometry and source-model hashes. It also records the recognition wrapper, line layout, sidebar mapping, both dictionaries, embedded fallback model and visual detector source hashes.

### Sequential discovery on unchanged still images

Use `--discovery` to follow the production `TextRegion::next` order from `Full`. A shooter tries `QueueCenter` next. Simulation and racing try `LeftControls`. Other genres try `QueueBottom`. Remaining focused scans follow the same production region cycle. The evaluator advances only while OCR returns `Unknown`. It stops immediately on `Scene` or `Inactive`, or before the cycle returns to `Full`.

Each attempt crops the same verified original image using `game::text_sample_geometry`, then applies the production target dimensions with a triangle filter. Focused queue inputs never upscale the original crop. Each actual region is classified with `classify_region` and its original viewport. Discovery also resizes the original image to the native 384 by 216 visual sample before calling the visual detector. It rejects `--baseline`, `--size` and `--scale 2`, which would change the promised geometry.

```sh
python tools/gameplay/run.py --release --cache-dir ../bardwidth-gameplay-cache --discovery --report tests/gameplay/local-discovery-release.json
```

Each row retains the ordered `regions`, with region name, viewport, original crop in x/y/width/height pixels, OCR size, recognized text and bounds, recognition success, classification, sampling time and inference time. `discovery_stop_reason` distinguishes a scene, inactivity and a completed cycle. The row's existing `recognized`, `ocr` and `ocr_size` fields describe its last attempted region. `visual_size` records the image dimensions supplied to the visual detector.

The row's `inference_ms` sums region OCR, line reporting, classification and visual detection. It excludes cropping and resizing. `discovery_elapsed_ms` includes the sequential sampling and diagnostic reporting overhead. Initial detector and primary-recognizer loading remain separate. The English fallback loads lazily, so the first attempted initialization is included in that region's inference time and identified in its record. Later attempts reuse that model within the process.

This mode is a sequential still-image diagnostic. It does not capture a live game, wait for new frames, apply asynchronous Reader deadlines, or exercise temporal confirmation and playback. Its elapsed duration is not a live discovery latency measurement. Native capture drivers can also use different scaling filters. Keep this mode separate from the unchanged single-Full comparison below.

### Frozen fresh manifest and declared exposure

[fresh-corpus-0.19.0.json](../../tests/gameplay/fresh-corpus-0.19.0.json) contains the fixed 24-image independent selection. Its exact file SHA-256 is `5ef12e9f80917418b3f41bb400b92a42ccad008a096848a6c2f3393137fd4435`. The labels and source metadata were copied without rewriting the frozen file. Publisher images are not committed. These 24 labels contain 21 `Abstain` controls and three `Menu` cases, so this selection cannot establish recall for boss, low-health, victory or defeat scenes.

The fetcher and runner keep the existing cache layout, with images in `frames/` and downloaded external models in `vision/`. After the source revision and validation selection are frozen, the commands for a first evaluation are:

```sh
python tools/gameplay/fetch.py --cache-dir ../bardwidth-fresh-cache --manifest tests/gameplay/fresh-corpus-0.19.0.json --models
python tools/gameplay/run.py --release --cache-dir ../bardwidth-fresh-cache --manifest tests/gameplay/fresh-corpus-0.19.0.json --discovery --unseen --report tests/gameplay/local-fresh-discovery-release.json
```

`--unseen` changes exposure metadata only. It records the caller's declaration that the frozen inputs were unused during detector development before that evaluation. It does not verify independence, change labels or splits, select different images, alter inference, or change the strict pass condition. Without the flag, the existing development-exposure statement remains. A later revision tuned against these results cannot claim the same first-evaluation status by repeating the flag.

The first unseen discovery run recognized **0 of 3 Menu examples** and produced **0 false scenes across 21 controls**. Its [original report](../../tests/gameplay/evaluation-first-unseen-0.19.0.json) remains unchanged. Those images became development-exposed after the failures were reviewed. The [final development replay](../../tests/gameplay/evaluation-final-inspected24-0.19.0.json) recognizes 2 of 3 menus with no false control scenes. The command above documents the first-run procedure. Subsequent development reruns on this selection must omit `--unseen` and retain the initial result alongside any later measurement.

### Independent follow-up selection

The [follow-up manifest](../../tests/gameplay/followup-corpus-0.19.0.json) freezes a separate 12-image selection before the final parser's first evaluation. Its SHA-256 is `b408c26614a8d4f4c2bfb2bad9e21c0c45f0d1d304c3c58cb777141fa40c3d65`. The [recorded first result](../../tests/gameplay/evaluation-final-followup12-0.19.0.json) has 0 of 7 positive matches and zero false scenes on five controls. All four Menu and three Planning positives remain misses. No image, label or parser was changed after that result.

The first-run procedure is:

```sh
python tools/gameplay/fetch.py --cache-dir ../bardwidth-followup-cache --manifest tests/gameplay/followup-corpus-0.19.0.json --models
python tools/gameplay/run.py --release --cache-dir ../bardwidth-followup-cache --manifest tests/gameplay/followup-corpus-0.19.0.json --discovery --unseen --report tests/gameplay/local-followup-first.json
```

The exposure declaration applies to that first frozen run. If the outputs are used to develop a later revision, subsequent runs must omit `--unseen` and preserve the original failed evaluation.

### Paired current-classifier diagnostic

The `--baseline` mode loads the original pinned detector without weight prepacking and uses the former 384 by 216 ordinary landscape capture preset. The default mode uses the specialized detector with prepacking and the current 640 by 360 preset. Other aspect-ratio presets are identical in the two modes. The detector input shapes are recorded in NCHW order, with height before width. The original shape is `[1, 1, 800, 600]` and the specialized shape is `[1, 1, 384, 640]`.

```sh
python tools/gameplay/run.py --cache-dir ../bardwidth-gameplay-cache --baseline --report ../bardwidth-gameplay-cache/local-paired-baseline-0.19.0.json
python tools/gameplay/run.py --cache-dir ../bardwidth-gameplay-cache --report ../bardwidth-gameplay-cache/local-paired-optimized-0.19.0.json
```

Both commands use the current checkout's recognition implementation, normalization, scene classifiers and original corpus expectations. In v0.19.0 this is the v6 primary recognizer, with the embedded v5 English fallback available to focused queue regions and unclassified sparse racing banners. The baseline does not restore the historical ocrs recognizer. This comparison measures the current revision's two detector and capture configurations. It does not reproduce the executable or timing of a frozen previous release. Run the commands under the same build profile and thread settings without concurrent builds or inference. The report records model-loading time separately from per-frame inference and identifies any diagnostic capture override. Baseline mode rejects size and scale overrides.

The retained images and their earlier failure reports were inspected during development. Their original manifest split labels remain historical provenance. These measurements are development regressions and do not establish performance on fresh held-out images or live gameplay. Original positive expectations remain in the corpus even when the current detector has no supported cue for them.

Use `--scale 2` for a diagnostic at twice the production width and height. This does not change application capture sizes. Each report records the exact OCR dimensions. Screenshot resizing approximates the input to the recognizer and does not emulate every platform capture driver's scaling filter.

This isolates a single observation. It does not exercise window capture, motion estimates, game identification, the temporal tracker, playback transitions, or queue choices. Runtime freshness and repeated-observation gates can reject or delay an observation that this evaluator records. The inference durations are measurements from the evaluation host and are not a frame-rate or hardware performance guarantee.

The 35 `Abstain` controls check whether an ordinary scene produces a false event. They are not positive exploration-recognition tests. Combat and boss scenes with clear human-visible action remain positive cases even when the detector has no matching text or meter cue. Those misses remain in the report.

## Lifecycle labels and sequence tests

Version 0.15.0 separates menus, loading, matchmaking and defeat from their earlier broad labels. Twelve expectations in the 54-frame corpus were migrated before evaluating the new detector. Each preserves its `previous_label`, original label reason, new label version and migration reason. The original sources, image hashes and calibration or evaluation splits are unchanged.

The VALORANT interface previews received direct inspection during that migration. The agent details image is a collection menu with Activate and View Contract controls. The lobby preview visibly says SEARCHING, shows a 05:25 clock and says CURRENTLY IN QUEUE, so its explicit expectation is now `Waiting`. The two-roster preview remains a loading scene. This is an older publisher interface preview, not a new recording of current matchmaking.

The five queue controls now use `NotQueuePhase`, preserving `NotWaiting` as their previous label. This stronger contract also rejects false ready checks and selection prompts. The four queue-positive labels stay `Waiting`.

The supplied-text lifecycle tests call the same classifier and temporal tracker as the application. They cover queue, acceptance, selection, loading, gameplay, death, spectating, respawning, victory while dead, results and requeue in one sequence. Separate conflicts cover dialogue, reconnecting, defeat, stale positive health and post-outcome zero health. These regressions establish state priority and freshness behavior. They do not establish OCR coverage for each phase. Explicit AFK warnings are tested, while stillness alone cannot establish AFK or a cinematic.

```sh
cargo test --locked game_text
cargo test --locked scenes::
```

The six-locale file is a separate text regression corpus. Its exact strings come from pinned SuperTuxKart and Battle for Wesnoth translation catalogs. It verifies normalization and classification after text is supplied. It does not measure OCR accuracy on localized screenshots. Non-Latin scripts remain intact during normalization so a partial Latin fragment cannot accidentally become an English cue.

## Files

| File | Purpose |
| --- | --- |
| [corpus-0.16.0.json](../../tests/gameplay/corpus-0.16.0.json) | Current versioned inputs with two explicitly reviewed replacements |
| [REPORT-0.16.0.md](../../tests/gameplay/REPORT-0.16.0.md) | Capture behavior, unchanged broad coverage, queue misses and freshness limits |
| [execution-0.16.0.json](../../tests/gameplay/execution-0.16.0.json) | Commands, binary hashes, source changes and measurement conditions |
| [baseline-identical-inputs-0.15.0.json](../../tests/gameplay/baseline-identical-inputs-0.15.0.json) | Previous runtime code on exactly the current image bytes |
| [candidate-384-0.16.0.json](../../tests/gameplay/candidate-384-0.16.0.json) | Candidate evidence before removal of the no-gain visual experiment |
| [menu-detail-diagnostic-0.16.0.json](../../tests/gameplay/menu-detail-diagnostic-0.16.0.json) | Six inspected menu images at an unshipped diagnostic resolution |
| [reader-test-profile-0.16.0.json](../../tests/gameplay/reader-test-profile-0.16.0.json) | Actual delivery attempt outcomes, including the queue timeouts |
| [reader-release-0.16.0.json](../../tests/gameplay/reader-release-0.16.0.json) | Final local release-profile sequence attempts and nonzero parser regressions |
| [league-legacy-top-after-0.16.0.json](../../tests/gameplay/league-legacy-top-after-0.16.0.json) | One corrected legacy queue on unchanged pixels and OCR output |
| [dota-queue-bottom-0.16.0.json](../../tests/gameplay/dota-queue-bottom-0.16.0.json) | Four Dota queue positives and five controls at production bottom geometry |
| [shooter-queue-corpus-0.18.0.json](../../tests/gameplay/shooter-queue-corpus-0.18.0.json) | Five original VALORANT development fixtures for centered queue recognition |
| [league-queue-corpus-0.16.0.json](../../tests/gameplay/league-queue-corpus-0.16.0.json) | Original GIF and exact reproducible frame extraction records |
| [league-legacy-corpus-0.16.0.json](../../tests/gameplay/league-legacy-corpus-0.16.0.json), [full](../../tests/gameplay/league-legacy-full-0.16.0.json), [top](../../tests/gameplay/league-legacy-top-0.16.0.json) | Separate legacy designer preview and preserved before-fix observations |
| [league-queue-full-0.16.0.json](../../tests/gameplay/league-queue-full-0.16.0.json), [league-queue-bottom-0.16.0.json](../../tests/gameplay/league-queue-bottom-0.16.0.json), [league-queue-top-0.16.0.json](../../tests/gameplay/league-queue-top-0.16.0.json) | Separate supplementary League observations, including the missed queue |
| `tests/gameplay/corpus.json` | Preserved historical sources, hashes, labels and splits |
| `tests/gameplay/localized-labels.json` | Six pinned upstream translation sets |
| `tests/gameplay/evaluator.rs` | Ignored integration-style detector test |
| `tests/gameplay/calibration-baseline-0.14.0.json` | Six menu observations before the settings sidebar fix, at the earlier 640 by 360 diagnostic size |
| `tests/gameplay/resolution-384-0.14.0.json` | Production-size observations before the bounded category correction |
| `tests/gameplay/resolution-768-0.14.0.json` | Twice-size observations from the same comparison |
| `tests/gameplay/results-0.14.0.json` | Earlier stand-alone harness results after the bounded category correction |
| `tests/gameplay/results-full-app-0.14.0.json` | Full application crate confirmation with all 54 observations and unchanged predictions |
| [results-full-app-0.15.0.json](../../tests/gameplay/results-full-app-0.15.0.json) | Previous 54-frame full application regression with preserved label migration |
| [REPORT-0.15.0.md](../../tests/gameplay/REPORT-0.15.0.md) | Previous lifecycle, pixel and Reader findings with explicit coverage limits |
| [results-full-app-0.14.1.json](../../tests/gameplay/results-full-app-0.14.1.json) | Unchanged previous 54-frame full application regression |
| [queue-corpus.json](../../tests/gameplay/queue-corpus.json) | Queue source URLs, hashes, labels and provenance |
| [queue-full-v0.15.0.json](../../tests/gameplay/queue-full-v0.15.0.json) | Previous full-frame observations on four queues and five gameplay controls |
| [queue-bottom-v0.15.0.json](../../tests/gameplay/queue-bottom-v0.15.0.json) | Previous production bottom-region observations |
| [queue-top-v0.15.0.json](../../tests/gameplay/queue-top-v0.15.0.json) | Previous production top-region observations |
| [queue-reader-v0.15.0.json](../../tests/gameplay/queue-reader-v0.15.0.json) | Previous actual Reader discovery and focused-input timing |
| [queue-full-v0.14.1.json](../../tests/gameplay/queue-full-v0.14.1.json), [queue-bottom-v0.14.1.json](../../tests/gameplay/queue-bottom-v0.14.1.json), [queue-top-v0.14.1.json](../../tests/gameplay/queue-top-v0.14.1.json) | Unchanged previous queue observations |
| [queue-reader-v0.14.1.json](../../tests/gameplay/queue-reader-v0.14.1.json) | Unchanged previous Reader timing |
| [QUEUE-0.14.1.md](../../tests/gameplay/QUEUE-0.14.1.md) | Queue findings, timing method and remaining coverage limits |
| `tests/gameplay/full-app-execution-0.14.0.json` | Exact full-application test command, binary, toolchain, source and model hashes |
| `tests/gameplay/REPORT-0.14.0.md` | Findings, coverage, and remaining limits |
| `tests/gameplay/MEDIA-0.14.0.md` | Media source evidence API and integration rules |

The evaluation requires no signed-in game or launcher account. The automated test suite continues to run without downloading publisher content.
