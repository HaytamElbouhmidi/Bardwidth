# Matchmaking recognition and latency

Version 0.14.1

Haytam Elbouhmidi, Mechanical Engineer

Evaluation date: December 12, 2026

## Findings

The focused bottom-region reader recognized `Waiting` in all four original Dota 2 queue screenshots. It produced no false `Waiting` result in five ordinary Dota 2 gameplay controls. The previous full-frame sampling size recognized none of the four queue screenshots, because the queue labels and timers became too small for the OCR model. The [full](queue-full-v0.14.1.json), [bottom](queue-bottom-v0.14.1.json) and [top](queue-top-v0.14.1.json) reports preserve every recognized line, bounding box and prediction.

The measured automatic discovery path reached an accepted `Waiting` observation **3.263 seconds after the first full-frame capture**. That path includes the unsuccessful full-frame read, the next eligible focused capture, OCR and delivery through the actual Reader worker. A separate run that began with the successful focused region delivered its first accepted result in **1.377 seconds**. The [Reader timing record](queue-reader-v0.14.1.json) contains the exact measurements and raw-log hashes.

These are development and regression measurements on a small English-language fixture set. They do not establish recognition accuracy across the supported catalog, current League clients, localized interfaces or arbitrary gameplay recordings.

## Source material

The [queue manifest](queue-corpus.json) records the original URLs, SHA-256 values, expected state and provenance. No screenshot is redistributed in the repository.

