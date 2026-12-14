# Bardwidth v0.20.1

This update corrects overly frequent automatic song changes, repeated selections from small mood pools, and faint transitions. It also adds optional verbose logging, visible diagnostic copy feedback, and a Windows recovery path for blank game captures.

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

## Optional verbose logging

Open **Settings → Troubleshooting → Verbose logging** to include more detail in copied diagnostic reports. The setting is off by default and saves with other preferences. It can be changed while music is playing.

Detailed reports identify the current recording and candidate with anonymous labels that correlate within the logging session. They record why a song was held or replaced, candidate fit and repeat rejection, preparation state, configured fade, capture recovery and fresh game-data availability. A baseline recent-history snapshot helps distinguish earlier plays from tracks started while verbose logging was active.

The detailed history is limited to 2,048 entries. Sampled entries are rate limited to once per second, with a five-second heartbeat when the state is unchanged. Actual song starts also have a bounded event buffer so a rapid restart can be retained between samples. The extra history stays in memory and does not continuously write a log file. Turning verbose logging off clears its detail and resets the anonymous labels.

To collect a useful report, enable the option before reproducing a problem, play through the affected sequence, and select **Copy diagnostic report** before closing Bardwidth. The report includes whether logging was enabled and whether older entries were dropped. Screen contents, OCR text, song titles and personal paths remain excluded.

## Validation

Regression coverage includes sustained game-state sequences, delayed playback invalidation, repeated death and recovery, persistent rotation across a heterogeneous 44-recording library, the logging checkbox and copy button's actual pointer interactions, audio fade samples and Windows capture recovery guards. Verbose logging checks cover saved preferences, bounded histories, transient rejections, anonymous recording correlation and private-data exclusion.

A controlled engine replay uses the reported scene changes from session seconds 521 through 750 with a representative 19-recording library. It exercises the production transition selector and track-start completion handler, producing three automatic changes at seconds 528, 636 and 689. Each start meets the minimum listening interval and uses a different recording. This checks the reported oscillating cue pattern without reconstructing private track identities. A separate 88-selection test visits all 44 recordings in its mixed library across mood changes and saved-session reloads.

Native validation at source `cab4aa24a3d6dead374f8d9abcd3772d8415900e` passed in [Desktop builds run 49216443572](https://github.com/HaytamElbouhmidi/Bardwidth/actions/runs/49216443572):

| Check | Windows | Linux |
| --- | --- | --- |
| General unit suite | 738 passed, 0 failed | 780 passed, 0 failed |
| Required asynchronous Reader cases | 24 passed, 0 failed | 24 passed, 0 failed |
| Supplied-frame Reader observations | 48 | 48 |
| Maximum observed Reader age | 1,379.597 ms | 1,251.064 ms |
| Formatting and Clippy | Passed | Passed |

Reader ages remained within the unchanged 2.5-second lifecycle freshness limit. The builds also verified packaged recognition models, updater compatibility and native platform integrations. Twelve native interface screenshots retain their [capture provenance](https://github.com/HaytamElbouhmidi/Bardwidth/blob/main/tests/ui_screenshots/manifest-0.20.1.json), including an actual click on the verbose logging checkbox followed by the diagnostic copy confirmation.

The [controlled resource workload](https://github.com/HaytamElbouhmidi/Bardwidth/blob/main/tests/resources/results-0.20.1.json) selected 1,000 distinct recordings across 1,000 selections from 5,000 records. On that Linux runner, single-song selection had a 13.788 ms median and a 15.036 ms 95th percentile. A five-song flexible preview had a 21.563 ms median and a 26.378 ms 95th percentile. These measurements exclude live capture, network delivery and audio output and do not establish gameplay frame rates.

Visual recognition remains partial. The classifier and cue freshness limits are unchanged in this patch. The [v0.20.0 recognition report](https://github.com/HaytamElbouhmidi/Bardwidth/blob/main/tests/gameplay/REPORT-0.20.0.md) retains the separate 265-image evaluation and its limitations. Playback regressions do not replace that measure of visual recognition.

## Install or update

On Windows, open **Settings → App updates → Check for updates → Update and restart**. For a new installation, extract **Bardwidth-Windows-x64-full.zip** and open **Bardwidth.exe**. Keep the extracted files together.

Linux portable installations from v0.18.0 use the same update controls. New installations and migration from the original package layout follow the [Linux setup guide](https://github.com/HaytamElbouhmidi/Bardwidth#linux-setup). Automatic update checks remain optional and off by default.

The original Linux package-signing key remains unavailable, so the old APT, RPM and pacman feeds cannot advance under that identity. The portable update route remains available. Windows publisher signing and Microsoft Store publication still depend on the maintainer identity setup documented in [Windows publishing](https://github.com/HaytamElbouhmidi/Bardwidth/blob/main/docs/windows-publishing.md).
