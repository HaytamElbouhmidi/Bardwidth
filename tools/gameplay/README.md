# Gameplay recognition evaluation

Version 0.14.0  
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

The fetcher verifies every downloaded file against its recorded hash. It stops when a source changes, an image exceeds the size limit, or access is denied. It does not use account cookies. Downloaded images remain copyrighted by their respective owners. Their presence on a public publisher page does not establish a redistribution license.

The runner compiles the complete application crate and explicitly runs its ignored `publisher_gameplay_corpus` test. The OCR and numeric dependencies use optimization level 2 while the application keeps its test profile. This makes the image evaluation practical without changing the release configuration. It requests one OCR inference thread by default. Existing `RTEN_NUM_THREADS` settings take precedence. This runner does not use the earlier stand-alone recognition harness.

For an existing model installation, pass `--models-dir /path/to/vision`. Use `--filter stk-gui` to examine only the SuperTuxKart fixtures. The report contains the recognized text and normalized bounding boxes as well as the detector result. Coordinates use thousandths of the visible game viewport.

```sh
python tools/gameplay/run.py --cache-dir ../bardwidth-gameplay-cache --report tests/gameplay/strict-results.json --strict
```

The default evaluation test succeeds when it can load the verified inputs and generate a report. It does **not** claim every scene was recognized. `--strict` additionally fails on every positive miss or false trigger. The checked-in corpus currently contains known positive misses, so strict mode is expected to fail.

## What is measured

The evaluator calls the production `game::text_sample_size` function, which currently selects 384 by 216 pixels for a 16:9 frame. It resizes each verified screenshot with a triangle filter and runs the production OCR normalization and classifier. It also runs the visual HUD detector at its production resolution. An explicit inactive menu takes precedence over visual event cues. Otherwise, recognized text takes precedence over the visual detector, with `Abstain` recorded when neither supplies a cue.

Use `--scale 2` for a diagnostic at twice the production width and height. This does not change application capture sizes. Each report records the exact OCR dimensions. Screenshot resizing approximates the input to the recognizer and does not emulate every platform capture driver's scaling filter.

This isolates a single observation. It does not exercise window capture, motion estimates, game identification, the temporal tracker, playback transitions, or queue choices. Runtime freshness and repeated-observation gates can reject or delay an observation that this evaluator records. The inference durations are measurements from the evaluation host and are not a frame-rate or hardware performance guarantee.

The 35 `Abstain` controls check whether an ordinary scene produces a false event. They are not positive exploration-recognition tests. Combat and boss scenes with clear human-visible action remain positive cases even when the detector has no matching text or meter cue. Those misses remain in the report.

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
| `tests/gameplay/full-app-execution-0.14.0.json` | Exact full-application test command, binary, toolchain, source and model hashes |
| `tests/gameplay/REPORT-0.14.0.md` | Findings, coverage, and remaining limits |
| `tests/gameplay/MEDIA-0.14.0.md` | Media source evidence API and integration rules |

The evaluation requires no signed-in game or launcher account. The automated test suite continues to run without downloading publisher content.
