# Capture and recognition findings

Version 0.16.0

Haytam Elbouhmidi, Mechanical Engineer

## Release decision

I added explicit native window selection for Windows and X11, with process identity, visibility, monitor, exclusion and session checks. Selecting a window keeps that source selected while another window has focus. A hidden, covered or unavailable source does not supply new pixels. A closed source or removed monitor leaves an unavailable selection until the user chooses another window or returns to foreground following.

The recognition measurements do not support a broad accuracy claim. On the same 54 input images, both the v0.15 baseline and the v0.16 candidate recognized **2 of 19 positive scenes**, with **0 false scene triggers among 35 controls**. The remaining 17 positive misses remain visible in the reports. A larger text pass read six menu examples correctly, but its test-profile latency exceeded the existing lifecycle freshness limit. I did not enable that larger pass in production. A separate, narrowly scoped timer fix recognizes one unchanged legacy League queue preview that previously abstained.

## Native window selection

The picker enumerates at most 64 native window candidates on the selected capture monitor. It reads window and process metadata without making image previews. The default monitor selection still resolves to the primary monitor. The picker remains usable after Bardwidth takes focus, so choosing a source does not require racing the foreground continuity timer.

Each selection records the window handle, process ID, process creation identity, executable identity and selected monitor identity. Those identities are checked before pixels are requested and again before a captured result is accepted. A process ID reused by another process cannot preserve the original selection. An identity that cannot be verified is reported as unavailable.

The selected window must still be visible on the chosen monitor. Existing full-frame and region visibility rules apply to background windows. Covered pixels are not treated as the selected game's pixels. Lock, suspend and session interruption clear captured readings. The window selection can survive an interruption, but it must pass the guards again when capture resumes. Excluded games remain excluded. Changing the capture monitor explicitly clears the pin.

The [capture implementation](../../src/game.rs) and its [X11 backend](../../src/game_linux.rs) retain a source-loss latch that prevents automatic substitution of another window. An unavailable pinned source also produces an unavailable screen estimate, rather than a claim that the desktop is idle. The native picker selects a **window**. It does not automatically transfer a pin from a launcher or League client to a separate match window. Foreground following remains available for that transition. Native Wayland continues to use the explicit desktop portal source chooser.

Four pin-specific unit regressions cover process reuse, window ownership, interruption, monitor selection, source loss and disabled capture. The dedicated X11 fixture adds actual native windows and a live helper process. It checks a covered window in the picker, denied covered capture, visible background capture, pause and resume, hidden source, exclusion and identity loss. The [Linux CI job](../../.github/workflows/windows.yml) runs that ignored fixture under Xvfb. This is a native-window regression, not a recording of a real game or a physical multi-monitor hot-plug test.

## Identical-input image comparison

The input set is [corpus-0.16.0.json](corpus-0.16.0.json), with manifest SHA-256 `45d97bf767f1215293f5f4300400e0b0d3136b8b1a1948dd433ae800969dff92`.

It contains 54 images across 11 game titles. Fifty-two retain their original bytes. Two SuperTuxKart publisher URLs no longer returned the historical PNG bytes. I gave their accessible replacements new fixture IDs, recorded the old and new hashes, inspected their visible menu content, and retained the original manifest and historical reports. Both versions below use the same replacement set. This comparison does not substitute new images into an old measurement.

| Evaluated code and capture size | Positive matches | Missed positives | False triggers on controls | Wrong scene on a positive |
| --- | ---: | ---: | ---: | ---: |
| v0.15 baseline, 384 × 216 px | 2 / 19 | 17 | 0 / 35 | 0 / 19 |
| v0.16 candidate, 384 × 216 px | 2 / 19 | 17 | 0 / 35 | 0 / 19 |

The two matches are menus. Neither version recognized the two boss examples, three combat examples, or the individual defeat, loading, low-health, victory and waiting examples in this broad set. The controls check abstention from a specific event, not successful exploration recognition.

