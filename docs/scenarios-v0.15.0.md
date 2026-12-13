# Bardwidth scenario verification

Version 0.15.0

Haytam Elbouhmidi, Mechanical Engineer

I separate the current activity, the selected music and the immediate playback response. A recognized dialogue can remain visible while the existing song is lowered. A queued song can remain prepared while the computer is locked. This avoids making every short activity change a request to replace the music.

## Scenario coverage

| Scenario | Implemented response | Verification |
| --- | --- | --- |
| Calm or tense context with game or anime filters | Retain actual energy, mood and scene terms in every category search | All category variants, all 28 situation values and related-song metadata regressions in `src/discovery.rs` |
| Queue, ready check, selection, loading and preparation | Distinct activity labels and calm defaults, with corroborated controls and layout | Supplied-text positive and negative tests, a temporal match sequence and separately reported original Dota screenshots |
| Downed, dead, spectating and respawning | Distinct phases with health freshness and phase precedence | Tracker sequence and stale-positive-health regression |
| Victory while health is zero | A supported result overrides obsolete health and combat evidence | Temporal result regression, including zero-health samples after the result expires |
| Quiet tension, planning, crafting and inventory | Preserve contextual mood without requiring movement | Supplied-text gates and search/mood regression, real game coverage remains limited |
| Dialogue, cinematic or reported call | Keep, lower or pause according to saved preferences | Pure policy tests, mixer sample tests and engine integration |
| Another application playing audio | Read real activity and exclude the identified game process | Attribution tests and an isolated PulseAudio integration gate using a synthetic tone |
| Unknown audio attribution | Keep the signal unavailable | Exclusion-generation and missing-signal tests |
| Manual Pause followed by an automatic recovery | Keep the manual pause | Mixer and engine ownership tests |
| Stop during buffering or device loss | Cancel the pending start | Engine tests using real decoded audio fixtures and deferred local selections |
| Lock, suspend and wake | Pause playback, clear retained screen samples, stop pixel copying and require Play by default | Capture generation barriers, retained portal authorization, fresh-frame and buffered-song tests, plus an unavailable-service live watcher test |
| Selected output disconnects | Preserve the track and wait, with default-output fallback opt-in | Mixer replacement and deferred-start tests, physical device cases remain manual checks |
| Current default output changes | Freeze before an application-initiated route replacement | Endpoint comparison and recovery path, Linux server routing has the limitation below |
| Brief focus change between apps or displays | Retain a fully visible eligible native game for at most 5 seconds | Geometry and timer regressions, native X11 integration gate |
| Partial overlay, hidden window or missing selected display | Preserve only bounded identity where appropriate and expose capture status | Visibility, selected-monitor and capture-source tests |
| Native Wayland or Xwayland on Wayland | Use the explicit portal source for pixels | Routing and format tests, desktop-specific portal interaction remains a live check |
| Blank screen, text file, document or unknown activity | Always retain a labeled current estimate | Desktop-context and live-reading regressions |
| Same gameplay continues for many songs | Keep recent recordings excluded and vary fitting artists or albums | Long rotation, reupload, cache eviction and saved-history tests |
| All eligible music was played recently | Offer an explicit least-recent replay | Filter-preserving replay tests with likes, dislikes, source and current-song exclusions |
| Filter changes while a song waits for its output | Cancel the now-ineligible pending selection | Deferred-start engine regression |

## Timing and continuity

The current reading and the current song have different timing. OCR requests are spaced between 0.75 and 2 seconds according to the previous read cost. Lifecycle observations have a short freshness window. A current reading can update before a song crossfade becomes eligible.

Confirmed queue and preparation phases can replace an unsuitable automatic song after at least 5 seconds of playback. Ordinary gameplay keeps the longer transition hold. Narrative scenes use the immediate playback policy instead of forcing an early track replacement. Explicitly requested songs retain their priority.

Reported lock and suspend signals stop screen sampling while retaining the selected Wayland portal source and its authorization. A new frame is required after resume. Capture can resume after unlocking independently of the default playback hold that waits for Play.

Screen geometry tests cover ordinary, ultrawide, scaled and split-window bounds. They establish coordinate and visibility behavior. They do not establish OCR accuracy for every display size, HDR mode, custom HUD or language. The original-image corpus and timing reports are linked from [the evaluation guide](../tools/gameplay/README.md).

## Platform checks

The release workflow runs strict code checks and ordinary tests on Windows and Linux. Linux also runs native X11 foreground and overlay capture through Xvfb, native PipeWire layout checks, and an isolated PulseAudio activity test. The Pulse fixture creates only a private null sink and a synthetic tone. It refuses a server with hardware sinks.

The execution environment used during development cannot create local display or audio sockets. The headless watcher check confirms that this failure yields unavailable signals and a bounded shutdown. Native X11 and Pulse checks therefore belong to the release runner, rather than being reported as local live successes.

Actual Windows WASAPI activity, communication events, lock and suspend notifications, Bluetooth changes, USB DAC unplugging and multiple physical monitors still require a real desktop validation pass. A successful build does not prove those hardware interactions.

Windows communication monitoring observes actual events after registration. An existing call at startup may initially be known only through audible activity. Linux requires the desktop audio server and session service for their respective signals. Unsupported global Wayland activity remains unavailable.

Linux audio servers may move a virtual default stream before the polling observer notices the change. Selecting an explicit hardware output is the stronger choice when any speaker routing is unacceptable. Windows stable output IDs depend on an unambiguous mapping to the audio backend's exposed device name.

## Recognition limits

Supplied-text and constructed-layout regressions exercise the decision rules. Original screenshots measure whether OCR and visual cues actually reach those rules. The measurements remain separate. The current source set does not demonstrate reliable recognition across every supported title, the requested full Steam-tag rankings, or all current League client layouts.

Signals can be absent when a game hides its HUD, a capture source is protected, a portal stops sharing, an overlay covers the source, or a phrase is unsupported. Bardwidth shows an activity estimate and capture status in those cases. It does not interpret unchanged pixels as an unresponsive application or an absent user. Windows unresponsive status requires the operating system's window-response evidence.

## Distribution dependencies

Windows publisher trust still requires the maintainer's identity-verified signing or Store account. Linux production package feeds still require the missing signing identity or a separately reviewed trust migration. The existing updater and packaging tests remain in the release gates, while these external dependencies remain documented in the main README.
