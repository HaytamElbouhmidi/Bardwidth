# Bardwidth

**[Download Bardwidth for Windows x64](https://github.com/HaytamElbouhmidi/Bardwidth/releases/latest/download/Bardwidth-Windows-x64.zip)** · [Release notes](https://github.com/HaytamElbouhmidi/Bardwidth/releases/latest) · v0.5.0

Bardwidth is a Rust music player that follows the pace of your game. A quiet stretch of exploration can bring in a slower song. When the action picks up, Bardwidth can crossfade to something faster.

![Bardwidth with the personal library, source selector, game activity and player controls](docs/player.png)

*These screenshots show the app with sample tags, example local covers, YouTube video thumbnails and simulated activity.*

## Start playing

1. [Download the ZIP](https://github.com/HaytamElbouhmidi/Bardwidth/releases/latest/download/Bardwidth-Windows-x64.zip), right-click it, choose **Extract All**, then open **Bardwidth.exe**.
2. Add your music. For local music, use **Add music** or link one or more folders. For YouTube, use **+ YouTube link** or **+ Playlist**.
3. Press **Play** and open your game. Automatic game recognition is on by default.

## Choose your music

| Source | What plays |
| --- | --- |
| **Personal** | Your local files play automatically with crossfades, including when the game changes pace. |
| **YouTube** | Play saved YouTube links through yt-dlp. Select **+ YouTube link** to add a song and its details. |
| **Both** | Use one queue for personal tracks and saved links. Automatic picks favor a matching energy and alternate sources when equally suitable. |

### Play YouTube audio in Bardwidth

1. Select **+ YouTube link** and save a video or YouTube Music URL. Enter its genre, energy and BPM if you know them.
2. Choose **YouTube** or **Both** and press Play. The first time you play YouTube, Bardwidth gets and verifies the required playback components automatically. Keep the app open while it shows **Preparing YouTube**.
3. After setup, Bardwidth reuses the components and plays audio through its Rust mixer. Personal music works offline and leaves YouTube setup alone.

![Bardwidth playback controls while a YouTube track is selected](docs/youtube.png)

Bardwidth stores its verified playback components under `%LOCALAPPDATA%\Bardwidth\runtime`. They run only when Bardwidth prepares a YouTube track. After first-time setup, allow up to 30 seconds to prepare a track. A track that loads in time can crossfade with the previous song. A slow request can leave a gap. Personal files work offline.

This version supports public videos that yt-dlp can access and decode. Account sign-in, Premium-only content and seeking within online tracks are unavailable. Update Bardwidth if YouTube changes its service. Switching sources puts requests from the disabled source on hold.

Use music you own or have permission to play and mix. Supported local formats include MP3, FLAC, WAV, Ogg Vorbis, M4A and AAC. Playback depends on the codec inside the file.

<details>
<summary>See how to link multiple folders</summary>

![The Folders tab with three music folders, Rescan and Unlink](docs/folders.png)

Linked folders include subfolders. Bardwidth checks them on startup when personal music is enabled. Use **Rescan** after adding or retagging songs. **Unlink** removes that folder from Bardwidth and leaves the files on disk.

</details>


### Import a YouTube playlist

Select **+ Playlist**, paste a public or unlisted playlist link, and pick how to use it.

| Option | What happens |
| --- | --- |
| **Play playlist next** | Plays the eligible tracks in their playlist order after the current track. Starts right away when the player is idle. |
| **Mix by situation** | Adds the tracks to the adaptive library. Bardwidth chooses songs based on the game and available track details. |

![Playlist import with ordered playback and adaptive playback options](docs/playlist.png)

Imported energy and mood are estimates when the playlist has limited track details. Existing song edits, dislikes and genre filters still apply.

## Automatic game music

Bardwidth uses the active game's genre, visible HUD cues and on-screen text to choose a soundtrack. It favors cues with a clear match. When a cue is unclear or absent, the game genre and motion provide a baseline. It runs locally and includes the recognition models in the Windows ZIP.

| Genre | Example cues |
| --- | --- |
| Racing | Final lap or a race result |
| Turn-based | A battle menu, boss cue or victory |
| Platformer | A boss health bar or stage clear |
| Shooter | A strong low-health effect, objective text or round result |
| MOBA | Visible objective warnings, low-health cues or the match result |
| Other genres | Recognized boss, combat, victory and recovery cues |

A visible boss health bar can keep the music Intense through slow phases. Racing and platforming stay Steady during ordinary fast movement. The **Game sync** panel shows the current situation and what drove the music.

For a specific game, open **Profiles** and select its executable. Leave **Intensity** on **Automatic** or override it with **Calm**, **Steady** or **Intense**. Other games retain their own settings.

![Optional game intensity override and soundtrack rules](docs/profiles.png)

## Choose what happens when you Alt+Tab

**Automatic** follows detected games and fullscreen apps. **Any fullscreen app** follows the focused app when it fills a monitor, including borderless games. **Selected games** lets you select several `.exe` files at once or enter names separated by commas. It matches executable names in both fullscreen and windowed mode. **Any active window** also follows ordinary desktop apps.

![Game settings with multiple selected executables and the three Alt+Tab options](docs/games.png)

Once you leave a matching game for an app outside your selection, Bardwidth uses your Alt+Tab setting.

| Setting | What you hear |
| --- | --- |
| **Fade and pause** | The music fades out over 0.65 seconds and pauses in place. Returning fades it back in. A manual pause stays paused. |
| **Keep playing** | The music continues at the last game energy. This is the default. |
| **Follow new app** | The next window’s profile and activity guide the next transition. The new song fades in when the change lasts long enough. |

Switching between two matching apps keeps game sync active. Selecting **Calm**, **Steady** or **Intense** sets a fixed energy and turns off Auto.

## Build your queue

![Queue with cover thumbnails, artist, album, energy, BPM, genre and request priority](docs/queue.png)

- **Play next** reserves the next slot, even when a song has a different energy. Your newest Play next request goes first.
- **When it fits** looks for matching energy and mood. After three other selections, the request takes priority over automatic picks. Play next still comes first.
- **Queue** lets you change a request's priority or remove it. The highlighted row is the next pick.
- **More → Edit song details** lets you correct the genre, BPM, energy and mood in Bardwidth. Your original file stays unchanged.

Bardwidth uses a recognized mood tag first, then tempo, then genre. It defaults to Steady if it has too little information. BPM comes from file tags or your entry. Missing values show **BPM unknown**. Personal tracks show the JPEG or PNG cover embedded in the file. A record icon appears if the file has no usable artwork. YouTube links show the original video thumbnail.

<details>
<summary>See the song menu and tag editor</summary>

![Open More menu with Edit song details, Dislike song and genre exclusion](docs/menu.png)

![Edit song dialog with genre, tempo in BPM and three energy choices](docs/edit.png)

</details>

## Hide songs and genres

**Dislike** removes the song from the library view, queue and automatic picks until you restore it in **Filters**. Matching artist and title tags can tie together local files and links, including different recordings with the same labels. Files with incomplete tags use a file fingerprint.

Enter comma-separated genres in **Filters** or choose **More → Block** on a song. Any matching genre tag excludes the song. Capitalization does not matter.

<details>
<summary>See genre exclusions and how to restore songs</summary>

![Filters tab with excluded genres and restore buttons for disliked songs](docs/filters.png)

</details>

## Performance and privacy

Bardwidth samples motion at 64 × 36 and reads HUD geometry at 192 × 108 up to four times per second. On-device text recognition samples less often, adjusting its interval to keep CPU use down. If a game blocks screen capture, try borderless mode. Bardwidth loads art for visible tracks and caches up to 96 small thumbnails in memory. For YouTube links, it requests the image for the saved video ID from `i.ytimg.com`. The YouTube label stays visible if the image is unavailable. Personal files are read locally.

The default local crossfade is 4 seconds, adjustable from 0.5 to 12 seconds. A sustained jump to Intense can trigger a 0.75-second fade. Short songs can shorten the overlap. Fades follow elapsed time without beat matching.

Settings, queue and library entries are stored in `%LOCALAPPDATA%\Bardwidth\library.json`. A second instance has read-only access to saved settings.

## Build from source

Bardwidth includes playback code from [ytm-rs](https://github.com/grapedjuice/ytm-rs) and is distributed under [GPLv3](LICENSE). Each GitHub release includes the exact version's source archive. See [third-party notices](THIRD-PARTY-NOTICES.md) for the upstream code and playback components.

Use stable Rust on Windows x64 with the Visual Studio C++ build tools and the Windows SDK. The Windows workflow verifies and packages the two OCR model files. A source build without the models can still read HUD cues and motion.

```powershell
cargo test --locked
cargo build --release --locked
```

The executable is at `target\release\bardwidth.exe`.
