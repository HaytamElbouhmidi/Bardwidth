# Bardwidth v0.20.1

Author: Haytam Elbouhmidi, Mechanical Engineer

**Draft corrective patch based on the published v0.20.0 release.** This version is not yet published. Build, native validation and live-session verification remain pending. The existing release, source commit `8ea8e8c35e0dff6d47b5c0a5b11784fc18a1d22f`, remains the reference for these corrections.

## Steadier music during a match

Brief alternation between a confirmed combat cue and a provisional quiet baseline could cause repeated song changes in v0.20.0. Death, respawning and recovery could also be mistaken for entry into a new match, which reopened the shortest transition timing.

This patch separates scene freshness from musical continuity. A local game-data cue still expires at its original timestamp. A missing or expired cue does not acquire a longer lifetime to keep a song playing. The music decision instead waits for appropriate continuity before starting another track.

| Context | Minimum residence in the current song | Required sustained context | Fade cap |
| --- | ---: | ---: | ---: |
| Real match entry or match staging | 2 s | Fresh supported context | 2 s |
| Confirmed combat, boss, low health or comparable pressure | 8 s | Existing evidence confirmation | 3 s |
| Victory, defeat or results | 8 s | Fresh confirmed result | 3 s |
| Downed, death, respawning or spectating | 20 s | 6 s | Configured crossfade |
| Recovery | 30 s | 6 s | Configured crossfade |
| Provisional quiet baseline or motion estimate | 30 s | 20 s | Configured crossfade |

These are minimum eligibility conditions, not a promise to replace a song at each threshold. The current song continues when it already fits the scene. Related combat states share a musical phrase, as do death and respawn states. A short recovery cue alone cannot complete the sustained-context requirement. Missing or contradictory readings reset continuity, and source, genre and match-data resets discard earlier confirmation time.

The configured crossfade is used for ordinary changes, with a default of 4 s. Match entry and urgent changes cap that setting at 2 s and 3 s respectively. A lower configured fade remains lower. These changes replace the previous 0.75 s event cap.

Seeking forward cannot immediately bypass the residence guard after a new track starts. Explicit Play, Resume last song and Play next retain their priority over optional automatic changes.

## Recent recordings and queued intent

Recent history is applied across eligible recordings before mood ranking and preparation reservations. Optional scene changes do not reopen recent recordings. When the suitable pool has no eligible fresh recording, the current song can continue instead of reopening a recent recording just to make another early transition.

Normal end-of-song rotation can use the oldest suitable recording after its fresh choices are exhausted. A sparse library can continue with its closest available music when no acceptable alternative exists. Fresh Play also excludes the immediately previous saved recording when the new session has no in-memory history. Explicit requests, Resume last song and the existing replay choice remain available.

An automatically prepared suggestion that is later queued retains its existing buffer and becomes an explicit request. If a later Play next request changes that order, the adopted preparation follows the new request without discarding reusable online audio. Direct Play and Resume requests remain distinct from this adopted intent.

## Fresh League evidence

When a delayed local takedown event and a newer material health loss arrive in the same response, the newer valid observation is retained. The earlier implementation could choose the older event and suppress the fresh damage evidence.

This repair compares the original observation timestamps. It does not retimestamp a kill, replay historical events or extend the **1.5 s** raw combat expiry. Repeated event history and unchanged depleted health still do not renew a cue. The independent music continuity rules above determine whether that fresh evidence should change a song.

## Windows capture fallback

When ordinary Windows capture returns no usable game pixels, this patch can read the visible game client through the desktop compositor. The captured area stays within the verified window and display. Existing checks for visibility, minimization, overlap, focus and capture restrictions still apply before and after the copy.

The fallback distinguishes a newly presented frame from a continuously verified unchanged desktop. It does not cache OCR results. A changed source, display, window area or focus, a capture restriction, or a gap in verification invalidates the retained pixel state. Native Windows capture validation remains pending for this draft.

## Clear diagnostic feedback

After **Copy diagnostic report** is pressed, the button displays **Copied** and a clipboard confirmation appears for 3 s.

Diagnostic report version **3** distinguishes the current evidence source, configured crossfade, last automatic-transition fade and saved recording-history count. Windows capture counters separately record compositor attempts, new frames and verified unchanged checks. It continues to omit screenshots, OCR text, document titles, song identities, personal paths, device names and account details. Reports remain user-initiated and can be reviewed before sharing.

## Validation and scope

New regression cases cover brief quiet gaps, death and respawn continuity, recovery without a new-match bypass, seeking during a newly started song, custom scene-rule edits, explicit queue promotion, repeat history across contexts and sessions, delayed-event overlap, and bounded compositor geometry and verification. Their execution results will be recorded after the corrective source is frozen and built.

The previously published v0.20.0 records and the separate `c24cda8` development records remain unchanged. Their native test results are evidence for those exact sources, not a claim that this patch has already passed. No live **League of Legends ARAM: Mayhem** verification is claimed for the corrective patch yet.

Broader unfamiliar-game recognition remains a separate limitation. Research model timing and synthetic cache checks do not establish gameplay accuracy and are not included as a production model change in this draft.
