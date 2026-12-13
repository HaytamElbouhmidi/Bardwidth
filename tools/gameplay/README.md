# Gameplay recognition evaluation

Version 0.16.0

Haytam Elbouhmidi, Mechanical Engineer

I use this corpus to measure what the built-in detector reads from real publisher screenshots and to retain its misses as visible engineering work. These results do not establish reliable scene recognition across the supported game catalog.

The source images and OCR models stay outside the repository. The manifest records an HTTPS source, publisher page, SHA-256, genre, expected output, label reason, and calibration or evaluation split for each frame. It includes game screenshots, developer menu screenshots, and clearly identified interface previews. No synthetic bars or title metadata are counted as real gameplay validation.

## Run the evaluation

Install the project's normal Rust build dependencies first. On Linux, that includes the audio, windowing, PipeWire, and Clang development packages required by the application. Python 3.9 or later is sufficient for the helper scripts.

Run from the repository root. Choose a cache path outside the checkout.

```sh
python tools/gameplay/fetch.py --cache-dir ../bardwidth-gameplay-cache --models
python tools/gameplay/run.py --cache-dir ../bardwidth-gameplay-cache --report tests/gameplay/local-results.json
```

The fetcher verifies every downloaded file against its recorded hash. Changed, oversized or unavailable sources fail verification while independent valid downloads finish. It exits with a failure if any requested input cannot be verified. It does not use account cookies. Downloaded images remain copyrighted by their respective owners. Their presence on a public publisher page does not establish a redistribution license.

The default input set is [corpus-0.16.0.json](../../tests/gameplay/corpus-0.16.0.json). It preserves 52 original byte-identical inputs and introduces two separately named SuperTuxKart PNG replacements after the publisher URLs stopped returning the old bytes. Each replacement was visually reviewed, keeps the previous image hash and has a separate label review record. The original `corpus.json` and historical reports are unchanged. Pass `--manifest tests/gameplay/corpus.json` to request the historical set. Comparing code versions on different image bytes is not a valid before-and-after measurement.

The runner compiles the complete application crate and explicitly runs its ignored `publisher_gameplay_corpus` test. The OCR and numeric dependencies use optimization level 2 while the application keeps its test profile. This makes the image evaluation practical without changing the release configuration. It requests one OCR inference thread by default. Existing `RTEN_NUM_THREADS` settings take precedence. This runner does not use the earlier stand-alone recognition harness.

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

Each mode uses production `text_sample_geometry` and the same region-aware OCR classifier as the application. A focused pass samples the original screenshot before resizing. Coordinates are restored to the original viewport before applying the queue rules. The bottom region spans 50 to 100 percent of the width and 78 to 100 percent of the height. The top region spans 50 to 100 percent of the width and 0 to 22 percent of the height. Focused samples preserve aspect ratio, stay within 640 by 216 pixels, and do not upscale.

Partial regions can return `Waiting`, `ReadyCheck`, `Selection` or `Unknown`. Each accepted phase still needs its specific status, geometry and supporting controls. They cannot establish another gameplay situation from an isolated caption. Full frames retain the normal scene classifier. The queue evaluator fails if any of its five ordinary gameplay controls produces any of those three queue phases. Positive misses remain visible in the report's `positive_matches` and individual rows.

The [current lifecycle and queue findings](../../tests/gameplay/REPORT-0.15.0.md) separate screenshot inference from measured Reader scheduling and supplied-text sequence tests. These fixtures do not provide current League of Legends screenshot coverage. Supplied-text tests cover its queue, ready-check and champion-selection phrases, while original client screenshots remain a separate validation need. The [v0.14.1 queue findings](../../tests/gameplay/QUEUE-0.14.1.md) and all earlier reports remain unchanged.

The two ignored Reader tests named `warmed_reader_discovers_recorded_queue_after_full_scan` and `warmed_reader_confirms_recorded_queue_with_original_viewport` exercise actual asynchronous delivery and result-age acceptance. Set `BARDWIDTH_QUEUE_DIR` and `BARDWIDTH_TEST_VISION_DIR` to the same verified inputs, use `RTEN_NUM_THREADS=1`, and pass the same optimization settings as the helper scripts. The following command runs those two tests and the separate rendered Final Lap timing control sequentially.

```sh
BARDWIDTH_QUEUE_DIR=../bardwidth-gameplay-cache/queue-frames \
BARDWIDTH_TEST_VISION_DIR=../bardwidth-gameplay-cache/vision \
RTEN_NUM_THREADS=1 cargo test --locked \
  --config profile.dev.package.rten.opt-level=2 \
  --config profile.dev.package.rten-tensor.opt-level=2 \
  --config profile.dev.package.rten-gemm.opt-level=2 \
  --config profile.dev.package.rten-simd.opt-level=2 \
  --config profile.dev.package.rten-vecmath.opt-level=2 \
  --config profile.dev.package.rten-imageproc.opt-level=2 \
  --config profile.dev.package.ocrs.opt-level=2 \
  warmed_reader_ -- --ignored --nocapture --test-threads=1
```

