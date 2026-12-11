# Bardwidth

**[Download Bardwidth for Windows x64](https://github.com/HaytamElbouhmidi/Bardwidth/releases/latest/download/Bardwidth-Windows-x64.zip)** · [Release notes](https://github.com/HaytamElbouhmidi/Bardwidth/releases/latest) · v0.4.0

Bardwidth is a Rust music player that follows the pace of your game. A quiet stretch of exploration can bring in a slower song. When the action picks up, Bardwidth can crossfade to something faster.

![Bardwidth with the personal library, source selector, game activity and player controls](docs/player.png)

*These screenshots show the app with sample tags, example local covers, YouTube video thumbnails and simulated activity.*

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


## Match music to the game

Open **Profiles**, choose a game executable, and set its **Game genre**. Auto recognizes common native executables such as League of Legends, CS2, Fortnite, Forza and several Sonic games. You can choose a genre and edit the music for each situation in any game that Bardwidth can capture. Use **Window title contains** when multiple games run through the same executable. For example, give a Pokémon game and a Sonic game their own title fragments in one emulator.

| Game | Profile | Cues to teach |
| --- | --- | --- |
| Racing | Racing | Final lap, a close finish or a results screen |
| Pokémon and similar games | Turn-based | The battle menu, a boss encounter or victory |
| Sonic and other platformers | Platformer | A boss health bar or a stage clear screen |
| CS2 and Fortnite | Shooter | Visible low health, an objective warning or the round result |
| League of Legends | MOBA | A visible objective-defense cue or low-health HUD |
| Other games | Auto or your closest genre | Boss fights, stealth, exploration, combat or recovery |

Each situation has its own energy and musical mood. A boss fight defaults to **Intense / Epic**. Low health and objective defense default to **Intense / Tense**. A recognized cue takes priority over motion. Racing, platformers and turn-based games keep a **Steady** baseline on motion alone. The game panel reports the situation and whether it came from a trained cue, player health or an estimate.

![Game profile and editable situation energy and mood assignments](docs/profiles.png)

### Teach a visual cue

1. Take a few PNG or JPEG screenshots of the whole game window. Capture the situation and ordinary gameplay at the same HUD scale and aspect ratio.
2. In **Profiles → Teach visual cues**, choose the situation and select a screen region around a repeatable cue. For a boss fight, start with the area containing the boss health bar.
3. Import the situation screenshots. Choose **Normal view** and import examples of the same region without the cue.
4. Leave Game sync on and watch the game panel. If the wrong situation appears, narrow the region and add more normal examples.

![Teach visual cues with a selected HUD region and saved training examples](docs/teach.png)

Bardwidth compares compact screen features with your examples and rejects unfamiliar or ambiguous frames. It learns a specific visual pattern for a profile. For a tower under attack, teach a cue that is visible during the attack. A screenshot labeled **Objective under attack** cannot provide information about a tower outside the visible game state.

### Optional League health signal

In the League profile, turn on **Use League health for music** to read your own health during a match from Riot's local Live Client Data API. Low health takes effect at 30% and clears above 42%. If the client feed is unavailable, Bardwidth can still use a trained HUD cue. The API sample events report turret destruction. Ongoing attacks use visual cues.

Bardwidth is an independent project with no Riot Games endorsement. [Riot's Live Client Data documentation](https://developer.riotgames.com/docs/lol#live-client-data-api)

## Choose what happens when you Alt+Tab

**Any fullscreen app** follows the focused app when it fills a monitor, including borderless games. **Selected games** lets you select several `.exe` files at once or enter names separated by commas. It matches executable names in both fullscreen and windowed mode. **Any active window** also follows ordinary desktop apps.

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

Bardwidth samples center motion at 64 × 36 up to four times per second. A profile with trained cues also uses a 192 × 108 view of the game window. Inference runs locally. Bardwidth saves only compact descriptors from the screenshots you select. If a game blocks screen capture, try borderless mode. Bardwidth loads art for visible tracks and caches up to 96 small thumbnails in memory. For YouTube links, it requests the image for the saved video ID from `i.ytimg.com`. The YouTube label stays visible if the image is unavailable. Personal files are read locally.

The default local crossfade is 4 seconds, adjustable from 0.5 to 12 seconds. A sustained jump to Intense can trigger a 0.75-second fade. Short songs can shorten the overlap. Fades follow elapsed time without beat matching.

Settings, queue and library entries are stored in `%LOCALAPPDATA%\Bardwidth\library.json`. A second instance has read-only access to saved settings.

## Build from source

Use stable Rust on Windows x64 with the Visual Studio C++ build tools and the Windows SDK.

```powershell
cargo test --locked
cargo build --release --locked
```

The executable is at `target\release\bardwidth.exe`.
