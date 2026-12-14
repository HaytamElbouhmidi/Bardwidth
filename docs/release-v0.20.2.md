# Bardwidth v0.20.2

This update adds another recovery path for blank Windows game captures and closes several playback edge cases found while reviewing the ARAM: Mayhem diagnostics. It builds on the broader music rotation, stronger crossfades, optional verbose logging and visible copy confirmation in v0.20.1.

## Recover a visible game when both ordinary capture paths are blank

Windows first tries the game window and the visible display area covered by that window. If neither provides a usable sample, Bardwidth can now use Desktop Duplication to copy the same verified client rectangle from the graphics output.

This additional path requires the game to remain in the foreground on a known monitor. Window identity, monitor placement, client geometry and focus are checked before and after the copy. Background pinned capture retains its window-only behavior. Existing usable samples remain available when only one part of a reading needs recovery.

The graphics copy handles rotated displays and negative desktop coordinates. It bounds its staging buffers, uses a nonblocking frame acquisition, and discards cached state after source, geometry, focus or access changes. A reused unchanged image requires a new successful compositor check and continuous source verification. An old successful frame alone cannot keep a reading fresh.

The diagnostic report separates graphics acquisition attempts, new frames and verified unchanged-frame checks. These counters help distinguish successful recovery from repeated capture failure.

## Measure how long the song has actually played

Automatic switching now uses consumed audio frames to measure listening time. Seeking forward does not make a newly started song appear to have played for several minutes. A pause does not count toward its minimum listening interval. Successful seeks preserve the listening time already accumulated for that recording.

The v0.20.1 timing policy remains in place. Confirmed pressure and outcomes require at least 25 seconds of the current song. Ordinary scene changes require 45 seconds, and motion or match-baseline changes require 60 seconds. A genuine new queue or gameplay phase retains its faster entry path. Brief recovery or respawn signals cannot repeatedly rearm that entry path. Automatic transitions continue to honor the selected crossfade duration.

The seek bar still shows media position. Diagnostic report version 4 records media position and actual listening time separately, including the outgoing song's listening time when a transition starts.

## Keep manual requests ahead of prepared suggestions

A buffered automatic suggestion can become the requested next song only when it matches the current first explicit request. Changing or removing that request invalidates the promotion. A previously prepared suggestion cannot jump ahead of a newer **Play next** choice.

Direct song choices and **Resume** retain their existing behavior. Automatic suggestions remain flexible and may be replaced as fresh gameplay information arrives.

When the current song already fits the scene, Bardwidth can keep it without searching for a replacement first. Genuine queue and gameplay entry still receive their separate phase check.

## Preserve variety across restarts and preparation

The last persisted recording is excluded from automatic startup even when the new session's in-memory history is empty. This prevents a small exact-energy group from immediately restarting the same recording after relaunch. Manual replay remains available.

Recent-history accounting uses the full eligible recording pool before context and preparation reservations are applied. Requested or already reserved recordings remain unavailable to automatic selection. A genuinely exhausted small repertoire can still continue with its oldest suitable recording at a natural song ending. The separate 12-recording protection for optional mid-song changes remains in place.

The eligibility cache now avoids repeating unchanged filter work. Copy-on-write changes, source filters, likes, dislikes, categories and recording aliases invalidate that cache. Evicting an old audio-analysis alias also refreshes the derived recording information.

## Preserve fresh League evidence

A newer health-loss or score observation now takes priority over an older delayed takedown event. The original observation timestamps and short cue expiry remain intact. Repeated event history or unchanged health cannot renew an expired combat cue.

## Validation and limits

Validation for this exact integrated source is in progress. Earlier development results are retained separately and are not presented as a pass for this release.

The Windows recovery path does not establish capture support for every protected or exclusive graphics surface. A hosted synthetic-window test is separate from a physical ARAM: Mayhem session.

This update does not change the visual classifier or claim general recognition across unfamiliar games. The historical independent failures remain in the published recognition reports. Experimental recognition candidates remain separate from the player until their acceptance checks pass.

## Install or update

On Windows, open **Settings → App updates → Check for updates → Update and restart**. For a new installation, extract **Bardwidth-Windows-x64-full.zip** and open **Bardwidth.exe**. Keep the extracted files together.

Portable Linux installations use the same update controls. Automatic update checks remain off unless enabled. Saved music folders, ratings, themes, custom colors and other preferences remain separate from application files.
