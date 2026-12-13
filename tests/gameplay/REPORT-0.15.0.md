# Lifecycle recognition and queue validation

Version 0.15.0

Haytam Elbouhmidi, Mechanical Engineer

## Findings

The lifecycle update adds distinct states and tests their priority across a match. The existing real-image evaluation still recognizes **2 of 19 positive scenes**, with **zero false event triggers in 35 abstention controls**. Both recognized scenes are menus. The broader combat, boss, low-health, victory, defeat, loading and VALORANT queue examples remain misses at production full-frame resolution. The [54-frame report](results-full-app-0.15.0.json) retains every result and OCR line.

The focused bottom-region reader recognizes all **4 original Dota 2 queue screenshots**, with **zero false queue, ready-check or selection results in 5 ordinary gameplay controls**. The actual Reader replay reaches an accepted queue observation **3.009 seconds after its first full-frame capture**. A separate run that starts with the successful focused region takes **1.384 seconds** for its first accepted observation. These are measurements on the evaluation host, not a latency guarantee for every game or computer.

This evidence establishes deterministic lifecycle behavior and a small queue regression result. It does not establish reliable recognition of all 28 states from current gameplay, current League client screenshots, localized screens or the entire supported game catalog.

## What changed in the state model

The existing serialized situation names remain unchanged. Seventeen new names separate ready checks, selection, preparation, loading, menus, dialogue, cinematics, downed players, death, respawning, spectating, defeat, results, reconnecting, planning, crafting and explicit idle warnings. The enum now contains 28 situations.

Specific text-defined phases clear old visual, health and motion candidates. A fresh outcome takes priority over a zero-health response or lingering death artwork. Recognized new-match setup releases the finished-match guard so later automatic HUD cues can work without a game health API. Missing or contradictory observations stop the live label independently of the short music hold.

The new states require evidence. Readiness needs its acceptance controls and a second signal. Selection needs a selection heading and corroboration. Crafting and planning need their own control groups. Dialogue and cinematics need explicit dialogue or skip cues. An idle state needs an own-player inactivity warning. Stillness, darkness, letterboxing, a generic subtitle or a chat message cannot establish these states by themselves.

These are rules for reading visible evidence. They do not claim that an unseen queue, a wordless cinematic or an unfamiliar HUD has been understood.

## Transparent expected-label migration

The 54 original images, source URLs, SHA-256 values and calibration or evaluation splits are unchanged. Twelve expectations were migrated before the v0.15.0 run. Each changed sample retains its `previous_label`, original label reason, new label version and migration reason in the [manifest](corpus.json). No label was changed to match a detector prediction.

| Existing source evidence | Previous expectation | Current expectation | Frames |
| --- | --- | --- | ---: |
| Setup, map, customization, help, settings or collection menu | Inactive | Menu | 9 |
| VALORANT pre-match team-roster loading preview | Inactive | Loading | 1 |
| VALORANT preview with SEARCHING, 05:25 and CURRENTLY IN QUEUE | Inactive | Waiting | 1 |
| VALORANT result preview with the explicit Defeat heading | Recovery | Defeat | 1 |

The three relevant VALORANT interface previews were inspected during migration. The agent-details image has Activate and View Contract controls, so it remains a menu rather than an active character-selection prompt. The queue preview is an older publisher interface image. It is not evidence for a current League client.

The queue corpus retains its four `Waiting` positives. Its five controls now use `NotQueuePhase`, preserving their previous `NotWaiting` labels. This stronger contract rejects false `Waiting`, `ReadyCheck` and `Selection` observations.

## Original publisher-frame results

The evaluator uses the production full-frame sampling geometry, OCR normalization and classifier, followed by the visual HUD detector when text supplies no situation. A 16:9 image uses 384 × 216 px for OCR. Images are verified against their manifest hashes before decoding.

| Expected situation | Frames | Recognized | Missed |
| --- | ---: | ---: | ---: |
| Menu | 9 | 2 | 7 |
| Boss | 2 | 0 | 2 |
| Combat | 3 | 0 | 3 |
| Defeat | 1 | 0 | 1 |
| Loading | 1 | 0 | 1 |
| LowHealth | 1 | 0 | 1 |
| Victory | 1 | 0 | 1 |
| Waiting | 1 | 0 | 1 |
| Abstain control | 35 | 35 correct abstentions | 0 false events |

Relative to [v0.14.1](results-full-app-0.14.1.json), the only changed predictions are `stk-gui-3` and `stk-gui-4`, which now return `Menu` instead of the legacy `Inactive`. The recognized and missed image sets are otherwise unchanged. There is no measured new false-trigger regression in these 35 controls. There is also no measured improvement in positive scene coverage.

The median single-frame inference and classification duration was 1.057 s, with a measured range of 0.738 to 2.043 s. The test profile uses optimization level 2 for the OCR and numeric dependencies, with one inference thread. The report records the exact source hashes and dimensions.

These observations do not exercise live capture, title recognition, the temporal tracker or music selection. The abstention controls test false events, not positive exploration recognition. The known positive misses remain failures even where the current rule set lacks a matching HUD cue.

## Queue screenshot results

The [queue manifest](queue-corpus.json) preserves the public source pages, original asset URLs, hashes and provenance. No source screenshot is redistributed in the repository.

