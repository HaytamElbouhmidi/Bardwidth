# Bardwidth v0.20.0

This update makes automatic music respond during a song, keeps playback rotation across sessions, and follows a game when it moves between displays. League of Legends also uses fresh local player state alongside screen cues.

## Fresh music across sessions

- Pressing Play in a new session chooses music for the current context. **Resume last song** remains available in Queue and Settings when a saved song exists.
- Listening order persists for up to 1,024 distinct recordings. Closing the app or waiting four hours does not reset it.
- Automatic selection rotates through the best available energy and mood match. When a small suitable pool has been heard, it revisits the oldest eligible recording instead of repeatedly favoring the same few songs.
- Common alternate upload labels and sufficiently strong local audio fingerprints can identify copies of the same recording. Distinct performances and remixes remain separate.
- Filters, dislikes, explicit song choices and active Play next requests retain their meaning. An automatic suggestion is not recorded as played.

## Music that follows the current moment

The automatic queue now shows **Possible next songs** and **Current suggestion**. These choices can change order or be replaced by another eligible song when the game changes. A new event can trigger a transition before the current track ends.

Fresh confirmed matchmaking, match entry, combat, low health, death and match outcomes can use a fade of up to 0.75 seconds once a suitable song is prepared. A short minimum play interval limits rapid repeated switching. Sustained general activity uses a slower response. Dialogue and cinematics continue to use the saved volume or pause preference.

During matchmaking and loading, the player can prepare music for the game's ordinary gameplay state. It checks the current scene again before starting a delayed online or local track. If the scene changes during automatic startup, selection continues with the new context without requiring another Play click.

The fade duration is not a guarantee of total event-to-music latency. Capture, recognition, confirmation and an uncached network download can add time. The existing song continues while its replacement is prepared. An explicit song choice, Play next request, pause or fixed-intensity preference remains authoritative.

## League of Legends and ARAM: Mayhem

On Windows, the local League Game Client connection now supplies bounded player-state and event observations alongside screen recognition. It follows reported health loss, personal combat activity, death, respawn and recovery. It does not depend on a specific HUD arrangement or a list of recognized game modes. ARAM: Mayhem uses the same reported state.

Repeated smaller hits can establish sustained health loss. A fresh recovery or revival clears the corresponding old danger state. A newer local player-state observation can supersede an older contradictory menu or respawn reading. Match results, narrative scenes and explicit custom cue priorities remain protected.

When screen capture is unavailable, a fresh alive-player observation can establish a provisional running-match baseline. That baseline does not claim a fight or player movement. Old event history, reconnects, a changed player identity and a new match cannot replay a prior combat event.

The connection uses the documented local `allgamedata` endpoint with the Riot root certificate, bounded responses and timeouts. It does not use account credentials. Existing explicit opt-outs remain disabled. The control is under **Profiles → League game data**, and the player reports whether current local match data is available.

References: [Riot Game Client API documentation](https://developer.riotgames.com/docs/lol#game-client-api_live-client-data-api) and [official event examples](https://static.developer.riotgames.com/docs/lol/liveclientdata_events.json).

## Display following and diagnostics

**Follow the game's display (automatic)** follows a native game window across displays on Windows and X11. A named monitor still limits capture to that display, and a missing saved monitor remains an explicit unavailable state. Native Wayland continues to use the desktop screen-sharing permission and selected source.

Diagnostic report version 2 separates automatic song-selection decisions from interruption handling. It reports capture attempts and usable frames, local match-data availability, tracks started and automatic transitions. A bounded history holds up to 256 changes and adds a heartbeat every 30 seconds even when the state is unchanged. Reports exclude screenshots, OCR text, track identities, paths, device names and account details.

## Recognition and validation

Visual recognition remains partial. This update does not establish recognition of every unfamiliar game or scene. The v0.20.0 development work also retains turn-control and menu improvements, including preservation of same-capture card-label geometry when a detail reread merges separate labels.

Native automated validation covers persistent rotation, startup and resume behavior, flexible previews, pending playback replacement, local League state, capture selection, recovery and the original-image Reader sequences. Simulated API payloads and supplied screenshot pixels do not replace a live Windows ARAM: Mayhem test with physical audio output.

The larger development screenshot evaluation processed all 265 frozen images. It matched 31 of 174 positive scenes, abstained on 142, and assigned one incorrect positive label. There were no false triggers on the 91 abstention controls. These results remain a separate measure of visual recognition and are not converted into whole-game coverage claims by passing playback tests. The [full recognition report](https://github.com/HaytamElbouhmidi/Bardwidth/blob/main/tests/gameplay/REPORT-0.20.0.md) preserves the source, original expectations, acquisition record and raw output.

The native validation at source `c3b37e2cfc069e0b9e854425d6bea9e9514c8f43` passed in [Desktop builds run 49203402385](https://github.com/HaytamElbouhmidi/Bardwidth/actions/runs/49203402385):

| Check | Windows | Linux |
| --- | --- | --- |
| General unit suite | 709 passed, 0 failed | 750 passed, 0 failed |
| Required asynchronous Reader cases | 24 passed, 0 failed | 24 passed, 0 failed |
| Supplied-frame Reader observations | 48 | 48 |
| Maximum observed Reader age | 1,379.731 ms | 1,376.385 ms |
| Formatting and Clippy | Passed | Passed |

Reader ages remained within the unchanged 2.5-second lifecycle freshness limit. The runs also checked packaged recognition models, updater compatibility, portable Linux installation and native platform integrations. Eleven native interface screenshots retain their [capture provenance](https://github.com/HaytamElbouhmidi/Bardwidth/blob/main/tests/ui_screenshots/manifest-0.20.0.json).

The [controlled resource workload](https://github.com/HaytamElbouhmidi/Bardwidth/blob/main/tests/resources/results-0.20.0.json) used 5,000 song records and 1,000 simulated selections. On that Linux runner, single-song selection had a 14.772 ms median and 15.570 ms 95th percentile. A five-song flexible preview had a 15.578 ms median and 19.595 ms 95th percentile. These measurements exclude live capture, network delivery and audio output and do not establish gameplay frame rates.

## Install or update

On Windows, open **Settings → App updates → Check for updates → Update and restart**. For a new installation, extract **Bardwidth-Windows-x64-full.zip** and open **Bardwidth.exe**. Keep the extracted files together.

Linux portable installations from v0.18.0 use the same update controls. New installations and migration from the original package layout follow the [Linux setup guide](https://github.com/HaytamElbouhmidi/Bardwidth#linux-setup). The v0.20.0 installer retains the verified recognition-model pins and native update support. Automatic update checks remain optional and off by default.

The original Linux package-signing key remains unavailable, so the old APT, RPM and pacman feeds cannot advance under that identity. The portable update route remains available. Windows publisher signing and Microsoft Store publication still depend on the maintainer identity setup documented in [Windows publishing](https://github.com/HaytamElbouhmidi/Bardwidth/blob/main/docs/windows-publishing.md).
