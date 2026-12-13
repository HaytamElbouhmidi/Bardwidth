# Bardwidth scenario verification

Version 0.16.0

Haytam Elbouhmidi, Mechanical Engineer

I keep the current activity, song choice and immediate playback response separate. A queue can call for calm music while an explicit song continues. A call can lower that song without replacing it. A prepared selection can wait through a lock without losing the user's Pause or Stop action.

## Playback and recovery

| Scenario | Implemented response | Verification |
| --- | --- | --- |
| Temporary connection failure | Retain the playback intent and retry with bounded backoff | Retry classification, delay and engine regressions |
| YouTube rate limit | Hold new online work while allowing prepared tracks | Maximum cooldown and ready-lookahead regression |
| Pause during local or online preparation | Retain the chosen song and hold its start | Deferred selection and Toggle regressions |
| Stop before a playlist import completes | Finish the library import without restarting playback | Import completion after Stop and Pause regressions |
| Lock while a local file is preparing | Retain preparation, require Play when configured and do not advance playback history | Engine policy and pending-local regressions |
| Output returns while an automatic pause is active | Keep the pending song held | Output recovery and history regression |
| A call and unrelated media are active together | Apply the strongest independently configured response | Pure policy and operating-system activity fixtures |
| Call ends after a manual pause | Preserve the manual pause | Existing policy ownership tests |
| Another virtual output plays audio | Observe only the selected scope | Selected, all, missing and second-output fixtures |
| Game starts a helper that produces audio | Exclude only verified descendants within the specific game installation | Process ancestry, identity reuse, root bounds and unknown-descendant tests |
| Controller activity with idle pause enabled | Count supported input and expose unavailable APIs | Controller state transitions and device parsing tests |
| Different recording volumes | Apply a static gain with conservative boost and peak limits | Mixer gain, seek, overlap and partial-analysis tests |
| Same recording has misleading metadata | Compare bounded local fingerprints against recent history | Gain-variant, different-music, silent, short and cancellation tests |
| A buffer became a repeat after it was prepared | Recheck it immediately before automatic playback | Catalog and engine selection integration |

Network retries do not establish that every public YouTube video will remain available. Prepared buffers are finite. Fingerprinting improves recognition of close recordings but does not establish identity for arbitrary remixes or altered audio. Static RMS and sample-peak adjustment is not a broadcast loudness or true-peak guarantee.

## Capture and situations

| Scenario | Implemented response | Verification |
| --- | --- | --- |
| Explicit native window selection | Retain one revalidated source while other apps gain focus | Source identity, geometry and native X11 fixture |
| Pinned window is covered or minimized | Retain identity without claiming fresh pixels | Visibility and capture-status regressions |
| Pinned source closes, PID is reused or selected display disappears | Wait for another selection without silent foreground fallback | Process birth, source-loss and monitor tests |
| Auto is off when selecting a source | Enable Auto and prepare the reader | Engine command integration |
| Native Wayland | Continue using the explicit portal source | Existing portal routing, format and lifecycle tests |
| League or another supported game waits for a match | Separate waiting, ready check, selection and preparation | Supplied-text rules plus separately reported original queue images |
| A dense game screen contains useful controls | Keep the first bounded words rather than discard the whole reading | Dense-text and corroborated menu regressions |
| Full-screen text is inconclusive | Reuse bounded full-screen pixels for existing strict visual cues | Original-image evaluation and visual rule tests |
| Document, text file, blank screen or unavailable capture | Keep a labeled current activity estimate | Existing desktop and live-reading regressions |
| Results, death or a lifecycle panel replaces combat | Preserve phase precedence and expire old combat evidence | Existing temporal regressions from v0.15 |

A native pin follows one window. A separate launcher and match window require a new selection or ordinary foreground following. The native picker is for Windows and X11. Wayland permission and source selection remain controlled by the desktop portal.

The original-image reports measure whether real pixels reach the decision rules. Constructed frames and supplied text test the rules themselves. Neither proves complete coverage of all games, languages, resolutions or hidden HUDs. Installed-title and Steam-tag metadata are separate from moment-to-moment recognition.

## Library, scans and filters

| Scenario | Implemented response | Verification |
| --- | --- | --- |
| Launcher metadata is unreadable or a scan limit is reached | Show a per-launcher explanation | Parser, bounds and report tests |
| Saved game is on a disconnected drive | Keep the entry and report unavailable location | Saved-location status tests |
| A removed game appears in a later scan | Keep it excluded until Restore | Existing scan exclusion regression |
| Game-only and anime-only choices cannot overlap | Explain the conflict without relaxing preferences | Discovery eligibility regression |
| Streaming permission restricts the available library | Use only reviewed exact releases and show exclusion counts | Permission, reviewed origin and metadata-mutation tests |
| All eligible recordings were recently played | Keep repeat history and offer explicit least-recent replay | Persistent rotation and controlled long-selection workload |
| Library JSON is damaged or missing but a backup exists | Open a recovery session and preserve the backup | Storage corruption, missing-primary and engine tests |
| Explicit restore or import | Preserve the previous file and retain a single writer | Writer-lock and restore regressions |
| Export points into the active data folder | Refuse to replace active data, backup or lock files | Export-path regression |
| User copies a diagnostic report | Include bounded technical state without private contents | Redaction regression with injected private values |

## Update transaction

The v0.16 updater records intended replacements and verified hashes before changing the installation. A recovery copy waits for the previous process to exit. The replacement must confirm successful UI startup before previous files can be removed. File-transition fault injection, modified-file detection, early exit, missing confirmation and successful confirmation have separate regressions.

This protection applies to updates initiated by v0.16 or later. Installing this version with an older updater still uses that older updater's transaction behavior. A damaged disk, externally deleted recovery files or hostile changes are outside a guarantee of automatic recovery.

## Evidence and remaining desktop checks

The release workflow checks formatting, strict compiler lints and the ordinary test suite on Windows and Linux. Linux adds native X11 capture, PipeWire ABI compatibility, an isolated PulseAudio server and actual native-interface screenshots. The source fixture labels sample songs and activity rather than presenting them as a live game session.

This development workspace cannot open the local display or audio sockets needed for those native tests. Their results come from the release runner. Physical Windows WASAPI routing, communication events, lock and suspend, Bluetooth changes, USB DAC removal, controller variants and multiple physical displays still require desktop testing.

The [controlled resource workload](../tests/resources/README.md) uses a generated 5,000-song catalog and 1,000 selections. It records queue, history, selection and bounded audio-analysis costs. It does not capture a game, stream YouTube, open an output or measure game frame rates.

Windows publisher trust needs the maintainer's verified publishing identity. Linux package updates need the missing original key or a reviewed replacement and one-time trust migration. The current top-50-per-Steam-tag audit remains incomplete. Those requirements are tracked separately from the passing code checks.