These tests measure model warmup, capture-relative inference and Reader scheduling using supplied pixels. They do not time native screen capture, monitor selection, the UI or audio playback.

## Supplementary League client evidence

The [League manifest](../../tests/gameplay/league-queue-corpus-0.16.0.json) contains a pre-click lobby control and a visible queue frame from one public client GIF uploaded in May 2026. It is a separate set from the four Dota queue examples. The upload date is known, while the native capture date and client build are unknown. The available source is only 498 by 281 pixels. These observations do not validate a user's current native client layout or different languages.

GIF extraction requires Pillow, installed with `python -m pip install Pillow`. The fetcher verifies the complete original GIF hash, decodes the recorded frame index, checks the exact RGB pixel hash and writes a deterministic PNG. It performs no crop, resize, sharpening or text replacement during extraction.

```sh
python tools/gameplay/evaluate_queue.py --fetch --manifest tests/gameplay/league-queue-corpus-0.16.0.json --frames-dir ../bardwidth-gameplay-cache/league-queue-frames --models-dir ../bardwidth-gameplay-cache/vision --region top --report tests/gameplay/local-league-queue-top.json
```

Repeat with `--region full` and `--region bottom` to compare the same original pixels. Both observations come from the same short clip and are not independent sessions.

## What is measured

The evaluator calls the production `game::text_sample_size` function, which currently selects 384 by 216 pixels for a 16:9 frame. It resizes each verified screenshot with a triangle filter and runs the production OCR normalization and classifier. It also runs the visual HUD detector at its production resolution. Recognized menu, loading and lifecycle text takes precedence over visual event cues, with `Abstain` recorded when neither supplies a cue. Every report records the classifier, lifecycle rules, profile, evaluator and capture-geometry source hashes.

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
| `tests/gameplay/corpus.json` | Sources, input hashes, labels, and splits |
| `tests/gameplay/localized-labels.json` | Six pinned upstream translation sets |
| `tests/gameplay/evaluator.rs` | Ignored integration-style detector test |
| `tests/gameplay/calibration-baseline-0.14.0.json` | Six menu observations before the settings sidebar fix, at the earlier 640 by 360 diagnostic size |
| `tests/gameplay/resolution-384-0.14.0.json` | Production-size observations before the bounded category correction |
| `tests/gameplay/resolution-768-0.14.0.json` | Twice-size observations from the same comparison |
| `tests/gameplay/results-0.14.0.json` | Earlier stand-alone harness results after the bounded category correction |
| `tests/gameplay/results-full-app-0.14.0.json` | Full application crate confirmation with all 54 observations and unchanged predictions |
| [results-full-app-0.15.0.json](../../tests/gameplay/results-full-app-0.15.0.json) | Current 54-frame full application regression with preserved label migration |
| [REPORT-0.15.0.md](../../tests/gameplay/REPORT-0.15.0.md) | Current lifecycle, pixel and Reader findings with explicit coverage limits |
| [results-full-app-0.14.1.json](../../tests/gameplay/results-full-app-0.14.1.json) | Unchanged previous 54-frame full application regression |
| [queue-corpus.json](../../tests/gameplay/queue-corpus.json) | Queue source URLs, hashes, labels and provenance |
| [queue-full-v0.15.0.json](../../tests/gameplay/queue-full-v0.15.0.json) | Current full-frame observations on four queues and five gameplay controls |
| [queue-bottom-v0.15.0.json](../../tests/gameplay/queue-bottom-v0.15.0.json) | Current production bottom-region observations |
| [queue-top-v0.15.0.json](../../tests/gameplay/queue-top-v0.15.0.json) | Current production top-region observations |
| [queue-reader-v0.15.0.json](../../tests/gameplay/queue-reader-v0.15.0.json) | Current actual Reader discovery and focused-input timing |
| [queue-full-v0.14.1.json](../../tests/gameplay/queue-full-v0.14.1.json), [queue-bottom-v0.14.1.json](../../tests/gameplay/queue-bottom-v0.14.1.json), [queue-top-v0.14.1.json](../../tests/gameplay/queue-top-v0.14.1.json) | Unchanged previous queue observations |
| [queue-reader-v0.14.1.json](../../tests/gameplay/queue-reader-v0.14.1.json) | Unchanged previous Reader timing |
| [QUEUE-0.14.1.md](../../tests/gameplay/QUEUE-0.14.1.md) | Queue findings, timing method and remaining coverage limits |
| `tests/gameplay/full-app-execution-0.14.0.json` | Exact full-application test command, binary, toolchain, source and model hashes |
| `tests/gameplay/REPORT-0.14.0.md` | Findings, coverage, and remaining limits |
| `tests/gameplay/MEDIA-0.14.0.md` | Media source evidence API and integration rules |

The evaluation requires no signed-in game or launcher account. The automated test suite continues to run without downloading publisher content.
