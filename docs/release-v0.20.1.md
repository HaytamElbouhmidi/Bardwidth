# Bardwidth v0.20.1

This update corrects overly frequent automatic song changes, repeated selections from small mood pools, and faint transitions. It also adds visible feedback when a diagnostic report is copied and a Windows recovery path for blank game captures.

## Let songs develop

Game readings can change immediately without starting another song. Automatic playback now keeps its own musical continuity while leaving the existing cue freshness requirements intact.

| Situation | Minimum current song time | Confirmation before changing |
| --- | --- | --- |
| Confirmed combat, danger or match outcome | 25 seconds | 1 second, or 2 seconds for a HUD cue |
| Ordinary scene change, death, respawn or recovery | 45 seconds | 10 seconds |
| Preparation | 45 seconds | 8 seconds |
| Motion or local match baseline | 60 seconds | 20 seconds of continuous observations |
| Genuine first queue or gameplay entry | At least 5 seconds and the fade duration plus 3 seconds | Fresh confirmed phase entry |

A downshift after pressure also waits until 30 seconds have passed without another confirmed pressure cue. Brief gaps between combat events do not repeatedly switch to calm music. Death, respawn and recovery cannot rearm the fast new-match transition. A four-second fade gives a seven-second minimum for a genuine new phase.

These are minimum listening and confirmation intervals, not guaranteed event-to-audio latency. A suitable recording must still be available or finish preparing. The current song continues while a replacement is prepared. A delayed replacement is discarded if another song has already started, the scene no longer fits, or the recording has become too recent.

Small lyric or tempo preference differences no longer justify cutting an otherwise suitable song. Explicit song choices, Play next requests, pause and fixed-intensity settings retain priority.

## More variety across scenes and sessions

Automatic selection now considers recordings at the requested or adjacent energy. An exact mood remains a preference, without hiding other suitable music behind a tiny group of exact matches. The opposite energy extreme is used only when no closer option is available.

Within that suitable pool, unheard and least recently played recordings take priority over another exact mood replay. The last 12 distinct recordings are protected across mood changes when selecting an optional mid-song replacement. If there is no fresh improvement, the current song continues. At a natural song ending, a small library can still revisit its oldest eligible recording.

The persisted listening history, recording alias checks, filters, dislikes and manual requests remain in use. When fewer than three suitable recordings are outside the recent discovery window, bounded background discovery can seek more music. The existing two-minute search throttle remains in place.

## Clearer fades and copy feedback

Automatic transitions now honor the selected crossfade duration instead of applying a hidden 0.75-second cap. The default remains four seconds, adjustable from 0.5 to 12 seconds. A smooth equal-gain curve produces a clearer handoff with a midpoint dip, while retaining user volume, measured track normalization and output headroom.

After **Copy diagnostic report** is clicked, the button shows **Copied** and a nearby message confirms **Diagnostic report copied to clipboard.** The feedback remains visible for four seconds, and the button can be used again immediately.

## Recover blank Windows game captures

The Windows capture backend previously kept retrying a game window's client surface even when the call succeeded but returned blank pixels. It can now try the visible display surface restricted to that same target window's client rectangle.

Recovery requires a foreground window on the selected display. Window identity, focus, geometry, monitor containment and occlusion are checked before and after copying. Blank or sparse artifact images remain rejected. Background pinned capture keeps its window-only path. A working source is reused, with capture buffers recreated after source or geometry changes.

This adds a concrete recovery path for GPU-rendered windows. It does not establish that every protected or exclusive GPU surface can be captured. A live ARAM: Mayhem session with physical audio output remains distinct from the automated checks.

## Diagnostic report version 3

The report adds configured crossfade duration, current song age in retained events, local match-data readiness in event changes, deduplicated eligible recording counts, recent rotation counts, and visible-display fallback attempts and successes. These fields help distinguish an unsuitable reading, a held musical phrase, an exhausted candidate pool and a failed capture source.

Reports continue to omit screenshots, OCR text, song identities, paths, device names and account details. Only bounded counters and state history are included.

## Validation

Regression coverage includes sustained game-state sequences, delayed playback invalidation, repeated death and recovery, persistent rotation across a heterogeneous 44-recording library, the copy button's actual pointer interaction, audio fade samples and Windows capture recovery guards. Native Windows and Linux validation results are recorded here after the release candidate completes.

Visual recognition remains partial. The classifier and cue freshness limits are unchanged in this patch. The [v0.20.0 recognition report](https://github.com/HaytamElbouhmidi/Bardwidth/blob/main/tests/gameplay/REPORT-0.20.0.md) retains the separate 265-image evaluation and its limitations. Playback regressions do not replace that measure of visual recognition.

## Install or update

On Windows, open **Settings → App updates → Check for updates → Update and restart**. For a new installation, extract **Bardwidth-Windows-x64-full.zip** and open **Bardwidth.exe**. Keep the extracted files together.

Linux portable installations from v0.18.0 use the same update controls. New installations and migration from the original package layout follow the [Linux setup guide](https://github.com/HaytamElbouhmidi/Bardwidth#linux-setup). Automatic update checks remain optional and off by default.

The original Linux package-signing key remains unavailable, so the old APT, RPM and pacman feeds cannot advance under that identity. The portable update route remains available. Windows publisher signing and Microsoft Store publication still depend on the maintainer identity setup documented in [Windows publishing](https://github.com/HaytamElbouhmidi/Bardwidth/blob/main/docs/windows-publishing.md).