The four queue screenshots are first-hand player attachments in Valve's [issue 7841](https://github.com/ValveSoftware/Dota2-Gameplay/issues/7841), [issue 36616](https://github.com/ValveSoftware/Dota2-Gameplay/issues/36616) and [issue 23909](https://github.com/ValveSoftware/Dota2-Gameplay/issues/23909). They are development examples used to inspect OCR segmentation. They are not publisher-authored reference captures. The five controls are publisher screenshots from the [Dota 2 Steam page](https://store.steampowered.com/app/570/).

| Production region | Queue positives recognized | False queue phases in controls | Median inference | Measured range |
| --- | ---: | ---: | ---: | ---: |
| [Full frame](queue-full-v0.15.0.json) | 0 / 4 | 0 / 5 | 0.906 s | 0.747 to 1.140 s |
| [Bottom region](queue-bottom-v0.15.0.json) | 4 / 4 | 0 / 5 | 1.191 s | 0.957 to 1.366 s |
| [Top region](queue-top-v0.15.0.json) | 0 / 4 | 0 / 5 | 1.039 s | 0.920 to 1.144 s |

| Queue image | Focused OCR dimensions | Result | Inference |
| --- | --- | --- | ---: |
| Profile panel, 2023 | 640 × 176 px | Waiting | 1.366 s |
| Main menu, 2023 | 640 × 176 px | Waiting | 1.216 s |
| Confirming-match dialog, 2026 | 640 × 159 px | Waiting | 1.195 s |
| Invitation overlay, 2025 | 640 × 194 px | Waiting | 1.003 s |

The evaluator crops the original screenshot before resizing and restores OCR coordinates to the original viewport. Bottom-region bounds cover the right half and bottom 22 percent. Top-region bounds cover the right half and top 22 percent. The crop keeps the original aspect ratio, stays within 640 × 216 px and does not upscale. The invitation screenshot has player annotations and nonstandard published dimensions, so its geometry result applies to that published image.

The Dota statuses in these fixtures are at bottom right. The top-region run therefore supplies a negative-region regression and no positive validation for League's top-right layout. Partial regions can establish only corroborated queue phases. Other situation decisions still require a full frame.

The four positive images return the same `Waiting` predictions as v0.14.1. The stronger control contract also passes in every region.

## Actual Reader timing

The [Reader record](queue-reader-v0.15.0.json) uses the same verified original profile-queue screenshot and actual asynchronous worker. It includes cached-model warmup, a single in-flight job, source timestamps, result-age acceptance and 125 ms polling. The tests run sequentially with no other OCR work active. These final reports use the source snapshot that includes session pause and resume gating, with hashes checked before and after evaluation.

| Discovery event | Time after first full capture |
| --- | ---: |
| Full-frame result received as Unknown | 1.129 s |
| Focused bottom-region capture submitted | 1.630 s |
| Accepted Waiting result received | 3.009 s |

Model warmup took 0.202 s before that first capture. In the separate already-focused run, warmup took 0.201 s, the first accepted reading arrived at 1.384 s, and the second accepted reading arrived 3.546 s after the first capture. The raw-log hashes and exact measurements are recorded in the JSON report.

The earlier v0.14.1 discovery measurement was 3.263 s. These measurements do not separate code effects from normal host timing variation, so they are repeated latency observations rather than a claimed speedup.

The timed Reader tests supply pixels. They do not perform live Windows or Linux capture, monitor selection, occlusion handling, UI rendering, playback or crossfades. Native capture interpolation and operating-system scheduling can change real input quality and latency.

## Supplied-text lifecycle and sequence coverage

The classifier tests cover bounded status labels, support controls, exact phrase normalization, split lines, chat rejection and original-coordinate mapping. The full match sequence passes through queue, ready check, selection, loading, combat, death, spectating, respawning, combat, victory while health is zero, results and requeue. It calls the production text classifier and temporal tracker rather than testing a separate model.

Additional regressions verify dialogue and reconnecting against old damage, defeat against zero health, stale positive health after a death banner, continued zero health after an outcome, requeue and loading followed by automatic HUD detection without a health API, and lingering custom death cues after victory.

The queue vocabulary includes conservative English, Spanish, French, German, Portuguese and Italian phrase mappings with the same layout and corroboration requirements. These added queue phrases are supplied-text regressions. They are not measured localized OCR accuracy or a publisher-verified vocabulary for every client. The separate pinned upstream translation corpus remains text-only validation.

## Remaining evidence gaps

The current image sets contain no positive screenshot validation for ready checks, active drafting, preparation, dialogue, cinematics, downed status, death, respawning, spectating, reconnecting, planning, crafting or idle warnings. Their supplied-text and state-priority tests establish code behavior, while real screenshots and recordings are still needed to measure recognition performance.

Current full-window League matchmaking pixels remain unverified. Available cropped or low-resolution third-party demonstrations do not establish the original viewport and readable current controls, so they are not included. Earlier inaccessible source assets were not bypassed or counted. Current non-English layouts and live Windows, X11 and Wayland sessions also need platform-specific validation.

The production full-frame sampling size misses most positive examples in the original corpus. This release does not resolve that general recognition-coverage gap. The next useful evidence is readable, source-verified current gameplay sequences and bounded sampling improvements tested against both the positive scenes and false-trigger controls.

Reproduction commands are in [tools/gameplay/README.md](../../tools/gameplay/README.md). All v0.14.1 reports remain unchanged.
