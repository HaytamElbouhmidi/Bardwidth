# Bardwidth

**[Download Bardwidth for Windows x64](https://github.com/HaytamElbouhmidi/Bardwidth/releases/latest/download/Bardwidth-Windows-x64.zip)** · [Release notes](https://github.com/HaytamElbouhmidi/Bardwidth/releases/latest) · v0.3.0

Bardwidth is a Rust music player that follows the pace of your game. A quiet stretch of exploration can bring in a slower song. When the action picks up, Bardwidth can crossfade to something faster.

![Bardwidth with the personal library, source selector, game activity and player controls](docs/player.png)

*These screenshots show the app with sample tags, example local covers, YouTube video thumbnails and simulated activity. The GTA VI example is from Trailer 1. No songs or game soundtracks are included.*

## Start playing

1. [Download the ZIP](https://github.com/HaytamElbouhmidi/Bardwidth/releases/latest/download/Bardwidth-Windows-x64.zip), right-click it, choose **Extract All**, then open **Bardwidth.exe**.
2. Select **Personal**. Open **Folders → Link folders** and choose one or more music folders. Use **Add music** to pick individual files. You can also drop files and folders onto the window.
3. Open **Games**, enable **Game sync**, and choose **Any fullscreen app** or **Selected games**.
4. Press **Play** and switch to your game. Bardwidth keeps working when minimized.

## Choose your music

| Source | What plays |
| --- | --- |
| **Personal** | Your local files play automatically with crossfades, including when the game changes pace. |
| **YouTube** | Play saved YouTube links through yt-dlp. Select **+ YouTube link** to add a song and its details. |
| **Both** | Use one queue for personal tracks and saved links. Automatic picks favor a matching energy and alternate sources when equally suitable. |

### Play YouTube audio in Bardwidth

1. Download `yt-dlp.exe` from the [official yt-dlp release](https://github.com/yt-dlp/yt-dlp/releases/latest) and place it in the same folder as `Bardwidth.exe`. An existing installation on Windows PATH also works. YouTube may require the [Deno runtime](https://docs.deno.com/runtime/getting_started/installation/) that yt-dlp uses.
2. Select **+ YouTube link** and save a video or YouTube Music URL. Choose its genre and energy and enter the BPM if you know it.
3. Choose **YouTube** or **Both** and press Play. Bardwidth prepares the audio with yt-dlp and plays it through the same Rust mixer as personal tracks.

![Bardwidth playback controls while a YouTube track is selected](docs/youtube.png)

The helper runs on demand and buffers up to 24 MiB per track in memory. Allow up to 30 seconds to prepare a track. A track that loads in time can crossfade with the previous song. A slow request can leave a gap. Personal files work offline.

This version supports public videos that yt-dlp can access and decode. Account sign-in, Premium-only content and seeking within online tracks are unavailable. Update yt-dlp if YouTube changes its service. Switching sources puts requests from the disabled source on hold.

Use music you own or have permission to play and mix. Supported local formats include MP3, FLAC, WAV, Ogg Vorbis, M4A and AAC. Playback depends on the codec inside the file.

<details>
<summary>See how to link multiple folders</summary>

![The Folders tab with three music folders, Rescan and Unlink](docs/folders.png)

Linked folders include subfolders. Bardwidth checks them on startup when personal music is enabled. Use **Rescan** after adding or retagging songs. **Unlink** removes that folder from Bardwidth and leaves the files on disk.

</details>

## Choose what happens when you Alt+Tab

**Any fullscreen app** follows the focused app when it fills a monitor, including borderless games. **Selected games** lets you select several `.exe` files at once or enter names separated by commas. It matches executable names in both fullscreen and windowed mode. **Any active window** also follows ordinary desktop apps.

![Game settings with multiple selected executables and the three Alt+Tab options](docs/games.png)

Once you leave a matching game for an app outside your selection, Bardwidth uses your Alt+Tab setting.

| Setting | What you hear |
| --- | --- |
| **Fade and pause** | The music fades out over 0.65 seconds and pauses in place. Returning fades it back in. A manual pause stays paused. |
| **Keep playing** | The music continues at the last game energy. This is the default. |
| **Follow new app** | Motion in the new window guides the next transition. The new song fades in when the change lasts long enough. |

Switching between two matching apps keeps game sync active. Selecting **Calm**, **Steady** or **Intense** sets a fixed energy and turns off Auto.

## Build your queue

![Queue with cover thumbnails, artist, album, energy, BPM, genre and request priority](docs/queue.png)

- **Play next** reserves the next slot, even when a song has a different energy. Your newest Play next request goes first.
- **When it fits** waits for matching energy. After three other selections, the request takes priority over automatic picks. Play next still comes first.
- **Queue** lets you change a request's priority or remove it. The highlighted row is the next pick.
- **More → Edit song details** lets you correct the genre, BPM and energy in Bardwidth. Your original file stays unchanged.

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

Bardwidth compares 64 × 36 grayscale samples from the center of the focused window up to four times per second. Frames stay in memory. It estimates motion, so camera pans and cutscenes can affect energy too. If a game blocks capture, try borderless mode. Bardwidth loads art for visible tracks and caches up to 96 small thumbnails in memory. For YouTube links, it requests the image for the saved video ID from `i.ytimg.com`. The YouTube label stays visible if the image is unavailable. Personal files are read locally.

The default local crossfade is 4 seconds, adjustable from 0.5 to 12 seconds. A sustained jump to Intense can trigger a 0.75-second fade. Short songs can shorten the overlap. Fades follow elapsed time without beat matching.

Settings, queue and library entries are stored in `%LOCALAPPDATA%\Bardwidth\library.json`. A second instance has read-only access to saved settings.

## Build from source

Use stable Rust on Windows x64 with the Visual Studio C++ build tools and the Windows SDK.

```powershell
cargo test --locked
cargo build --release --locked
```

The executable is at `target\release\bardwidth.exe`.
