# Bardwidth

**[Download Windows ZIP](https://github.com/HaytamElbouhmidi/Bardwidth/releases/latest/download/Bardwidth-Windows-x64.zip)** · **[Linux terminal install](#linux-setup)** · [Release notes](https://github.com/HaytamElbouhmidi/Bardwidth/releases/latest) · v0.13.0

Bardwidth is a Rust music player that follows the pace of your game. A quiet stretch of exploration can bring in a slower song. When the action picks up, Bardwidth can crossfade to something faster.

![Bardwidth showing the library and the thumbs-up and thumbs-down buttons beside the playing track](docs/reactions-v0.9.0.png)

*Screenshots show Bardwidth v0.9.0 with sample track details, local cover art and YouTube thumbnails.*

## Windows setup

Download the [Windows x64 ZIP](https://github.com/HaytamElbouhmidi/Bardwidth/releases/latest/download/Bardwidth-Windows-x64.zip), select **Extract All**, and open **Bardwidth.exe**. Pick a folder you can write to, such as a Bardwidth folder in Documents. Keep the extracted files together and leave the executable named **Bardwidth.exe**.

If you have v0.8.1 or earlier, close that copy and download the ZIP once to get the updater. Your music folders, ratings, queue and profiles are stored separately.

### Update on Windows

1. Open **Settings** and select **Check for updates**.
2. If a newer version is available, select **Update and restart** when you are ready to stop playback. Bardwidth downloads the Windows ZIP, verifies its SHA-256 checksum, replaces the app files and reopens.

**Automatic checks are off by default.** Enable **Check automatically when Bardwidth starts** to check once at launch. You still choose when to download and install. Clear the checkbox to return to manual checks.

![Windows update controls with startup checks turned off](docs/windows-update-v0.9.0.png)

*The Windows update panel is shown in a preview build running on Linux.*

## Linux setup

On a 64-bit Intel or AMD PC, paste this command into your terminal. It detects your distro, installs Bardwidth, and adds its signed GitHub feed for system updates. Your terminal may ask for your system password. Open **Bardwidth** from your app menu when it finishes.

```bash
bash -c '
installer=$(mktemp) || exit 1
trap "rm -f -- \"$installer\"" EXIT
url=https://raw.githubusercontent.com/HaytamElbouhmidi/Bardwidth/packages/install.sh
if command -v curl >/dev/null; then
    curl -fsSL "$url" -o "$installer" || exit 1
else
    wget -q -O "$installer" "$url" || exit 1
fi
bash "$installer"
'
```

Run your normal software updates to receive new Bardwidth releases. If you prefer the terminal, use your distro's command below.

| Distro | System update command |
| --- | --- |
| Debian 12+, Ubuntu 22.04+, Linux Mint 21+, Pop!_OS 22.04+ and compatible APT distros | `sudo apt update && sudo apt upgrade` |
| Arch Linux, CachyOS, EndeavourOS and compatible pacman distros | `sudo pacman -Syu` |
| Fedora and compatible DNF distros | `sudo dnf upgrade --refresh` |

On other distros, extract the [portable Linux x64 archive](https://github.com/HaytamElbouhmidi/Bardwidth/releases/latest/download/Bardwidth-Linux-x64.tar.gz) and run **Bardwidth** in that folder, or run `./Bardwidth` from a terminal opened there. It requires glibc 2.35 or newer, OpenSSL 3, desktop graphics libraries, and ALSA or PipeWire with ALSA output. Update the portable copy by extracting a newer release.

Game detection and capture work with **X11**. An XWayland game can also work when the compositor exposes its active window. On a native Wayland game, use a fixed music intensity. Playback, playlists and the player window work in both desktop sessions. For full automatic game sync, use an X11 session if your desktop offers one.

Package and portable updates keep your music folders, queue and profiles.

## Start playing

Open your game, then press **Play** in Bardwidth. If there is a saved song from your previous session, Play returns to that song first. Local songs resume from the saved position. Online songs restart from the beginning because seeking within online tracks is unavailable.

When there is no saved song to resume, Bardwidth uses the visible game or app identity and recognized HUD cues to choose starting music. When it has too little information, it starts with a steady mix and adjusts as cues become clear. These are the same game, window and HUD signals shown in **Game sync**.

With **YouTube** or **Both** selected, Bardwidth can find music on YouTube Music itself. You do not need to paste a song link or build a playlist to get started. Your selected sources, likes-only setting, dislikes and category filters still apply. In **Personal** mode, add local music with **Add music** or link folders first.

**Auto queue is on by default.** Bardwidth keeps upcoming music ready after playback starts. Open **Queue** or **Settings** to choose **Follow screen**, choose **Related to current song**, or turn Auto queue off. Your own **Play next** requests take priority. See [automatic queue](#automatic-queue) for the controls.

Automatic game recognition is also on by default. To build a saved list without finding executable files yourself, open **Games → Scan installed games**. You can remove any result and restore it later.

Open **Settings → Playback device** to choose an available audio output. Bardwidth remembers your choice. **System default** uses the output configured in your operating system. Use **Refresh devices** after connecting a headset, speakers, or DAC. On Linux, some devices managed by PipeWire or PulseAudio appear only in the desktop sound settings. Choose **System default** to use that route.

![The playback device selector in Bardwidth settings on Linux](docs/settings-v0.9.0.png)

## Choose your music

| Source | What plays |
| --- | --- |
| **Personal** | Choose from your local files, with automatic queuing when enabled. Music works offline. |
| **YouTube** | Find music automatically or play saved YouTube links. Use **+ YouTube link** or **+ Playlist** when you want a specific choice. |
| **Both** | Use local tracks, saved links and automatically discovered YouTube music in one player. |

### Play YouTube audio in Bardwidth

1. Choose **YouTube** or **Both** and press **Play**. Bardwidth can find a starting song using recognized game, app and HUD cues. To choose a particular song instead, use **+ YouTube link** and paste its video or YouTube Music URL.
2. The first time you play YouTube, Bardwidth gets and verifies the required playback components automatically. Keep the app open while it shows **Preparing YouTube**.
3. Leave **Auto queue** enabled to keep music coming. You can switch between music related to the current song and music selected for the screen context.

![Adding a YouTube Music link with a title, artist, genre and energy level](docs/youtube-v0.9.0.png)

Bardwidth stores its verified playback components in your user's application data. Windows uses `%LOCALAPPDATA%\Bardwidth\runtime`. Linux uses `$XDG_DATA_HOME/Bardwidth/runtime` or `~/.local/share/Bardwidth/runtime`. They run only when Bardwidth prepares a YouTube track. After first-time setup, allow up to 30 seconds to prepare a track. A track that loads in time can crossfade with the previous song. A slow request can leave a gap. Personal files work offline.

This version supports public videos that yt-dlp can access and decode. Premium-only playback and seeking within online tracks are unavailable. Update Bardwidth if YouTube changes its service. Switching sources puts requests from the disabled source on hold.

Use music you own or have permission to play and mix. Supported local formats include MP3, FLAC, WAV, Ogg Vorbis, M4A and AAC. Playback depends on the codec inside the file.

<details>
<summary>See how to link multiple folders</summary>

![The Folders tab with three music folders, Rescan and Unlink](docs/folders-v0.9.0.png)

Linked folders include subfolders. Bardwidth checks them on startup when personal music is enabled. Use **Rescan** after adding or retagging songs. **Unlink** removes that folder from Bardwidth and leaves the files on disk.

</details>


### Import a YouTube playlist

Select **+ Playlist**, paste a public or unlisted playlist link, and pick how to use it.

| Option | What happens |
| --- | --- |
| **Play playlist next** | Plays the eligible tracks in their playlist order after the current track. Starts right away when the player is idle. |
| **Mix by situation** | Adds the tracks to the adaptive library. Bardwidth chooses songs based on the game and available track details. |

![Playlist import with ordered playback and adaptive playback options](docs/playlist-v0.9.0.png)

Importing a playlist keeps your current source. In **Personal** mode, the playlist is saved without starting or queuing it. Switch to **YouTube** or **Both**, open **Playlists** and choose the tracks you want to queue.

Imported energy and mood are estimates when the playlist has limited track details. Existing song edits, dislikes and genre filters still apply.

### Act on several tracks at once

Open **Playlists**, choose an imported playlist, and check individual tracks or use **Select all**. Choose **Like selected** or **Dislike selected** to rate them together. **Play next** queues the eligible selection in playlist order. **When it fits** lets Bardwidth schedule each selected song using the game situation.

![An imported playlist with all seven tracks selected and bulk like, dislike and queue actions](docs/playlist-actions-v0.9.0.png)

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

When YouTube is enabled, starting playback and the automatic queue can search YouTube Music for candidates. Follow screen uses situation terms such as *tense stealth music*. Related to current song uses the available song details to find similar music. Selected categories, dislikes and blocked genres apply to both modes. Local lyrics from audio tags or a same-name `.lrc` file can help match a song’s theme. Bardwidth keeps the lyric text on your PC and uses the available song details when tags are sparse.

![Music categories and liked-only filters in Bardwidth](docs/selection-v0.9.0.png)

## Automatic game music

Bardwidth uses the game genre, HUD shapes and on-screen text to choose music. Detection starts automatically. It can follow installed games, emulator windows, console streams and visible gameplay from a browser or calls. Fullscreen works as a fallback when the app gives Bardwidth too little context. When a game is unfamiliar, the music starts steady and reacts as cues are confirmed. Motion can help choose the next song. Early crossfades require stronger evidence.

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

A visible boss health bar can keep the music intense through slow phases. Ordinary movement in a race or platformer stays steady. When Bardwidth recognizes a pause menu or loading screen, it holds the current mix. If a track finishes loading after the moment that triggered it has passed, the player rechecks the situation before switching. The **Game sync** panel shows the situation and its source.

Games with a hidden HUD, blocked capture, or some localized and custom layouts can still have cues that go unrecognized. For a specific game, open **Profiles** and select its executable. Leave **Intensity** on **Automatic** or override it with **Calm**, **Steady** or **Intense**. Other games retain their own settings.

![Optional game intensity override and soundtrack rules](docs/profiles-v0.9.0.png)

### Scan installed games

Open **Games** and select **Scan installed games**. Bardwidth reads supported launcher libraries and adds the games it can identify. The scan runs in the background and does not launch any games. It checks known installation locations rather than searching every file on your computer.

The results appear under **Installed games** and can be followed in **Automatic** or **Selected games** mode. Select **Remove** beside any game you do not want followed. Removed games remain excluded when you scan again. Open **Removed games** and select **Restore** to include one again. Your choices are kept when Bardwidth closes.

**Selected games** keeps manually added executables in their own list. Manage scanned results under **Installed games** so removing one also keeps it out of later scans.

For a game outside the supported launcher libraries, use **Selected games** to add its executable. Scanning identifies installed games and their processes. Their moment-to-moment music still depends on the available screen cues.

## Choose what happens when you Alt+Tab

**Automatic** follows detected games and fullscreen apps. **Any fullscreen app** follows the focused app when it fills a monitor, including borderless games. **Selected games** follows your scanned games and any executable files or process names you add yourself. It matches executable names in both fullscreen and windowed mode. **Any active window** also follows ordinary desktop apps.

![Game settings with multiple selected executables and the three Alt+Tab options](docs/games-v0.9.0.png)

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

The **Coming up automatically** list shows the generated selections. Use **Play next** to move a suggestion into your own requests, or its thumbs-down button to exclude it. Your manual requests appear above the automatic list. Changing the automatic queue mode does not remove your manual requests.

Both modes respect the selected source, music categories, **Liked only**, dislikes and blocked genres. Personal mode uses your local library. YouTube and Both can discover more songs online. Turning Auto queue off clears its generated selections and keeps your manual queue.

### Add your own requests

![Queue with cover thumbnails, artist, energy, BPM, genre and request priority](docs/queue-v0.9.0.png)

- **Play next** reserves the next slot, even when a song has a different energy. Your newest Play next request goes first.
- **When it fits** looks for matching energy and mood. After three other selections, the request takes priority over automatic picks. Play next still comes first.
- **Queue** lets you change a request's priority or remove it. The highlighted row is the next pick.
- **More → Edit song details** lets you correct the genre, BPM, energy and mood in Bardwidth. Your original file stays unchanged.

Bardwidth uses a recognized mood tag first, then tempo, then genre. It defaults to Steady if it has too little information. BPM comes from file tags or your entry. Missing values show **BPM unknown**. Personal tracks show the JPEG or PNG cover embedded in the file. A record icon appears if the file has no usable artwork. YouTube links show the original video thumbnail.

<details>
<summary>See the rating buttons and song editor</summary>

![The More menu with thumbs up and thumbs down under Rate song, song details and a genre block](docs/menu-v0.9.0.png)

![Edit song dialog with genre, tempo in BPM and three energy choices](docs/edit-v0.9.0.png)

</details>

## Hide songs and genres

Use **thumbs down** to hide a song from the library, playlists, queue and automatic picks. To bring it back, open **Filters → Disliked songs** and choose **Restore**. Matching artist and title tags can tie together local files and links, including different recordings with the same labels. Files with incomplete tags use a file fingerprint.

Enter comma-separated genres in **Filters** or choose **More → Block** on a song. Any matching genre tag excludes the song. Capitalization does not matter.

<details>
<summary>See genre exclusions and how to restore songs</summary>

![Filters tab with excluded genres and restore buttons for disliked songs](docs/filters-v0.9.0.png)

</details>

## Privacy and playback

Bardwidth samples motion at 64 × 36 and reads HUD geometry at 192 × 108 up to four times per second. On-device text recognition uses separate snapshots of the active window. If a game blocks screen capture, try borderless mode. Bardwidth loads art for visible tracks and caches up to 96 small thumbnails in memory. For YouTube links, it requests the image for the saved video ID from `i.ytimg.com`. The YouTube label stays visible if the image is unavailable. Personal files are read locally.

The default local crossfade is 4 seconds, adjustable from 0.5 to 12 seconds. A sustained jump to Intense can trigger a 0.75-second fade. Short songs can shorten the overlap. Fades follow elapsed time without beat matching.

Windows stores settings, queue and library entries in `%LOCALAPPDATA%\Bardwidth\library.json`. On Linux, they are in `$XDG_STATE_HOME/Bardwidth/library.json` or `~/.local/state/Bardwidth/library.json`. A second instance has read-only access to saved settings.

## Build from source

Bardwidth includes playback code from [ytm-rs](https://github.com/grapedjuice/ytm-rs) and is distributed under [GPLv3](LICENSE). Each GitHub release includes the exact version's source archive. See [third-party notices](THIRD-PARTY-NOTICES.md) for the upstream code and playback components.

Use stable Rust. On Windows x64, install the Visual Studio C++ build tools and Windows SDK. On Linux x64, install your distribution's ALSA, OpenSSL, Wayland, OpenGL and XKB development packages. For example, on Ubuntu these are `libasound2-dev`, `libssl-dev`, `libwayland-dev`, `libgl1-mesa-dev` and `libxkbcommon-dev`. The desktop build workflow verifies and packages the OCR models. A source build without the models can still read HUD cues and motion.

```sh
cargo test --locked
cargo build --release --locked
```

The executable is at `target/release/bardwidth.exe` on Windows and `target/release/bardwidth` on Linux.
