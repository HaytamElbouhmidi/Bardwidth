# Bardwidth v0.20.0 development

Author: Haytam Elbouhmidi, Mechanical Engineer

**Draft for the current development source.** v0.20.0 has not been published. The current download links still provide [v0.19.0](https://github.com/HaytamElbouhmidi/Bardwidth/releases/tag/v0.19.0). Runtime checkpoint `c24cda8` has passed native validation. The broader recognition release gate, live-session verification and production publication remain open.

This version changes session startup, recording rotation, automatic scene transitions, monitor selection and local League data. It also expands diagnostics so a playback policy response can be distinguished from the actual music-selection decision.

## Fresh Play and explicit resume

When nothing is playing, **Play** chooses music for the current game or app context. It uses saved playback history when selecting that song. A paused current song still resumes through Play.

**Resume last song** is a separate action under **Queue** and **Settings** when a saved session is available. It returns to that saved recording and position after any required audio preparation. An unavailable saved entry is reported. Missing local files encountered during automatic startup retain the bounded fallback path, while a failed direct song choice keeps its error visible.

An explicit song choice and **Play next** remain user intent. A changed scene must not silently replace those choices while their audio is being prepared. Stop, queue removal and disabling automatic work retain their respective cancellation behavior.

## Recording rotation across sessions

The saved library retains up to **1,024 distinct played or skipped recordings**, ordered by playback sequence. History survives restarts and does not expire after four hours or depend on the wall clock moving forward.

Automatic selection excludes the current recording, queued copies and up to **64 recent recordings in the current matching pool**. That exclusion window shrinks for a small pool so an appropriate alternative remains available. Selection favors unplayed or least recently played eligible matches. A finite collection can rotate through its suitable tracks again without clearing the saved history.

Mood and energy fit, source, music category, likes, dislikes, genre and permission restrictions still apply. Artist and album variety remain ranking preferences. Recording aliases and bounded local audio fingerprints continue to help reject duplicate uploads. Their matching remains conservative and does not establish universal identification of altered audio.

## A provisional queue and timely scene changes

**Possible next songs** shows up to five current suggestions. A fresh scene can reorder that shortlist or choose another eligible recording outside it. Preparing a suggestion does not make it a permanent choice for a later scene.

**Follow screen** can start an appropriate transition before the current song ends. The response depends on the evidence and scene:

| Context | Minimum current-song playback | Additional short hold | Fade cap |
| --- | ---: | ---: | ---: |
| Fresh confirmed urgent cues, such as Combat, LowHealth, Death or a clear win or loss | 1.5 s | 0 s, or 0.5 s for a HUD cue | 0.75 s |
| Confirmed menu, matchmaking, preparation, loading or reconnecting phase | 1.5 s | 0 s | 0.75 s |
| Entering gameplay after a recent match-staging phase | 1.5 s | 0.25 s | 0.75 s |
| Planning or crafting | 4 s | 0.5 s | 1.5 s |
| Ordinary sustained motion | 12 s | 3 s | 2 s |

These holds follow scene confirmation and are separate from recognition, search and audio preparation time. The configured ordinary fade can shorten the cap. A held or expired cue cannot start a new scene transition. Prepared starts are checked again against the current context and playback permission before they begin.

A manually chosen song, **Play next**, a pause, a disabled automatic queue and **Related to current song** retain their own behavior. A song that already fits can continue. Dialogue and cinematics use the interruption preference instead of forcing a new song.

The player now shows the actual adaptive status, including waiting for a fresh reading, confirming, finding a better match, preparing, fading and keeping a suitable current song. A new context can start a fresh bounded discovery attempt after an earlier context exhausted its search budget.

## Automatic display selection

**Games → Monitor to follow → Follow the game's display (automatic)** follows the display containing the greatest part of the verified native game window on Windows and X11. It can follow that same window when it moves between connected displays. A briefly unavailable executable identity receives a bounded retry.

Selecting a named monitor remains an explicit capture restriction. Bardwidth waits for a disconnected saved display to return or for another display to be selected. Pinned windows keep their verified process identity, fresh screen reads require visibility, and choosing a fixed monitor clears a prior window pin. A covered, minimized or unavailable source does not become fresh screen evidence.

Native Wayland continues to use the desktop's explicit screen-sharing picker. An active shared source retains its existing scope and takes precedence over ordinary monitor selection.

## Automatic local League data

On Windows, local match data is enabled automatically for a verified active **League of Legends.exe** window. A saved explicit opt-out remains off. The League profile exposes **League game data → Follow local match events and player state**.

The local adapter uses Riot's documented [Game Client Live Client Data API](https://developer.riotgames.com/docs/lol#game-client-api_live-client-data-api). It reads the active player's health, dead state, respawn timer, scores and uniquely attributable local champion takedowns. It provides immediate fresh Death, subsequent Respawning, confirmed LowHealth and bounded Combat evidence from material health loss or a fresh local takedown. It does not infer a boss or match outcome from a kill.

Each observation retains its request-start timestamp and a short expiry. A frozen game clock cannot renew it. Connecting during a match seeds prior history. The first available event history also seeds an event-time floor, preventing delayed old events from replaying earlier score-only evidence. Once event history is available, aggregate score changes cannot renew the same takedown. Score fallback is limited to a continuous response series that has never supplied event history.

Fresh local data can remain useful through a pixel-capture failure until its own expiry. Supported screen lifecycle and outcome cues retain priority. Unavailable local data is reported while screen recognition continues. The fixed loopback HTTPS connection retains certificate validation, bounded requests and no account credentials. It is not used for remote gameplay videos or console streams.

Local-data adapter and Reader tests do not establish a measured live **League of Legends ARAM: Mayhem** session. That runtime verification remains outstanding.

## Diagnostics version 2

The diagnostic report separates the interruption policy from the adaptive music decision. An interruption response of **Keep** concerns calls, dialogue or other audio. The separate adaptive status records whether Bardwidth is waiting, confirming, searching, preparing, switching or retaining a fitting song.

The report includes:

- Desired music energy and mood, current song age, track-start count and automatic scene-transition count.
- Local League data availability and the current preparation or buffering state.
- Capture polls, actual visual and text attempts, verified frames and latest sample ages.
- Automatic display-follow status, explicit monitor selection, output scope and filter counts.
- Up to 256 recent entries containing state changes and a 30-second heartbeat when the state is unchanged.

Reports remain user-initiated and can be reviewed before sharing. They omit screenshots, OCR text, window titles, filenames, personal paths, track identities, device names and account details.

## Recognition evidence and remaining limits

Historical source labels, reports and failed runs remain unchanged. The independent v0.19.0 follow-up still records **0 of 7** positives, with **0 false scenes on 5 controls**. Those images became development examples for v0.20.0, so a later improvement on them is not an independent generalization result.

The frozen `d52bc10f` development checkpoint replayed all **265** selected development originals. It matched **13 of 103 Menu** labels and **13 of 41 Planning** labels, with **0 false Menu or Planning scenes across 121 non-target rows**. Four predictions improved from the preceding `de276152` checkpoint and none regressed. The original seven positives reached **5 of 7**, with **0 of 5** control false scenes. The required seven-positive gate is therefore still incomplete.

Both native platforms passed **23 of 24** required Reader cases at `d52bc10f`. The same additional Monster Train 2 Planning case failed on both. Its full primary and detail OCR output is preserved.

The complete [c24cda8 replay](https://github.com/HaytamElbouhmidi/Bardwidth/actions/runs/49208134939) retains the same 265 original images and labels. It matches **13 of 103 Menu** and **16 of 41 Planning** labels, or **29 of 144** target scenes, with **0 false target scenes on 121 non-target rows**. Exactly three Planning predictions improve and none regress from d52bc. The original seven positives remain **5 of 7**, with all five controls abstaining. All 20 examples carrying a navigation-map family label remain missed, so these gains do not resolve graphical map coverage.

The later `c24cda8` runtime source passed [native workflow 49205037630](https://github.com/HaytamElbouhmidi/Bardwidth/actions/runs/49205037630). Windows passed **705 unit tests**, and Linux passed **746**, with zero failures. Both platforms passed all **24 required Reader cases**, including that repaired Planning example. Their maximum capture-to-observation ages were **1,002.421 ms on Windows** and **1,501.660 ms on Linux**, within the unchanged 2,400 ms worker deadline. These fixture timings exclude operating-system capture and live gameplay.

The [runtime evidence report](../tests/gameplay/RUNTIME-REPORT-0.20.0.md) retains exact timestamps, the earlier native Clippy failures, the local build3 Reader failure and its 3,223 ms synchronous diagnosis. Native-runner success does not erase that local deadline limit. It also records all fourteen current UI captures with their exact source and image hashes.

The guarded eligibility cache reduced recorded median song-selection cost from **26.965 ms to 1.017 ms** in the controlled 5,000-song workload. Median provisional-queue refill cost changed from **29.089 ms to 2.779 ms**. The [resource record](../tests/resources/runtime-0.20.0/REPORT.md) preserves both runs, their different tie-breaking seeds and scope. These are controlled local measurements, not game frame-rate or universal CPU guarantees.

The [frozen checkpoint report](https://github.com/HaytamElbouhmidi/Bardwidth/blob/14abed91fc0cffe727e8c9a20644d55b6e53c5d9/tests/gameplay/development-reader-repair-0.20.0/REPORT.md) retains all selected inputs, exact source and model hashes, changed predictions and failures. Sequential discovery on still images does not measure native capture latency, asynchronous Reader freshness or live gameplay accuracy. The original 96-image selection remains unscored and has curator-to-implementer exposure. The separate mandatory independent evaluation requires its own frozen candidate and blind selection. Neither set supports a completed coverage claim here.

## Installation, updates and publication

The current Windows and Linux portable update paths continue to verify the official release, package contents and hashes, with startup-confirmed recovery on supported installed versions. Automatic checks remain optional and off by default. Appearance settings, library data and saved preferences remain separate from application replacement.

The native Windows compatibility checks and all 22 Linux installer checks passed for `c24cda8`, including the test of the actual built archive. Production v0.20.0 release publication remains pending. The original Linux package-signing key remains unavailable, so system feed publication still requires key recovery or a separately reviewed trust migration. Trusted Windows signing and Microsoft Store publication still require the configured maintainer identities and external account setup. This development work does not claim those external requirements are resolved.

See the [README](../README.md), [Windows publishing guide](windows-publishing.md) and [release maintenance](release-maintenance.md) for the current installation paths and publishing requirements.
