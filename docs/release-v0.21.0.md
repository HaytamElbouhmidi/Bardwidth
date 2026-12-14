# Bardwidth v0.21.0

Author: Haytam Elbouhmidi, Mechanical Engineer

This update gives Bardwidth a focused player screen, clearer navigation, shorter explanations and optional interface animations. The existing music library, themes, custom accent colors and playback preferences carry forward.

## Find the right screen

Six labeled destinations replace the flat row of eight tabs and the permanent game information sidebar.

| Destination | What it contains |
| --- | --- |
| Now playing | Current song, game mood, quick energy choices and the next suggestion |
| Library | Songs, music folders and music filters |
| Playlists | Imported playlists, selection and bulk song actions |
| Queue | Manual requests and automatic suggestions |
| Game sync | Detection, monitor and window selection, and game rules |
| Settings | Appearance, audio and playback, backup and diagnostics, and updates |

**Add music** stays at the top of every screen. It opens local file and folder import, a YouTube song, or a YouTube playlist. **Music source** stays in the navigation area.

Library rows show like and dislike controls directly. **Play next** reserves a song, and **More > Queue when it fits** keeps the adaptive request option available. Playlist selection and bulk like, dislike and queue actions remain available.

The queue gives more room to songs. **Queue options** holds the variety setting and its explanation. Detailed selection reasons remain available in song help and **Now playing > Why this song**.

## Less text, clearer settings

Settings has four independent sections:

- **Appearance** contains display mode, theme, custom accent and interface motion.
- **Audio & playback** contains output selection, crossfade, queue behavior and responses to calls or other audio. Advanced inactivity, device routing and game continuity controls are expandable.
- **Backup & diagnostics** contains library export and recovery, verbose logging and copied-report feedback.
- **Updates** contains the manual update check and optional startup check.

Game rules group the 28 supported situations into five expandable groups. Optional visual cue tuning and League match data controls stay available without occupying the everyday view. Capture problems and playback errors remain visible where action is needed.

## Optional motion

Open **Settings > Appearance > Motion** and turn **Interface animations** off for a still interface. The preference applies immediately and saves automatically. Older settings files default to animations enabled.

The interface uses brief navigation highlights, a 160 ms page fade, expanding sections and control feedback. No decorative background or equalizer runs continuously. Turning animations off stops these transitions, replaces loading spinners with static indicators and disables the blinking text cursor. Playback progress, game readings and loading messages continue to update.

Audio crossfade remains an independent setting under **Settings > Audio & playback > Volume & transitions**. Resetting appearance restores colors and display mode while keeping the animation preference.

## Current screenshots and animation recordings

Every screenshot shown in the README is captured from the production native interface using sample data. The new set contains **26 screenshots and three GIFs**, replacing all 63 older UI PNGs in the current repository. The public tour includes native navigation, panel expansion and the animation setting in action. The three GIFs total less than 1 MB.

The [capture guide](https://github.com/HaytamElbouhmidi/Bardwidth/blob/v0.21.0/tests/ui_screenshots/README.md) records how the screenshots and GIFs are generated. These images show the real interface. They do not represent a live game session or establish capture and audio hardware performance.

## Validation

The release checks appearance migration and persistence, immediate motion changes, finite animation repaint activity, native pointer navigation at the minimum window size, source and import menus, playlist selection, diagnostic copy feedback, and rendered light, dark and custom-color layouts. Portable installer checks retain the reviewed recognition model pins for the new version.

Local validation passed all **788 tests**, Clippy with warnings denied, all three navigation interaction checks at 960 × 600, and the isolated diagnostic copy interaction check. The portable installer suite passed 21 tests, with its built-archive integration case reserved for the packaged release. The Windows release asset verifier passed all three local tests. Native release builds retain the existing platform, Reader, package and update compatibility gates.

The native capture gate passed all 26 screenshot states. The motion gate recorded and verified real pointer interactions across 108 navigation frames, 79 animated panel frames and 91 frames with animations disabled. Capture manifests record the source hashes, image hashes, viewport and actual appearance preference for review.

## Install or update

Existing Windows and supported Linux portable installations can use **Settings > App updates > Check for updates > Update and restart** in older versions. In v0.21.0, update controls live at **Settings > Updates**.

For a fresh Windows installation, extract **Bardwidth-Windows-x64-full.zip** and open **Bardwidth.exe**. Keep the extracted files together. Linux installation and migration instructions are in the [setup guide](https://github.com/HaytamElbouhmidi/Bardwidth/tree/v0.21.0#linux-setup). Automatic update checks remain optional.
