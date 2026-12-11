# Bardwidth

**A Windows music player that follows the pace of your game.** I built Bardwidth in Rust to keep the player light enough to leave running while I play. It chooses songs from your own music, blends them together, and gives you control over what comes next.

![Bardwidth library, queue controls and game motion](docs/player.png)

*Player preview with example track details and simulated activity.*

## Start playing

1. Extract the Windows x64 package and open **Bardwidth.exe**.
2. Select **Add music** or drop a folder onto the window. Choose music you own or have permission to play and mix. Supported files include MP3, FLAC, WAV, Ogg Vorbis, M4A and AAC. Codec support varies by file.
3. Turn on **Auto** in Game sync. Enter the game's executable name, such as `Game.exe`, and select **Set**. Leave it blank to follow any active window.
4. Press the large play button. Minimize Bardwidth and return to your game. Use windowed or borderless mode if a fullscreen game returns a blank image.

## Choose the next song

| Control | What happens |
| --- | --- |
| **Play next** | Reserves the next slot. Your newest Play next request goes first. |
| **When it fits** | Waits for matching energy. After three other selections the request takes priority over automatic picks. Play next still wins. |
| **Queue** | Review pending requests, move them between modes or remove them. |
| **Dislike** | Removes a song from playback, the queue and the visible library. Restore it in Filters. |
| **Filters** | Enter comma-separated genres. Matches ignore case and apply to any exact genre tag on the song. |
| **More > Edit genre and energy** | Fix missing tags or choose Calm, Steady or Intense. Changes stay in Bardwidth. |

The player uses tempo tags first, then genre, then Steady as a fallback. Untagged genres need a label before a genre filter can match. The same artist and title count as one song for dislikes, including matching links. Different recordings with identical tags can share a dislike. For files without complete tags, Bardwidth uses a fingerprint of the file.

## Transitions and game activity

Local tracks overlap with an equal-power fade. The default is 4 seconds, adjustable from 0.5 to 12 seconds. A sustained jump to Intense can trigger a 0.75-second transition when a matching track is available. A requested track keeps its slot through ordinary activity changes. Fades follow elapsed time, without beat or phrase analysis.

Auto samples the center of the active window at up to four times a second. It compares 64 × 36 grayscale samples in memory and smooths changes over time. Camera pans and cutscenes can raise intensity. The player estimates movement and cannot identify specific game events. Select a fixed energy to turn Auto off.

The audio and sensing worker continues when the window is minimized. Bardwidth saves its library, settings and queue in `%LOCALAPPDATA%\Bardwidth\library.json`. It keeps the original audio files in place. A second open instance has read-only access to saved settings.

## YouTube Music links

Select **YouTube Music link**, paste a song URL and enter a title, artist, genre and energy. Add the link to either queue. When it comes up, select **Open YouTube Music** to listen on the official site. Stop the browser audio and press **Next** in Bardwidth to continue. The browser controls playback for these links. Local tracks support automatic crossfades.

## Build from source

Use the current stable Rust toolchain on Windows x64 with the Visual Studio C++ build tools and Windows SDK.

```powershell
cargo test --locked
cargo build --release --locked
```

The executable is at `target\release\bardwidth.exe`. The Windows build workflow also creates a portable ZIP in the run's **Artifacts** section.

**Bardwidth v0.1.0**

Haytam Elbouhmidi, Mechanical Engineer