The baseline uses revision `d371a02b133c9aebe0bc510d20c9754c9608b5b8`. Only its evaluation harness and input selection were adapted to accept the versioned manifest. Its runtime recognition code stayed at v0.15. Results are in [baseline-identical-inputs-0.15.0.json](baseline-identical-inputs-0.15.0.json) and [candidate-384-0.16.0.json](candidate-384-0.16.0.json).

### Candidate provenance and removed experiment

The candidate report retains the hashes of the source that was actually compiled. That candidate tried the existing visual heuristics on the already captured, larger OCR frame after text abstained. The experiment produced no additional scene on any of the 54 inputs. Its only positive OCR outputs remained the two text-derived menus, and all 54 ordinary visual outputs were null. I removed this fallback after evaluation.

The report is deliberately named **candidate evidence**. Its source hashes were not rewritten to look like a replay of the final source. The final visual detector uses the earlier 192 × 108 px path and unchanged event thresholds. Removing the fallback that returned no event on this input set does not establish a new accuracy improvement.

## Menu detail experiment

The text classifier now recognizes corroborated control groups for race setup, vehicle selection, network menus, help pages, collection pages and vehicle configuration. Each rule requires a specific heading or start control together with independent controls at compatible positions. A word such as Online or a Start Race button by itself does not establish a menu. Header, sidebar and footer text receives bounded priority when a text-heavy image exceeds the normal word budget. Inputs above 512 detected words still abstain, recognition retains at most 100 words and 36 lines, and no event threshold was loosened.

The six SuperTuxKart menu images give a useful resolution diagnostic:

| Candidate input size | Correct menus | Controls in this diagnostic | Inference time with local compilation paused |
| --- | ---: | ---: | --- |
| 384 × 216 px | 2 / 6 | 0 | The broad pass was not a controlled timing run |
| 640 × 360 px | 6 / 6 | 0 | 3.72 to 6.76 s, median 4.34 s |

The complete observations and recognized text are in [menu-detail-diagnostic-0.16.0.json](menu-detail-diagnostic-0.16.0.json). These six images were inspected during rule development. Their historical split labels remain in the manifest, but they are not an untouched holdout for the new menu rules. The diagnostic contains no negative controls and does not establish an error rate for a larger runtime capture.

The menu/lifecycle result-age limit remains 2.5 s from capture. The larger diagnostic exceeded that limit on this test-profile host, so I did not add an automatic high-resolution retry or change production capture sizes. The experiment provides a concrete direction for future optimization, not shipped broad recognition coverage.

## Queue screenshot observations

The Dota set retains four original player queue screenshots and five gameplay controls. Its production bottom-region pass still recognizes **4 of 4 queue examples**, with **0 false queue phases among 5 controls**. See [dota-queue-bottom-0.16.0.json](dota-queue-bottom-0.16.0.json). These are single-frame OCR results, separate from asynchronous Reader acceptance.

The supplementary League set contains two frames from one public client GIF uploaded in May 2026. One shows the lobby before entering a queue. The other visibly shows FINDING MATCH, a timer and IN QUEUE. The available source is 498 × 281 px. The original capture date, client build and recorder ownership are not independently verified.

The [League manifest](league-queue-corpus-0.16.0.json) records the original GIF hash, frame index, decoded RGB hash and deterministic PNG hash. Extraction does not crop, resize, sharpen or replace text. These two observations remain separate from the Dota benchmark and are not independent client sessions.

| League capture region | Recognized waiting frames | False queue phases on the pre-click control |
| --- | ---: | ---: |
| Full view | 0 / 1 | 0 / 1 |
| Bottom region | 0 / 1 | 0 / 1 |
| Top region | 0 / 1 | 0 / 1 |

The full view reads the visible timer but not enough status text. The native-size top crop is only 249 × 61 px. This is a documented miss, not a validated current League queue layout. The reports are [full](league-queue-full-0.16.0.json), [bottom](league-queue-bottom-0.16.0.json) and [top](league-queue-top-0.16.0.json). The existing League client top-region priority remains in place, but this low-resolution public clip does not establish that it works on the user's current client.

### Separate legacy League preview