| Fixture | Original source | Published dimensions | Relevant display |
| --- | --- | --- | --- |
| `dota2-queue-2023` | [ValveSoftware issue 7841](https://github.com/ValveSoftware/Dota2-Gameplay/issues/7841) | 1440 × 900 px | Profile panel with the active queue label and timer at bottom right |
| `dota2-queue-2023-second` | [ValveSoftware issue 7841](https://github.com/ValveSoftware/Dota2-Gameplay/issues/7841) | 1440 × 900 px | Main menu with the active queue label and timer at bottom right |
| `dota2-confirming-2026` | [ValveSoftware issue 36616](https://github.com/ValveSoftware/Dota2-Gameplay/issues/36616) | 1920 × 1080 px | Dimmed queue behind a match-creation confirmation dialog |
| `dota2-invite-2025` | [ValveSoftware issue 23909](https://github.com/ValveSoftware/Dota2-Gameplay/issues/23909) | 2439 × 1681 px | Queue behind a lobby-invitation dialog, with a player-added circle around the timer |
| Five `no-queue-570-*` controls | [Dota 2 publisher store screenshots](https://store.steampowered.com/app/570/) | 1920 × 1080 px | Ordinary gameplay without a visible matchmaking queue |

The first four images were posted by players on Valve's issue tracker. They are first-hand screenshots, not publisher-authored reference images. They are marked as development examples because I used their observed OCR segmentation to refine the classifier. The invitation image is annotated and has nonstandard published dimensions. Its original full-window bounds are unknown, so its geometry result applies to the published image.

## Sampling and classification

The evaluator uses the production `text_sample_geometry` function. It crops the original screenshot before resizing with a triangle filter, then calls the production region-aware OCR and classifier. A 16:9 full frame uses 384 × 216 px. Focused regions preserve aspect ratio, stay within 640 × 216 px and do not upscale.

The bottom region covers the right half and bottom 22 percent of the image. The top region covers the right half and top 22 percent. OCR bounds are restored to the original viewport before the classifier sees them. This prevents a small caption inside a crop from becoming a large central banner. Partial regions can establish `Waiting` or return `Unknown`. Other scene decisions require a full frame.

An accepted waiting state needs a specific queue status and supporting evidence. Compact search labels require a nearby clock or cancel control. A large explicit waiting-for-players banner can qualify on its own. A match-found prompt needs acceptance controls and a second ready-check signal. MOBA champion selection needs a specific selection heading, a countdown and its lock, ban or confirmation control. Generic Play, Find Match, Queue, Lobby and Ready controls do not establish active matchmaking.

Dota places its queue timer on the same row as the selected mode and region. The classifier accepts a normal, ranked or bot-match summary only near an explicit queue status in the bottom-right panel. The OCR model sometimes separates that timer into an adjacent line and drops the colon. Existing line-joining rules can restore those adjacent pieces at a similar size. Loose numbers elsewhere do not become a generic queue timer.

## Screenshot results

| Production geometry | Queue screenshots recognized | False waiting results in gameplay controls | Median OCR and classification time | Measured range |
| --- | ---: | ---: | ---: | ---: |
| Full frame | 0 / 4 | 0 / 5 | 1.048 s | 0.777 to 1.155 s |
| Bottom region | 4 / 4 | 0 / 5 | 1.310 s | 1.056 to 1.515 s |
| Top region | 0 / 4 | 0 / 5 | 1.038 s | 0.842 to 1.500 s |

All four queue statuses are located near the bottom of these Dota screenshots. The top-region run checks the partial capture behavior and false-waiting controls. It supplies no positive evidence for League's top-right client layout.

| Queue screenshot | Focused OCR dimensions | Result | Time |
| --- | --- | --- | ---: |
| Profile queue | 640 × 176 px | Waiting | 1.484 s |
| Main-menu queue | 640 × 176 px | Waiting | 1.515 s |
| Confirming match | 640 × 159 px | Waiting | 1.364 s |
| Invitation overlay | 640 × 194 px | Waiting | 1.056 s |

The application crate was built in its test profile with OCR and numeric dependencies optimized at level 2. `RTEN_NUM_THREADS=1` was used. The reports retain source hashes and build context. These timings are measurements on the evaluation host, not a hardware guarantee.

## Automatic discovery timing

The ignored Reader test replays the verified profile-queue screenshot through the actual worker, with one in-flight job, capture timestamps, result-age checks and 125 ms polling. It starts with a full frame, receives `Unknown`, and waits until the next eligible focused capture. The exact result is in [queue-reader-v0.14.1.json](queue-reader-v0.14.1.json).

| Event | Time after the first full capture |
| --- | ---: |
| Full-frame result received as Unknown | 1.260 s |
| Focused bottom-region frame captured | 1.761 s |
| Accepted Waiting observation received | 3.263 s |

Model warmup took 0.229 s before the first capture. In the separate already-focused run, warmup took 0.201 s and the first accepted reading arrived 1.377 s after capture. Its second accepted observation arrived 3.380 s after the first capture.

The timed tests exercise the Reader worker and source-coordinate restoration. They do not perform live Windows or Linux window capture, playback, crossfading or UI rendering. Platform capture interpolation and foreground scheduling can affect the actual input and latency.

## General scene regression

The complete 54-frame publisher corpus produced **no changed predictions** relative to version 0.14.0. Its 35 abstention controls produced zero false event triggers. Two of the 19 positive scenes were recognized, leaving the existing 17 misses. The [full application regression report](results-full-app-0.14.1.json) retains those failures. This queue update does not resolve the broader gameplay-recognition coverage gap.

The queue classifier also has 13 supplied-text and geometry tests covering positive queues, ready checks, champion selection, menu and chat exclusions, compact labels, split lines, clocks, coordinate restoration and the restriction on partial scene inference.

## Remaining coverage

Current League client pixels remain unverified. Riot's [Hextech UI article](https://www.riotgames.com/en/news/under-hood-league-client%E2%80%99s-hextech-ui) and [client test-pipeline article](https://www.riotgames.com/en/news/running-automated-test-pipeline-league-client-update) describe the ready-check and client workflows, but their linked original GIF and test video returned HTTP 404 during acquisition. The original GDC client presentation returned HTTP 403, and a university-hosted original screenshot source returned HTTP 503. None of those unavailable images is counted in the results.

The next useful additions are recent full-window League screenshots for searching, accepting a match and champion selection, plus canceled queues, current Blizzard and Epic queue layouts, localized labels and live capture checks. Existing supplied-text tests establish classifier behavior, while those screenshots and live sessions are needed to measure recognition coverage.

Reproduction commands and verified input retrieval are documented in [tools/gameplay/README.md](../../tools/gameplay/README.md).
