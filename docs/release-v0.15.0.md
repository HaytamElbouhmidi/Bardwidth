# Bardwidth v0.15.0

## More complete situation handling

- Added separate readings for ready checks, character and loadout selection, preparation, loading, menus, dialogue, cinematics, downed players, death, respawning, spectating, defeat, results, reconnecting, planning, crafting and explicit idle screens.
- Preserved victory when the player is dead. Old health and combat samples cannot overwrite a corroborated result or restore a death reading after the match ends.
- Kept the current reading visible during document work, browsing, unavailable capture and uncertain gameplay. Estimates remain labeled.
- Added bounded continuity during brief focus changes between apps or displays. Covered pixels do not become fresh game evidence, and a disconnected selected monitor requires an explicit replacement. Changing Monitor to follow clears the old context immediately.

## Music that follows the actual reading

- Kept mood, energy and situation terms in video game and anime searches. A steady reading no longer becomes an upbeat search by default.
- Kept the current song and artist in related searches when category filters are enabled.
- Added optional artist and soundtrack variety among fitting songs, while retaining the existing persistent recording history.
- Added **Replay least recent song** when the eligible pool was played recently. This explicit choice preserves filters and history.

## Playback during interruptions

- Added **Keep playing**, **Lower music** and **Pause music** choices for dialogue, cinematics and calls, and separately for other applications playing audio.
- Lowering defaults to 25 percent of normal volume and restores smoothly. It does not move the user's volume slider.
- Excluded the identified game's own process from other-audio ducking. Unknown attribution stays unavailable. Microphone audio and other applications' audio are not saved.
- Other-app audio handling requires Auto game sync. Calls and session handling continue to use their independent system signals.
- Added lock, suspend and wake handling. Playback waits for Play after unlocking or waking by default. A completed buffer stays ready during a pause.
- Paused pixel copying and cleared retained samples during a reported lock or suspend. Wayland sharing keeps its authorization and requires fresh frames after resume.
- Added an optional keyboard and pointer idle timeout. It is off by default and does not infer absence from a still picture.

## Output and session recovery

- Added output-loss checks and recovery that preserve the current position. Waiting for the selected output is the default, with replacement through System default available as an option.
- Kept manually paused music paused when an automatic interruption ends.
- Kept songs pending when the selected output is missing, instead of treating a device problem as a bad song.
- Added visible playback-response and capture-status information alongside the current mood.

## Install or update

On Windows, open **Settings → Check for updates → Update and restart**. Automatic checking remains optional. For a new installation, download **Bardwidth-Windows-x64-full.zip**, extract it and open **Bardwidth.exe**. Keep the extracted files together. The full package includes verified playback helpers and recognition models.

The compatibility ZIP remains available for the existing v0.13 updater. The Linux portable archive includes the models and now requires the distribution's PulseAudio client library in addition to the documented desktop dependencies. The tag's source archive contains the corresponding GPLv3 source.

## Verification and limits

The [scenario matrix](https://github.com/HaytamElbouhmidi/Bardwidth/blob/main/docs/scenarios-v0.15.0.md) records the decision, playback and capture regressions. The [gameplay evaluation guide](https://github.com/HaytamElbouhmidi/Bardwidth/blob/main/tools/gameplay/README.md) separates original screenshot results from supplied-text rules and scheduling tests.

These additions do not establish reliable recognition of every game, layout or language. Actual Windows audio-device, call and session transitions still need physical desktop coverage. Linux virtual audio servers can reroute a stream before a polling observer sees the change. Native Wayland and Xwayland on Wayland use explicit portal sharing for pixels.

Windows publisher signing and Microsoft Store identity setup remain outstanding, so SmartScreen can still show a warning. Linux system package feeds remain blocked by the unavailable production signing key. Neither trust requirement is bypassed by this release.