A [designer portfolio preview](https://aaronrutledge.com/position-based-matchmaking) supplies one original 1280 × 720 px image that visibly labels the client V7.20. Its [manifest](league-legacy-corpus-0.16.0.json) records the unchanged PNG and source URL. This legacy interface preview is separate from both the Dota benchmark and the low-resolution League clip. It does not establish current-client behavior.

Before the timer fix, both its [full pass](league-legacy-full-0.16.0.json) and [top-region pass](league-legacy-top-0.16.0.json) abstain. The top crop reads `finding match` and `in queue`. It also detects a valid colon clock, but the OCR line includes the adjacent queue icon as `c 0 04`. The earlier timer classifier rejects that extra token. This exposed a concrete word-boundary limitation rather than missing status text.

The fix permits one isolated letter-sized icon token before exactly two numeric clock groups. It still requires the original colon-clock evidence, explicit Finding Match text in the top-right of a Moba client, and a separate compatible clock immediately below that status. It does not alter ordinary timer parsing, increase capture resolution or lower a scene threshold. Two classifier regressions reject attached letters, prose, missing colons, malformed numbers, unrelated regions, other genres and an unpressed Find Match button.

The [after-fix top pass](league-legacy-top-after-0.16.0.json) recognizes **1 of 1** waiting examples from the same PNG, manifest and recognized text lines. There are no negative controls in this one-image supplement. This establishes a focused parser correction. It does not validate a current native League client, and it does not turn the separate low-resolution GIF miss into a pass.

## Timing and freshness

The screenshot evaluators compile the complete application test crate with the OCR dependencies optimized at level 2 and one inference thread. They measure supplied images, not native screen capture or playback. The broad candidate pass and later queue quality passes overlapped compilation, so their wall times are diagnostic output and must not be used to claim a speed change. The separate six-menu timing and Reader attempts ran with local compilation paused, although the host was still shared.

[reader-test-profile-0.16.0.json](reader-test-profile-0.16.0.json) preserves the actual asynchronous test attempts. The rendered Final Lap control delivered its first observation in 2.00 s and its second in 4.13 s from the first capture. It is a rendered control, not real-game coverage. The two real Dota queue sequences did not complete their required accepted observations before the 20 s test deadline. The v0.15 focused queue sequence also timed out on the same host.

A timeout is not a measured 20 s recognition latency. These tests do not log partial or age-rejected results. They establish that the expected fresh sequence was not delivered under that test profile. They do not establish a new regression.

The final [release-profile Reader report](reader-release-0.16.0.json) uses a binary whose test list contains both new parser regressions and the legacy League Reader case. Both parser regressions pass with one test executed for each exact name. The release binary's embedded classifier hash also matches the frozen source.

The local release Reader run still has one passing sequence and three failed sequences. Its rendered control delivers at 2.13 s and 3.76 s from the first capture. Both real Dota sequences reach the test deadline. The legacy League case returns a correct Waiting observation from the second capture, but the first capture did not produce an accepted observation, so the required timestamp sequence fails. That partial delivery is preserved as a failure, not presented as a clean latency pass. Its separate raw after-fix image inference takes 3.36 s on this shared host, which also cannot be used as proof of fresh delivery.

A small [Reader fixture fetcher](../../tools/gameplay/fetch_reader_fixtures.py) retrieves only the two pinned original images used by these tests. It keeps the existing 16 MiB download bound, 45 s request timeout and SHA-256 verification. This supports the same bounded diagnostic on other runners without fetching a new dataset. The 2.5 s lifecycle limit, 4 s other-result limit, one in-flight frame and source-capture timestamps remain unchanged.

## Remaining validation

The broad corpus still has 17 positive misses. Detailed menu reading needs a lower-cost path that demonstrably returns before the freshness deadline. Current native League queue screenshots, localized clients, unusual HUD layouts, real multi-monitor changes and sustained gameplay sequences remain separate validation needs. None of these screenshot results establishes reliable recognition across the Steam catalog or every supported launcher.

The source lists, hashes, commands and binary provenance are collected in [execution-0.16.0.json](execution-0.16.0.json). Earlier manifests and reports remain unchanged.
