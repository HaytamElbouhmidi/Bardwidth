# Bardwidth

**[Download Windows ZIP](https://github.com/HaytamElbouhmidi/Bardwidth/releases/latest/download/Bardwidth-Windows-x64-full.zip)** · **[Linux setup](#linux-setup)** · **[Appearance](#appearance)** · [Development notes](docs/release-v0.20.0.md) · v0.20.0 development

**Development status:** This README describes the v0.20.0 source under validation. The download links still provide the published [v0.19.0 release](https://github.com/HaytamElbouhmidi/Bardwidth/releases/tag/v0.19.0). The runtime changes below are not yet a published update, and recognition coverage remains incomplete.

Bardwidth is a Rust music player that follows the pace of your game. A quiet stretch of exploration can bring in a slower song. When the action picks up, Bardwidth can crossfade to something faster.

![Bardwidth in dark mode with a queue, song selection reasons and current mood](docs/screenshots/v0.20.0/queue-dark.png)

*The native v0.20.0 development screenshots show the production interface at source `c24cda8`, with explicitly labeled sample data. Their [capture manifest](tests/ui_screenshots/manifest-0.20.0.json) retains exact image and compiled-source hashes. Earlier versioned images remain unchanged.*

## Windows setup

Download the [Windows x64 ZIP](https://github.com/HaytamElbouhmidi/Bardwidth/releases/latest/download/Bardwidth-Windows-x64-full.zip), select **Extract All**, and open **Bardwidth.exe**. Pick a folder you can write to, such as a Bardwidth folder in Documents. Keep the extracted files together and leave the executable named **Bardwidth.exe**. This full download includes the verified YouTube playback helpers and on-device recognition models. You do not need to install Node.js, yt-dlp or Python yourself.

Trusted publisher signing and Microsoft Store publication are not configured yet. Windows may still show an unknown-publisher or SmartScreen warning. The publishing preparation does not remove that warning. Maintainer setup and verification requirements are recorded in the [Windows publishing guide](https://github.com/HaytamElbouhmidi/Bardwidth/blob/main/docs/windows-publishing.md).

If you have v0.8.1 or earlier, close that copy and download the ZIP once to get the updater. Your music folders, ratings, queue and profiles are stored separately.

### Update on Windows

1. Open **Settings → App updates** and select **Check for updates**.
2. If a newer version is available, select **Update and restart** when you are ready to stop playback. Bardwidth downloads the Windows ZIP, verifies its SHA-256 checksum and bundled components, replaces the app files and reopens.

Updates initiated from v0.16 keep a durable recovery record and retain the old files until the replacement has rendered its window. If startup fails, the recovery worker rolls back. After an interrupted file replacement, the retained **Bardwidth-recovery.exe** can complete recovery. An older updater cannot retroactively gain this protection while it installs v0.16.

Existing v0.13 installations receive a compatible update ZIP through the same controls. That first update can still obtain its verified music helpers when needed. New installations and updates started from v0.14 use the full bundle. Your saved library and settings remain separate from the application files.

**Automatic checks are off by default.** Enable **Check automatically when Bardwidth starts** to check once at launch. You still choose when to download and install. Clear the checkbox to return to manual checks.

![Windows update controls with startup checks turned off, v0.9.0](docs/windows-update-v0.9.0.png)

*This older Windows update illustration shows v0.9.0 in a Linux preview. The current update controls use the same check and restart actions.*

## Linux setup

For a new installation on a 64-bit Intel or AMD Linux desktop, use Python 3.9 or newer and run:

```bash
curl --proto '=https' --fail --show-error --location \
  https://raw.githubusercontent.com/HaytamElbouhmidi/Bardwidth/main/linux/install-portable.py \
  --output bardwidth-install-portable.py &&
python3 bardwidth-install-portable.py
```

The installer checks the current official release, verifies its published SHA-256 checksum and archive contents, and installs to `~/.local/opt/Bardwidth`. Open **Bardwidth** from your application menu afterward. It runs under your normal account without `sudo`, keeps saved library data separate, and refuses to replace an existing installation or desktop launcher. Use the app's update controls for later releases. If an old or incomplete copy already occupies that folder, close Bardwidth and move that application folder and its desktop launcher to separate backup names before running the installer again. Keep your saved library and preferences in their existing location.

For a manual portable installation, extract the [Linux x64 archive](https://github.com/HaytamElbouhmidi/Bardwidth/releases/latest/download/Bardwidth-Linux-x64.tar.gz) into a folder you own, such as a Bardwidth folder inside your home folder. Open **Bardwidth** there, or run `./Bardwidth` from a terminal opened in that folder. Keep the extracted files together. Your music folders, queue, profiles and appearance preferences are stored separately.

The portable build requires glibc 2.35 or newer, OpenSSL 3, desktop graphics libraries, PipeWire, the PulseAudio client library and ALSA output support. PipeWire's PulseAudio compatibility service can provide audio activity information. The archive includes the recognition models. Linux obtains and verifies its music helpers on first YouTube use.

### Move a package installation to portable updates

If you installed Bardwidth through the original APT, RPM or pacman feed, close Bardwidth, download the installer above, and run:

```bash
python3 bardwidth-install-portable.py --migrate-package
```

This explicitly switches your account's **Bardwidth** menu entry to the verified portable copy. It preserves the installed system package, repository configuration, trusted key, music files, saved library and preferences. Later updates use **Settings → App updates**, with automatic checks still off by default. Running `/usr/bin/bardwidth` continues to open the system package. Use the application menu or `~/.local/opt/Bardwidth/Bardwidth` to open the portable copy.

The migration recognizes the original package layout and refuses customized or colliding launchers. A supported portable copy already installed in `~/.local/opt/Bardwidth` can be reused when its files, permissions, model hashes and generated launcher pass validation. The installer leaves its application files in place.

To restore the system package's menu entry:

```bash
python3 bardwidth-install-portable.py --restore-package-launcher
```

The portable launcher moves to an inactive `.portable-backup` file. Its application folder and your saved data remain in place. Run `--migrate-package` again to return the menu entry to the portable copy. Restoring a launcher does not roll back saved data. Customized installations can use the manual portable path above and maintain their own launcher.

### Update on Linux

Portable installations from v0.18.0 can update through the app:

1. Open **Settings → App updates** and select **Check for updates**.
2. When a newer release is available, select **Update and restart**. Bardwidth checks the release checksum and archive contents before replacing its application files and reopening.

**Automatic checks are off by default.** Enable **Check automatically when Bardwidth starts** to check once at launch. Downloading and installing still requires **Update and restart**. The updater runs with your normal account and does not ask for administrator access.

The portable updater keeps the previous application files until the replacement renders its window. Startup failure triggers recovery to the previous build. If an interrupted update prevents the app from reopening, run `./bardwidth-recovery` from the portable folder when that recovery file is present. Your saved library, music files and preferences remain separate from the application update.

For a manual update, close Bardwidth, extract the current portable archive into a new empty folder you own, and open **Bardwidth** from that folder. The new copy reuses your saved library and preferences. If you created a desktop launcher for the old copy, point it to the new folder's **Bardwidth** file.

If you have v0.17.1 or earlier, use that manual update once to get the native update controls. Copies installed through a Linux package manager, and copies in managed system locations, use the distribution's software updater instead of replacing files inside the application.

**Production package feeds still need signing-key recovery.** The original Linux package-signing key is unavailable, so the existing feed cannot deliver current releases through your package manager. The system installer rejects a feed that does not match the current release before changing package configuration. The explicit migration above provides current releases and future native updates while retaining that feed and its trusted key. Resuming system package updates requires recovery of the original key or a reviewed replacement identity with a separate trust migration. Maintainer recovery steps remain in [release maintenance](https://github.com/HaytamElbouhmidi/Bardwidth/blob/main/docs/release-maintenance.md).

### Screen recognition on Linux

**X11** can follow active game windows directly. **Native Wayland** uses your desktop's screen-sharing picker. Open **Games → Share a game window or screen → Choose window or screen**, then select the game or display in your desktop dialog. The selected source stays active until you choose **Stop sharing**, including while you switch apps.

**Reconnect previous source** requests the last saved source. Enable **Reconnect my previous source when I press Play** if you want Bardwidth to request it when playback starts. Your desktop controls permission and may ask you to choose again. A compatible desktop portal and PipeWire service must be available. The selected source is analyzed locally. Native Wayland sharing does not provide the same foreground-window identity and Alt+Tab behavior as X11.

Games running through Xwayland also use this explicit sharing path on a Wayland desktop. Xwayland cannot reliably establish whether a native Wayland window covers the game. Its known window identity can still provide a provisional activity estimate. Bardwidth does not treat that estimate as a fresh captured frame.

Playback, playlists and the player window work in both desktop sessions. If capture is unavailable, choose a fixed music intensity while continuing to use the player.

## Appearance

Open **Settings → Appearance** to change how Bardwidth looks. Changes apply immediately and are saved for the next launch.

The native window frame follows the selected mode on desktops that support application theme requests.

| Mode | Appearance |
| --- | --- |
| **Light** | Light panels and dark text. This remains the default for existing libraries. |
| **Dark** | Dark charcoal panels and light text throughout the player, settings, lists and dialogs. |
| **Follow system** | Follows the light or dark appearance reported by your desktop. Uses Light when the desktop does not report a preference. You can select Light or Dark directly at any time. |

Choose **Green**, **Navy**, **Teal**, **Slate** or **Amber** as a preset theme. Each preset works with either light or dark mode. Green keeps Bardwidth's original accent. Selecting a preset turns off the custom accent override.

![Bardwidth appearance controls in dark mode](docs/screenshots/v0.20.0/appearance-dark.png)

Enable **Custom accent color** to choose a different color with the color picker. To enter an exact color, type a hex value such as `#167C80`, then select **Apply color** or press **Enter**. The accent is used for primary controls, selected items and highlights. Text and hover colors adjust to remain readable with very light or very dark accents. Warning and error indicators keep their status colors.

![Bardwidth with a custom accent color](docs/screenshots/v0.20.0/appearance-custom.png)

Use **Reset appearance** to restore the original light mode and green accent. Appearance changes do not interrupt playback or change your music preferences.

## Start playing

Open your game, then press **Play** in Bardwidth. When no song is playing, Play starts a fresh selection for the current game or app context and respects your saved repeat history. If a current song is paused, Play resumes that song.

To return to the previous session deliberately, open **Queue** or **Settings** and select **Resume last song**. This action appears when a saved song is available and nothing is playing. Local songs resume from the saved position. Supported online songs resume after their audio is prepared. An unavailable saved entry is reported so you can start a fresh selection with Play.

![Fresh Play and the separate Resume last song control](docs/screenshots/v0.20.0/resume-last-song.png)

During automatic queue startup, a missing or unreadable local file can trigger a limited retry with another eligible song. If a saved local resume fails while opening the file, selection can return to the current context. A failed direct song selection keeps the file's playback error visible. Switching to a local song cancels an earlier online start that is still being prepared.

Bardwidth uses the visible game or app identity and available HUD cues to choose starting music. You do not need to teach it screenshots or configure a cue before pressing Play. When it has too little information, it starts with a steady mix and adjusts as cues become clear. These are the same game, window and HUD signals shown in **Game sync**.

With **YouTube** or **Both** selected, Bardwidth can find music on YouTube itself. You do not need to paste a song link or build a playlist to get started. Your selected sources, likes-only setting, dislikes and category filters still apply. In **Personal** mode, add local music with **Add music** or link folders first.

**Auto queue is on by default.** Bardwidth keeps upcoming music ready after playback starts. Open **Queue** or **Settings** to choose **Follow screen**, choose **Related to current song**, or turn Auto queue off. Your own **Play next** requests take priority. See [automatic queue](#automatic-queue) for the controls.

Automatic game recognition is also on by default. To build a saved list without finding executable files yourself, open **Games → Scan installed games**. You can remove any result and restore it later.

Open **Settings → Playback device** to choose an available audio output. Bardwidth remembers your choice. **System default** uses the output configured in your operating system. Use **Refresh devices** after connecting a headset, speakers, or DAC. On Linux, some devices managed by PipeWire or PulseAudio appear only in the desktop sound settings. Choose **System default** to use that route.

If that output disappears, playback waits with its position preserved. Switching to another system output is off by default. Enable **Allow switching to System default if the output changes or disconnects** if you want that behavior. A manually selected new output takes effect immediately. Output failures keep a prepared song available instead of marking the song as broken.

![The playback device selector in Bardwidth settings on Linux](docs/screenshots/v0.20.0/playback-settings.png)

### Music during other activity

Open **Settings → Playback during other activity** to choose **Keep playing**, **Lower music** or **Pause music** for dialogue, cinematics and calls, and separately for other applications playing audio. Lowering defaults to 25 percent of your normal music volume. Your volume slider stays where you set it, and the music returns smoothly when the interruption ends.

| Situation | Default response |
| --- | --- |
| Recognized dialogue or cinematic | Lower the current music without forcing a different song |
| A reported communication session | Lower the music |
| Audible playback from another app | Lower the music, excluding the identified game's own audio |
| Computer locks or sleeps | Pause and wait for Play after unlocking or waking |
| Selected audio output disappears | Preserve position and wait for that output |
| Keyboard, pointer and supported controller inactivity | No automatic pause unless you enable an idle timeout |

A manual pause remains paused when a call ends, an output reconnects or the game regains focus. Play can resume an automatic call or idle hold for that episode without changing your saved preference. Stop cancels prepared starts. A song that finishes buffering while the session is locked remains ready until playback is allowed again.

When the system reports a lock or suspend, Bardwidth clears retained screen samples and pauses pixel copying. A selected Wayland sharing session stays open, with fresh frames required after the session resumes. Screen reading can resume after unlocking while music continues to wait for Play according to your preference.

If a confirmed call or other-audio pause loses its activity signal, Bardwidth keeps that pause and explains that activity is unavailable. It waits for an observed end or an explicit Play click instead of treating a missing signal as silence.

Audio activity comes from operating-system session signals and transient output levels. Bardwidth does not record microphone audio or save other applications' audio. An open browser or Discord window alone does not prove that anything is audible. If a game source cannot be attributed to a process, other-audio ducking stays unavailable for that context instead of treating the game's own sound as an interruption. Settings shows signal availability.

Other-app audio handling requires **Auto** game sync. A manual energy setting stops screen-context tracking, so Bardwidth leaves other-audio attribution unavailable in that mode. Calls, session locking and device recovery continue to use their separate system signals.

The optional idle timeout also observes supported controllers through XInput on Windows and readable joystick devices on Linux. Settings reports controller availability. This does not cover every controller API or desktop. Leave idle pause off when watching without input. A motionless image alone never means the user is away.

Calls and unrelated media are evaluated together. The strongest active response applies, so keeping music during a call does not override a separate Pause choice for a video. **Watch other audio on** defaults to Bardwidth's playback output. Choose **All audio outputs** if you want activity on another virtual or physical route to affect music. A missing selected route stays unavailable. Known game audio includes guarded child processes in the game's specific installation directory, while browsers, launchers and unrelated sibling processes remain separate.

**Keep track volumes more consistent** is optional and starts off. It applies a measured static gain, without rewriting your files or continuously compressing the music. Analysis is bounded and runs outside playback. Incomplete analysis can reduce a loud track but cannot boost unseen audio. This is RMS and sample-peak matching, not a broadcast loudness or true-peak guarantee.

## Choose your music

| Source | What plays |
| --- | --- |
| **Personal** | Choose from your local files, with automatic queuing when enabled. Music works offline. |
| **YouTube** | Find music automatically or play saved YouTube links. Use **+ YouTube link** or **+ Playlist** when you want a specific choice. |
| **Both** | Use local tracks, saved links and automatically discovered YouTube music in one player. |

### Play YouTube audio in Bardwidth

1. Choose **YouTube** or **Both** and press **Play**. Bardwidth can find a starting song using recognized game, app and HUD cues. To choose a particular song instead, use **+ YouTube link** and paste its video or YouTube Music URL.
2. The full Windows download uses its bundled, verified playback components. Linux, source builds and the compatibility Windows ZIP can obtain the required components automatically. Keep the app open if it shows **Preparing YouTube**.
3. Leave **Auto queue** enabled to keep music coming. You can switch between music related to the current song and music selected for the screen context.

![Adding a YouTube Music link with a title, artist, genre and energy level, v0.9.0](docs/youtube-v0.9.0.png)

The Windows full download loads verified helpers from the `runtime` folder beside the app. The fallback download location is `%LOCALAPPDATA%\Bardwidth\runtime`. Linux uses `$XDG_DATA_HOME/Bardwidth/runtime` or `~/.local/share/Bardwidth/runtime`. These components run when Bardwidth searches for or prepares YouTube audio.

Bardwidth buffers a supported online track before playback, which enables seeking with the progress slider. While playing, it prepares up to two upcoming online tracks when eligible queue items are available. Ready buffers reduce the wait when you skip. Slow requests, unavailable tracks or service changes can still leave a gap. Personal files work offline.

This version supports public audio that yt-dlp can access and Bardwidth can decode. Premium-only playback is unavailable. Automatic discovery avoids obvious long compilations and mixes. Very long or unsupported audio can exceed the playback size limit. A failed request keeps its error visible. Temporary connection failures retry with bounded backoff. Rate limits pause new online requests, while already-buffered songs remain usable. Stop cancels the pending start, and Pause holds it. **Settings → Troubleshooting → Retry playback now** retries a connection failure without bypassing a service rate limit. Update Bardwidth if YouTube changes its service. Switching sources puts requests from the disabled source on hold.

Discovery requests YouTube's short-video results so long compilations do not fill the search page. Previously saved automatic candidates retain the 15-minute limit. Direct playback still has a 24 MiB audio limit and a 30-second preparation budget after component setup. Manually chosen songs are not rejected solely for exceeding the automatic selection duration.

Use music you own or have permission to play and mix. Supported local formats include MP3, FLAC, WAV, Ogg Vorbis, M4A and AAC. Playback depends on the codec inside the file.

<details>
<summary>See how to link multiple folders</summary>

![The Folders tab with three music folders, Rescan and Unlink, v0.9.0](docs/folders-v0.9.0.png)

Linked folders include subfolders. Bardwidth checks them on startup when personal music is enabled. Use **Rescan** after adding or retagging songs. **Unlink** removes that folder from Bardwidth and leaves the files on disk.

</details>


### Import a YouTube playlist

Select **+ Playlist**, paste a public or unlisted playlist link, and pick how to use it.

| Option | What happens |
| --- | --- |
| **Play playlist next** | Plays the eligible tracks in their playlist order after the current track. Starts right away when the player is idle. |
| **Mix by situation** | Adds the tracks to the adaptive library. Bardwidth chooses songs based on the game and available track details. |

![Playlist import with ordered playback and adaptive playback options, v0.9.0](docs/playlist-v0.9.0.png)

Importing a playlist keeps your current source. In **Personal** mode, the playlist is saved without starting or queuing it. Switch to **YouTube** or **Both**, open **Playlists** and choose the tracks you want to queue.

Imported energy and mood are estimates when the playlist has limited track details. Existing song edits, dislikes and genre filters still apply.

### Act on several tracks at once

Open **Playlists**, choose an imported playlist, and check individual tracks or use **Select all**. Choose **Like selected** or **Dislike selected** to rate them together. **Play next** queues the eligible selection in playlist order. **When it fits** lets Bardwidth schedule each selected song using the game situation.

![An imported playlist with all seven tracks selected and bulk like, dislike and queue actions, v0.9.0](docs/playlist-actions-v0.9.0.png)

Bardwidth keeps the playlist and its track order after you close the app. If you imported a playlist before v0.8.0, import its link again to manage it in **Playlists**.

## Choose which music plays

Use the thumbs beside the volume slider to rate the current song. To rate a song without playing it, open **Library → More → Rate song**. Ratings stay on this device.

| Control | What it does |
| --- | --- |
| **Thumbs up** | Saves the track to your likes in Bardwidth. Select it again to remove the like. |
| **Thumbs down** | Excludes the track from automatic picks and requests. You can restore it in **Filters**. |
| **Liked only** | Plays tracks you have liked, using the sources you selected. |
| **Music categories** | Select one or more categories such as video game music, anime, film and TV soundtracks, pop, or rap. A song can match any selected category. |
| **Surprise me** | Considers every category and ranks eligible songs by how well their tempo, genre, mood and theme fit the game. It respects the selected sources, **Liked only**, dislikes and blocked genres. |

When YouTube is enabled, starting playback and the automatic queue can search YouTube for music candidates. Follow screen uses situation terms such as *tense stealth music*. Related to current song uses the available song details to find similar music. Selected categories, dislikes and blocked genres apply to both modes. Local lyrics from audio tags or a same-name `.lrc` file can help match a song’s theme. Bardwidth keeps the lyric text on your PC and uses the available song details when tags are sparse.

Every category search retains the current mood and energy, including calm tension, quiet planning and custom scene rules. A steady reading does not automatically become an upbeat search. Related searches retain the anchor song and artist when video game or anime filters are selected.

You can select **Video game music** and **Anime music** together. A song may match either selected category. When a search lacks usable metadata, startup can try another selected category and reviewed starter songs while keeping your source, likes-only and exclusion settings. Online discovery retains duration, channel details and a short description so category matching has more evidence than a song title alone. Bardwidth applies your filters while selecting results, preserving eligible songs farther down the results. Reviewed starter choices remain available after an unhelpful search.

**Why this song** shows the selection reason beside the playing song and upcoming entries. The reason can identify your own request, a saved session, a relationship to the current track, or the recognized game situation. **Current mood** always shows a mood, energy, situation and signal source. It can describe document work, text editing, browsing, an idle or minimal screen, or a game situation. The selection reason stays beside the playing song while current readings change.

A first useful game reading appears promptly with **Estimate · checking fresh cues** until it is confirmed. Motion estimates show Calm, Steady or Intense even when a particular music mood is not yet known. Desktop estimates use the active app and bounded window-title information on the selected monitor. If screen information is unavailable, a labeled calm estimate remains visible. Manual music settings also remain visible when automatic game sync is off. A background estimate does not claim that an old boss fight is still on screen.

Document and text apps keep their activity labels in fullscreen. Their calm estimate guides a new Play request and **Follow screen** selections. **Keep playing** and **Pause** still control what happens to the music when you leave a game.

![Music categories and liked-only filters in Bardwidth](docs/screenshots/v0.20.0/music-filters.png)

### Streaming and game-music filters

Open **Filters** to use either of these independent controls.

| Control | What it allows |
| --- | --- |
| **Streaming-safe music** | Reviewed official releases with a creator-streaming permission policy and a saved credit. Unreviewed uploads and personal files without that evidence are held while this mode is enabled. |
| **Only video game music from YouTube** | YouTube music identified as game-derived by reviewed origin or available music metadata. Reviewed anime origin takes precedence over a shared game-franchise name. This checkbox leaves personal music under its other filters. |

Both controls can be enabled together. The current catalog contains 42 reviewed releases. Streaming-safe mode permits 36 GameChops and NCS releases. Both filters together permit 27 game-derived releases. Seven entries are anime-derived, including one reviewed creator-streaming cover and six category-only releases. Anime plus Streaming-safe music is therefore still a small selection. Metadata classification does not grant streaming permission.

**Why songs are excluded** shows counts for source, dislikes, genre, liked-only, category and permission restrictions. Incompatible choices are explained without silently changing them. For example, Anime alone with YouTube game-only requires changing one of those choices. A small approved catalog rotates through its eligible matching recordings while retaining your history and permission filters.

The player shows **Stream credit** for an approved track. Use **Copy credit** and include the attribution required by the linked creator policy. These policies cover specified background uses in your own content and have additional conditions. They do not guarantee that a platform or composition rights holder will never make a claim. Check the current [GameChops creator policy](https://gamechops.com/about/) or [NCS terms](https://ncs.io/usage-policy/terms) for the intended use. The bundled source review and exact official links are recorded in the [music policy review](https://github.com/HaytamElbouhmidi/Bardwidth/blob/main/docs/music-policy-0.16.0.md) and [music source catalog](https://github.com/HaytamElbouhmidi/Bardwidth/blob/main/data/music-sources-0.16.0.json).

## Choose a game window

**Games → Monitor to follow** defaults to **Follow the game's display (automatic)**. On Windows and X11, Bardwidth follows the connected display containing the greatest part of the actual game window, including when that window moves between displays. Select a specific display to restrict capture to it. A disconnected saved monitor is reported. Bardwidth waits for that display to return or for you to select another display.

![Automatic display following and two explicit sample monitor choices](docs/screenshots/v0.20.0/monitor-follow.png)

On Windows and X11, select **Find open windows**, then choose the specific window to keep following. This enables Auto game sync and retains that window while you use another app. Automatic display selection follows the same verified window when it moves. Fresh pixel readings still require visibility and compliance with any explicit monitor restriction. Choosing a fixed monitor clears the pinned window selection. A minimized or covered source retains its identity without pretending to supply new cues. If the window closes or its process identity changes, Bardwidth waits for another selection. **Follow foreground again** restores ordinary tracking. A pin follows one window, so a pinned launcher does not automatically become a separate match window. Native Wayland continues to use its explicit desktop sharing picker.

**Scan installed games** shows per-launcher results and reports unreadable records, limits and unavailable install locations. Saved games on a disconnected drive remain listed, and removed games stay excluded from later scans.

![Launcher scan details and saved game status](docs/screenshots/v0.20.0/game-scan.png)

## Automatic game music

Bardwidth uses the game genre, HUD shapes and on-screen text to choose music. Detection starts automatically and can follow recognized games in fullscreen, borderless and ordinary windowed modes. It also has recognition paths for emulator windows, console streams and visible gameplay in a browser or call. Fullscreen can provide a fallback when window identity is incomplete. When a game is unfamiliar, the music starts steady and reacts as cues are confirmed. Sustained motion can guide a slower music change without claiming a named event. Short urgent fades require fresh, corroborated scene evidence.

**Scene recognition is partial.** Supported cues can drive music changes, while an unclear or unsupported layout can remain unrecognized. The [verification results](#what-has-been-verified) retain the independent follow-up misses as well as the targeted improvements. Fixed intensity and ordinary music playback remain available when the screen provides no usable cue.

| Genre | Example cues |
| --- | --- |
| Racing | Final lap or a race result |
| Turn-based | A battle menu, boss cue or victory |
| Platformer | A boss health bar or stage clear |
| Shooter | Buy phase, a visible objective warning or a round result |
| Fighting | A visible win or loss banner |
| Simulation | A steady or calm mix during ordinary driving and management |
| MOBA | Visible objective warnings, low-health cues or the match result |
| Other genres | Recognized boss, combat, victory and recovery cues |

A recognized boss health bar can keep the music intense through slow phases. Supported low-health meters and screen-edge effects can provide a health cue. A separate combat cue follows a visible health meter across fresh captures and requires confirmed loss of health. A static bar, one fill flicker or unrelated screen motion does not satisfy that cue. Ordinary movement in a race or platformer stays steady. Supported preparation, menu, loading and reconnecting screens have their own calm readings. If a track finishes loading after the moment that triggered it has passed, the player rechecks the situation before switching. The **Game sync** panel shows the situation and its source.

Matchmaking distinguishes **Waiting for match**, **Ready check**, **Character or loadout selection** and **Preparing for the match**. Recognized searching, queue timers, match-found prompts and waiting-for-players messages guide calm music. The League client can be followed before the separate match window opens, including in windowed mode. Selecting a scanned or manually added League game also includes its recognized matchmaking client. A generic Play button or a message in chat does not establish an active queue. When a full-screen reading is unclear, focused reads inspect queue labels at the top right, bottom right or top center of the original game window. Simulation and racing contexts also have a focused left-panel scan for menu controls.

Other supported phases include dialogue, cinematics, being downed, death, respawning, spectating, defeat, results, reconnecting, planning, crafting and explicit idle screens. These use specific supported text, layout or health evidence. A corroborated scorecard can establish **Results** without guessing which side won when the heading is obscured. Winning while dead remains a victory, and a finished match's zero-health feed cannot restore a death cue after the result. Old combat, health and motion observations are cleared when a corroborated lifecycle panel replaces them.

With **Keep a visible game in context for brief app or monitor switches** enabled, a fully visible native game can remain the source for up to 5 seconds. Any explicitly selected monitor remains a capture restriction. A partial overlay can preserve identity for that bounded interval, but covered pixels do not count as fresh screen evidence. The configured Alt+Tab policy applies after the interval. If a specifically selected monitor disappears, reconnect it or choose another monitor explicitly. Automatic display selection and a fixed monitor remain separate choices.

The text reader prepares its models while automatic game detection is enabled and processes one snapshot at a time. It requests new readings at intervals between 0.75 and 2 seconds, adjusted to the time the last read took. A useful first cue can update Current mood before a song changes. Actual recognition time depends on the CPU, visible text and capture availability. Matching a song and preparing online audio can take longer.

In **Follow screen**, confirmed urgent cues and matchmaking or preparation phases can change music before a song ends, with a fade of up to **0.75 seconds**. The current song must have played for at least **1.5 seconds**, the evidence must still be fresh, and a suitable eligible song must be ready. Entering gameplay after match preparation has its own short confirmation guard. Planning and crafting use slower changes, while ordinary motion requires a longer sustained reading. A manually chosen song, a **Play next** request, a pause or a disabled automatic queue takes priority. A prepared scene-driven start is checked again before playback. Dialogue and cinematics use the interruption preference instead of an early song change.

**Game sync** shows the actual adaptive decision, such as waiting for a fresh reading, confirming a change, finding a better match, preparing, fading or keeping a song that already fits. Preparing online audio can delay a transition beyond the fade duration.

### Local League match data

On Windows, local League match data is enabled automatically for the verified active **League of Legends.exe** game window. An explicit saved opt-out remains off. Open the League profile's **League game data** section and change **Follow local match events and player state** to choose otherwise.

Bardwidth reads Riot's documented local Game Client API for the active player's health, death state, respawn timer, scores and local champion takedowns. It can confirm low health, react to material health loss and report a fresh death without waiting for two screen-text reads. Matchmaking and results still use their supported screen cues. Screen lifecycle and outcome evidence retains priority over stale gameplay data.

The request timestamp and game clock bound every observation. Connecting in the middle of a match seeds the old event history, and frozen game time does not refresh a cue. A delayed score update cannot replay a takedown already represented by event history. Fresh local data can remain useful through a pixel-capture failure until its own short expiry. The app reports **League match data unavailable** when the local connection is not providing a fresh observation.

This path uses a fixed loopback HTTPS endpoint with the dedicated Riot certificate. It does not require account credentials and does not apply to remote gameplay videos or console streams. Other games continue to use their supported screen and context signals. Local-data adapter and Reader tests do not establish a measured live **League of Legends ARAM: Mayhem** session. That verification remains outstanding.

![League game-data preference with an explicit sample unavailable status](docs/screenshots/v0.20.0/league-game-data.png)

### Optional game profiles

Games with a hidden HUD, blocked capture, or some localized and custom layouts can still have cues that go unrecognized. You can start without collecting examples or teaching the app a cue. Optional profiles help when the built-in signals are insufficient. For a specific game, open **Profiles** and select its executable. Leave **Intensity** on **Automatic** or override it with **Calm**, **Steady** or **Intense**. Other games retain their own settings.

![Optional game intensity override and soundtrack rules, v0.9.0](docs/profiles-v0.9.0.png)

### Scan installed games

Open **Games** and select **Scan installed games**. Bardwidth reads supported launcher libraries and adds the games it can identify. The scan runs in the background and does not launch any games. It checks known launcher records and bounded installation folders. Supported sources include Steam, Epic, GOG, Riot, Battle.net and several Minecraft launchers. The exact entries found depend on the launcher metadata available on your computer.

The results appear under **Installed games** and can be followed in **Automatic** or **Selected games** mode. Select **Remove** beside any game you do not want followed. Removed games remain excluded when you scan again. Open **Removed games** and select **Restore** to include one again. Your choices are kept when Bardwidth closes.

**Selected games** keeps manually added executables in their own list. Manage scanned results under **Installed games** so removing one also keeps it out of later scans.

For a game outside the supported launcher libraries, use **Selected games** to add its executable. Scanning identifies installed games and their processes. Their moment-to-moment music still depends on the available screen cues.

### Choose a monitor

In **Games → Monitor to follow**, **Follow the game's display (automatic)** follows the actual native game window across connected displays. Selecting a named monitor restricts capture to that display. Use **Refresh monitors** after connecting or disconnecting a display. If a saved display is unavailable, reconnect it or choose another monitor explicitly. Changing this setting clears the previous game context immediately.

For native Wayland, use the desktop sharing picker to choose the window or display. An active shared source takes precedence over the ordinary monitor selector until you stop sharing.

## Choose what happens when you Alt+Tab

**Automatic** follows known fullscreen, borderless and windowed games, with a fullscreen fallback. **Fullscreen / borderless** follows the focused app when it fills a monitor. **Selected games** follows your scanned games and any executable files or process names you add yourself. It matches executable names in both fullscreen and windowed mode. **Any active window** also follows ordinary desktop apps.

![Game settings with multiple selected executables and the three Alt+Tab options, v0.9.0](docs/games-v0.9.0.png)

Once you leave a matching game for an app outside your selection, Bardwidth uses your Alt+Tab setting.

| Setting | What you hear |
| --- | --- |
| **Fade and pause** | The music fades out over 0.65 seconds and pauses in place. Returning fades it back in. A manual pause stays paused. |
| **Keep playing** | The music continues at the last game energy. This is the default. |
| **Follow new app** | The next window’s profile and activity guide the next transition. The new song fades in when the change lasts long enough. |

Switching between two matching apps keeps game sync active. Selecting **Calm**, **Steady** or **Intense** sets a fixed energy and turns off Auto.

## Build your queue

### Automatic queue

**Auto queue** starts enabled. After you press Play, Bardwidth keeps choosing upcoming tracks so you can continue playing without adding each song yourself. Open **Queue** or **Settings** to change its behavior.

| Setting | What happens |
| --- | --- |
| **Follow screen** | Choose upcoming music using the game genre and the latest recognized situation. This is the default. |
| **Related to current song** | Choose upcoming music using the current song's available artist, genre, mood and energy details. |
| **Auto queue off** | Finish the current track and your manual requests, then stop. You can still press Play to choose starting music. |

The **Possible next songs** list shows up to five provisional suggestions. A new game event can change their order or select another eligible song outside that shortlist, including before the current song ends. Preparing a suggestion does not reserve it against a later scene change. Use **Play next** to move a suggestion into your own requests, or its thumbs-down button to exclude it. Your manual requests appear above the automatic list. Changing the automatic queue mode does not remove your manual requests.

Automatic choices skip the current recording and queued copies. Bardwidth saves up to **1,024 distinct played or skipped recordings** across sessions, ordered by playback sequence. The history has no four-hour timeout and does not reset when the system clock changes.

Recent exclusion covers up to **64 recordings within the current matching pool**. For a smaller pool it shrinks to leave an appropriate alternative available. Selection prefers an unplayed or least recently played eligible match, so a finite library can rotate again after its other suitable choices. The full saved history helps rank those older choices. Source, category, likes, dislikes, genre and permission restrictions still apply.

Playback matching ignores common upload labels such as Official Audio when the artist and song can be identified. It keeps distinct performances, remixes and unrelated generic soundtrack titles separate. Buffered tracks and prepared local files also receive a bounded local audio fingerprint. A sufficiently long, close match can identify the same recording under misleading titles. Silence, short samples and weak matches do not establish a duplicate. A ready automatic buffer is checked again against the current scene and rotation policy before playback. Explicit song choices remain available. Fingerprints are compact local summaries, with no audio submitted to an identification service. This improves duplicate detection but does not establish universal matching across altered recordings.

Music discovery excludes recent and already queued recordings before selecting its search results. When it needs fresh songs, it tries varied searches within a bounded retry budget. Your categories, likes and permission filters still apply. You can explicitly play or queue a recent song again, and **Resume last song** remains available separately. A finite library can use its oldest suitable alternative. If no eligible alternative exists, Bardwidth identifies the reason.

**Vary artists and soundtracks when the mood fits** is enabled by default. It prefers different known artists and albums among fitting songs after the rotation policy is applied. This is a ranking preference, so it does not exclude the last usable song or override an explicit request. When there is no automatic alternative, **Replay least recent song** can offer a deliberate repeat while preserving likes, dislikes, sources and streaming permissions. It does not erase the repeat history.

Both modes respect the selected source, music categories, **Liked only**, dislikes and blocked genres. Personal mode uses your local library. YouTube and Both can discover more songs online. Turning Auto queue off clears its generated selections and keeps your manual queue.

**Clear queue** removes every upcoming request and generated selection, then turns Auto queue off so it does not immediately fill again. The current song keeps playing. Turn Auto queue back on when you want continuous music again.

### Add your own requests

![Queue with cover thumbnails, artist, energy, BPM, genre and request priority](docs/screenshots/v0.20.0/queue-and-mood.png)

- **Play next** reserves the next slot, even when a song has a different energy. Your newest Play next request goes first.
- **When it fits** looks for matching energy and mood. After three other selections, the request takes priority over automatic picks. Play next still comes first.
- **Queue** lets you change a request's priority or remove it. The highlighted row is the next pick.
- **More → Edit song details** lets you correct the genre, BPM, energy and mood in Bardwidth. Your original file stays unchanged.

Bardwidth uses a recognized mood tag first, then tempo, then genre. It defaults to Steady if it has too little information. BPM comes from file tags or your entry. Missing values show **BPM unknown**. Personal tracks show the JPEG or PNG cover embedded in the file. A record icon appears if the file has no usable artwork. YouTube links show the original video thumbnail.

<details>
<summary>See the rating buttons and song editor</summary>

![The More menu with thumbs up and thumbs down under Rate song, song details and a genre block, v0.9.0](docs/menu-v0.9.0.png)

![Edit song dialog with genre, tempo in BPM and three energy choices, v0.9.0](docs/edit-v0.9.0.png)

</details>

## Hide songs and genres

Use **thumbs down** to hide a song from the library, playlists, queue and automatic picks. To bring it back, open **Filters → Disliked songs** and choose **Restore**. Matching artist and title tags can tie together local files and links, including different recordings with the same labels. Files with incomplete tags use a file fingerprint.

Enter comma-separated genres in **Filters** or choose **More → Block** on a song. Any matching genre tag excludes the song. Capitalization does not matter.

<details>
<summary>See genre exclusions and how to restore songs</summary>

![Filters tab with excluded genres and restore buttons for disliked songs, v0.9.0](docs/filters-v0.9.0.png)

</details>

## Privacy and playback

Bardwidth samples motion at 64 × 36 and reads HUD geometry at 384 × 216 up to four times per second. On-device text recognition uses separate snapshots of the followed window or the source you shared through the desktop picker. If a game blocks screen capture, try borderless mode. Bardwidth loads art for visible tracks and caches up to 96 small thumbnails in memory. For YouTube links, it requests the image for the saved video ID from `i.ytimg.com`. The YouTube label stays visible if the image is unavailable. Personal files are read locally.

The default ordinary crossfade is 4 seconds, adjustable from 0.5 to 12 seconds. Fresh confirmed urgent cues and matchmaking or preparation phases can use a fade of up to 0.75 seconds after their playback and evidence guards. Sustained motion uses a longer hold and a fade of up to 2 seconds. Short songs can shorten the overlap. Fades follow elapsed time without beat matching.

Windows stores settings, queue and library entries in `%LOCALAPPDATA%\Bardwidth\library.json`. On Linux, they are in `$XDG_STATE_HOME/Bardwidth/library.json` or `~/.local/state/Bardwidth/library.json`. A second instance has read-only access to saved settings.

Windows communication signals report observed call events. A call already in progress when Bardwidth opens may initially appear only as another app's audible audio. Linux activity reporting requires a reachable PulseAudio-compatible server, and session lock reporting requires the desktop's session service. Unsupported or unavailable signals remain explicitly unavailable. Native Wayland does not offer the same general input-idle and foreground-window information as X11.

Windows outputs with unique device names use their stable endpoint identity, with migration from older saved names. Devices with indistinguishable names still require careful explicit selection. On Linux, a desktop audio server may move a virtual default stream before a polling observer can detect the route change. Select an explicit hardware output when preventing any automatic speaker routing is essential.

## Backups and diagnostics

Open **Settings → Library backup and recovery** to export, import or restore a library backup. Successful saves retain a valid previous snapshot. A damaged or missing primary file with a saved backup opens a recovery session instead of overwriting that backup. Explicit restore preserves the pre-restore file. A second Bardwidth window cannot restore over the window holding the library writer lock, and exports cannot target the active data folder.

**Copy diagnostic report** creates a report you can review and share yourself. Report version **2** records the actual adaptive music decision separately from the interruption response. A **Keep** response for calls or other audio does not mean the scene-selection system chose to keep the current song. The report includes desired mood and energy, track-start and automatic-transition counts, current song age, buffering state and local League data availability.

Capture diagnostics distinguish polling from actual visual and text capture attempts, verified frames, and the age of the latest captured samples. Up to **256 recent entries** record state changes and a **30-second heartbeat** when the state is unchanged, making a long stretch of missing capture distinguishable from an uneventful but active source. The report also includes selected-output scope, monitor choice, filter counts and storage status. It omits screen images, OCR text, document titles, song identities, personal paths, device names and account details.

## What has been verified

### v0.20.0 development status

**The recognition release gate is still open.** The complete [265-image replay at runtime source `c24cda8`](https://github.com/HaytamElbouhmidi/Bardwidth/actions/runs/49208134939) matched **29 of 144 Menu or Planning labels**, with **0 false Menu or Planning scenes across 121 non-target images**. It retained all selected original images and labels. The seven original follow-up positives, now development-exposed, remain **5 of 7**, with **0 false scenes across their five controls**. These results do not establish unfamiliar-game coverage.

The previous `d52bc10f` checkpoint matched **26 of 144** target labels. Its [report](https://github.com/HaytamElbouhmidi/Bardwidth/blob/14abed91fc0cffe727e8c9a20644d55b6e53c5d9/tests/gameplay/development-reader-repair-0.20.0/REPORT.md) preserves every selected input, the four gains since the earlier checkpoint, source hashes and remaining failures. The current replay adds three Planning matches with no lost matches. Menu remains **13 of 103**, and Planning reaches **16 of 41**. Both native platforms passed **23 of 24** Reader cases at d52bc and failed the same additional Planning example. That failed checkpoint remains unchanged.

The later runtime source `c24cda8` passed [native workflow 49205037630](https://github.com/HaytamElbouhmidi/Bardwidth/actions/runs/49205037630):

| Runtime gate | Windows | Linux |
| --- | ---: | ---: |
| General unit tests | 705 passed, 0 failed | 746 passed, 0 failed |
| Required Reader cases | 24 of 24 passed | 24 of 24 passed |
| Maximum capture-to-observation age in those cases | 1,002.421 ms | 1,501.660 ms |

The repaired Planning example passed on both platforms. These are asynchronous fixture replays at production geometry, with the existing 2,400 ms worker deadline. They exclude physical capture and live-game latency. A separate local build3 Reader failure remains recorded, alongside a synchronous diagnostic that took 3,223 ms on the local host. The [runtime report](tests/gameplay/RUNTIME-REPORT-0.20.0.md) preserves the complete successful and failed records, package checks and fourteen native UI captures. Passing this fixture suite does not complete the broader recognition gate or verify a live ARAM: Mayhem match.

A controlled 5,000-song workload recorded median selection cost of **1.017 ms** and median provisional-queue refill cost of **2.779 ms** after the eligibility cache repair. Its [resource report](tests/resources/runtime-0.20.0/REPORT.md) retains the slower earlier run, all raw values and the different tie-breaking seeds. It does not measure gameplay frame rates or complete application memory. v0.20.0 remains a development source, with production publication still pending.

### Published v0.19.0 evidence

**The independent follow-up missed all seven positive scenes in v0.19.0.** That release source recognized **0 of 4 Menu** and **0 of 3 Planning** examples in a separately frozen 12-image selection. All seven produced Abstain, with **0 false scenes on 5 controls**. No further parser changes were made against that result before the v0.19.0 release. The negative generalization evidence and original labels remain unchanged.

The automated checks cover playback state, saved sessions, queue cancellation, scan exclusions, package validation and update rollback. The v0.16.0 regressions add independent call and media handling, output scope, pinned source identity, controller activity, recording fingerprints, connection retries, library recovery and startup-confirmed update transactions. The [scenario verification matrix](https://github.com/HaytamElbouhmidi/Bardwidth/blob/main/docs/scenarios-v0.16.0.md) records the specific paths and remaining live-hardware checks. These checks do not establish reliable gameplay recognition for every game or scene.

The final v0.19 development replay retains **54 images across 11 titles**, including the same **19 positive labels and 35 controls**. Both runs use the release profile at optimization level 2 with one OCR thread. The [v0.19 recognition report](https://github.com/HaytamElbouhmidi/Bardwidth/blob/main/tests/gameplay/REPORT-0.19.0.md) records final source hashes, individual results, the earlier pre-card snapshots and the independent evaluations.

| Evaluation | Exact positive matches | Coarse Results mismatches | Positive abstentions | False scenes on controls |
| --- | --- | --- | --- | --- |
| One Full pass | 11 of 19 | 2 of 19 | 6 of 19 | 0 of 35 |
| Production-region discovery on each still image | 12 of 19 | 2 of 19 | 5 of 19 | 0 of 35 |

Both modes recognize the retained Hades low-health and boss examples, the VALORANT menu, queue and loading previews, and all six SuperTuxKart menu examples. Discovery additionally recognizes the Euro Truck Simulator 2 menu through its focused control panel. The VALORANT images labeled Victory and Defeat produce only **Results**, so both remain exact-label mismatches. Discovery still abstains on the Hollow Knight boss and menu and all three combat-labeled stills. The original expectations remain unchanged.

These 54 inputs were inspected during development. Discovery reads successive regions of the same still image, without native capture, asynchronous Reader freshness or temporal combat tracking. Its results are development regressions, not a measurement of live discovery latency or complete game coverage. The separate [visual and temporal evidence report](https://github.com/HaytamElbouhmidi/Bardwidth/blob/main/tests/gameplay/VISUAL-REPORT-0.19.0.md) distinguishes component checks and genuine video sequences from broad pipeline accuracy. Historical reports, including the [v0.18 findings](https://github.com/HaytamElbouhmidi/Bardwidth/blob/main/tests/gameplay/REPORT-0.18.0.md), retain their original results.

The first evaluation of a separately frozen **24-image unseen selection** recognized **0 of 3 Menu examples** and produced **0 false scenes across 21 controls**. That initial result is retained unchanged. After those misses were examined, targeted choice and inventory rules recognized **2 of 3 menus**, still with **0 false scenes across 21 controls**. The shop remains missed. This later run is explicitly development-exposed. The selection contains no labeled boss, low-health, combat or match-outcome positives and cannot establish their recall.

Both final native jobs passed in [workflow run 49165187599](https://github.com/HaytamElbouhmidi/Bardwidth/actions/runs/49165187599) at production source `44930e04329e558799cfe9e4f0df75f8f1654cbe`. The general unit suites passed **585 tests on Windows** and **628 on Linux**, with zero failures. Each platform also passed all **nine required Reader cases**, delivering 18 observations from supplied fixture pixels. Maximum capture-to-observation age was **628.094 ms on Windows** and **500.542 ms on Linux**, within the unchanged **2.5-second lifecycle freshness limit**. These are asynchronous Reader ages on the CI runners, not physical screen-capture latency.

The Reader cases cover the rendered Final Lap control, Dota queue and discovery readings, the legacy League preview, the VALORANT queue, two coarse Results previews, and the supplementary League queue and lobby frames. The latter two are only 498 by 281 pixels and come from one retained client clip. They remain supplementary same-session evidence. These small sets do not establish coverage of every current client or matchmaking layout. The exact observations and native source hashes are retained in the [final Reader record](https://github.com/HaytamElbouhmidi/Bardwidth/blob/main/tests/gameplay/reader-final-0.19.0.json).

The same successful native run passed Clippy, packaged-model and platform integration checks. It validated and installed the actual portable Linux archive in a disposable user folder, including the application layout, version marker, launcher and preservation of saved library data. Update recovery tests cover interrupted replacement, failed startup and rollback. The Windows package gate also exercised the frozen v0.13 updater against the built compatibility ZIP.

The [controlled resource workload](https://github.com/HaytamElbouhmidi/Bardwidth/blob/main/tests/resources/README.md) measures repeated selection from 5,000 song records, a bounded five-song queue, recent history and local audio analysis. It does not measure gameplay frame rates or complete application memory. The retained historical v0.18.0 interface images use sample data and [recorded capture provenance](https://github.com/HaytamElbouhmidi/Bardwidth/blob/main/tests/ui_screenshots/manifest-0.18.0.json).

The metadata coverage audit is also incomplete. Verified Steam Store metadata and partial public SteamDB observations are recorded separately in the [coverage audit](https://github.com/HaytamElbouhmidi/Bardwidth/blob/main/data/coverage/AUDIT.md). This release does not claim complete current rankings or complete gameplay recognition across Steam tags.

Windows signing and Store distribution still require the maintainer account setup described above. Linux system feed updates remain blocked pending recovery of the original signing key or a verified replacement-key migration. These are release requirements that local unit tests cannot resolve.

## Build from source

Bardwidth includes playback code from [ytm-rs](https://github.com/grapedjuice/ytm-rs) and is distributed under [GPLv3](LICENSE). Each GitHub release includes the exact version's source archive. See [third-party notices](THIRD-PARTY-NOTICES.md) for the upstream code and playback components.

Use stable Rust. On Windows x64, install the Visual Studio C++ build tools and Windows SDK. On Linux x64, install your distribution's ALSA, OpenSSL, Wayland, OpenGL and XKB development packages. For example, on Ubuntu these are `libasound2-dev`, `libssl-dev`, `libwayland-dev`, `libgl1-mesa-dev`, `libxkbcommon-dev`, `libxkbcommon-x11-dev`, `libpipewire-0.3-dev`, `libspa-0.2-dev`, `libpulse-dev` and `libclang-dev`. The desktop build workflow verifies and packages the OCR models. A source build without the models can still read HUD cues and motion.

```sh
cargo test --locked
cargo build --release --locked
```

The executable is at `target/release/bardwidth.exe` on Windows and `target/release/bardwidth` on Linux.
