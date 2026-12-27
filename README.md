# <img src="https://raw.githubusercontent.com/HaytamElbouhmidi/Bardwidth/main/assets/branding/bardwidth-128.png" width="36" height="36" alt=""> Bardwidth

Bardwidth is a desktop music player for Windows and Linux that follows the pace of your game. It can pick a quiet track while you explore, then crossfade to something faster when a fight starts. You decide how long each song plays before the music can change.

[![Get Bardwidth from Microsoft](https://get.microsoft.com/images/en-us%20dark.svg)](https://apps.microsoft.com/detail/9N2RZRHL8C8H)

**[Windows ZIP on GitHub](https://github.com/HaytamElbouhmidi/Bardwidth/releases/latest/download/Bardwidth-Windows-x64-full.zip)** · **[Linux setup](#linux-setup)** · [Latest release](https://github.com/HaytamElbouhmidi/Bardwidth/releases/latest) · [What's new in 2.0.3.0](docs/release-v2.0.3.md)

![The current track, game activity, music energy and next three songs in the dark player](docs/now-playing-dark-v1.0.0.png)

Select **Play music** to start, or **Add music** to bring in local files or a YouTube playlist. Choose **Match the game** to let Bardwidth follow the action. You can also set the energy yourself or play a playlist in your own order.

[First launch](docs/welcome-v1.0.0.png) · [Adding local music](docs/local-start-v1.0.0.png) · [Compact player](docs/now-playing-compact-v1.0.0.png) · [Light mode](docs/now-playing-light-v1.0.0.png)

*The Updates and Credits previews show 2.0.2.0. Other screenshots and recordings show 1.0.0. All use sample data on Linux.*

| Find what you need | Jump to |
| --- | --- |
| Install and update | [Windows](#windows-setup) · [Linux](#linux-setup) · [Verify downloads](#verify-downloads) |
| Listen | [First steps](#start-playing) · [Keyboard controls](#control-music-from-the-keyboard) · [Music sources](#choose-your-music) · [Queue](#build-your-queue) |
| Customize | [Music filters](#choose-which-music-plays) · [Game sync](#game-sync) · [Appearance](#appearance) |
| Get help | [Backups and diagnostics](#backups-and-diagnostics) · [Report a bug](#report-a-bug) · [Privacy](#privacy-and-playback) |
| Explore the project | [Build from source](#build-from-source) · [Testing](#what-has-been-verified) · [Credits](#credits) |

## Windows setup

Check **Settings → Updates** for your installed version. Starting with **2.0.2.0**, the app, GitHub release title, Microsoft Store and Linux packages use the same number. Store updates appear after Microsoft approves them.

**Microsoft Store.** [Install Bardwidth from the Microsoft Store](https://apps.microsoft.com/detail/9N2RZRHL8C8H) to let Windows manage installation and updates. To check for a new version, open the Microsoft Store and go to **Downloads**. Bardwidth's portable updater stays off for this copy.

**Portable ZIP.** Download the [Windows x64 ZIP from GitHub](https://github.com/HaytamElbouhmidi/Bardwidth/releases/latest/download/Bardwidth-Windows-x64-full.zip), [verify the download](#verify-downloads), then select **Extract All** and open **Bardwidth.exe**. Choose a folder you can write to, such as a Bardwidth folder in Documents. Keep the extracted files together and leave the executable named **Bardwidth.exe**. The full ZIP includes the YouTube playback helpers and on-device recognition models. You do not need to install Node.js, yt-dlp or Python yourself.

The portable executable is unsigned while SignPath reviews Bardwidth's application. Windows may show an unknown publisher or SmartScreen warning for the GitHub download.

If you have v0.8.1 or earlier, close that copy and download the ZIP once to get the updater. Your music folders, ratings, queue and profiles are stored separately.

### Update on Windows

For the **portable ZIP** installation, follow these steps.

1. Open **Settings → Updates** and select **Check for updates**. Older versions label this area **App updates**.
2. If a newer version is available, select **Update and restart** when you are ready to stop playback. Bardwidth downloads the Windows ZIP, verifies its SHA-256 checksum and bundled components, replaces the app files and reopens.

Updates initiated from v0.16 keep a durable recovery record and retain the old files until the replacement has rendered its window. If startup fails, the recovery worker rolls back. After an interrupted file replacement, the retained **Bardwidth-recovery.exe** can complete recovery. An older updater cannot retroactively gain this protection while it installs v0.16.

Existing v0.13 installations receive a compatible update ZIP through the same controls. That first update can still obtain its verified music helpers when needed. New installations and updates started from v0.14 use the full bundle. Your saved library and settings remain separate from the application files.

**Automatic checks are off by default.** Enable **Check automatically when Bardwidth starts** to check once at launch. You still choose when to download and install. Turn it off to return to manual checks.

![Bardwidth 2.0.2.0 in Settings → Updates with automatic checks turned off](docs/settings-updates-v2.0.2.0.png)

*This native Linux capture shows the shared manual update controls. Package-managed installations show their platform update instructions.*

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

This explicitly switches your account's **Bardwidth** menu entry to the verified portable copy. It preserves the installed system package, repository configuration, trusted key, music files, saved library and preferences. Later updates use **Settings → Updates**, with automatic checks still off by default. Running `/usr/bin/bardwidth` continues to open the system package. Use the application menu or `~/.local/opt/Bardwidth/Bardwidth` to open the portable copy.

The migration recognizes the original package layout and refuses customized or colliding launchers. A supported portable copy already installed in `~/.local/opt/Bardwidth` can be reused when its files, permissions, model hashes and generated launcher pass validation. The installer leaves its application files in place.

To restore the system package's menu entry:

```bash
python3 bardwidth-install-portable.py --restore-package-launcher
```

The portable launcher moves to an inactive `.portable-backup` file. Its application folder and your saved data remain in place. Run `--migrate-package` again to return the menu entry to the portable copy. Restoring a launcher does not roll back saved data. Customized installations can use the manual portable path above and maintain their own launcher.

### Update on Linux

Portable installations from v0.18.0 can update through the app:

1. Open **Settings → Updates** and select **Check for updates**. Older versions label this area **App updates**.
2. When a newer release is available, select **Update and restart**. Bardwidth checks the release checksum and archive contents before replacing its application files and reopening.

**Automatic checks are off by default.** Enable **Check automatically when Bardwidth starts** to check once at launch. Downloading and installing still requires **Update and restart**. The updater runs with your normal account and does not ask for administrator access.

The portable updater keeps the previous application files until the replacement renders its window. Startup failure triggers recovery to the previous build. If an interrupted update prevents the app from reopening, run `./bardwidth-recovery` from the portable folder when that recovery file is present. Your saved library, music files and preferences remain separate from the application update.

For a manual update, close Bardwidth, extract the current portable archive into a new empty folder you own, and open **Bardwidth** from that folder. The new copy reuses your saved library and preferences. If you created a desktop launcher for the old copy, point it to the new folder's **Bardwidth** file.

If you have v0.17.1 or earlier, use that manual update once to get the native update controls. Copies installed through a Linux package manager, and copies in managed system locations, use the distribution's software updater instead of replacing files inside the application.

**New Linux package installations** can use the [signed v2 APT, DNF and pacman feeds](https://github.com/HaytamElbouhmidi/Bardwidth/blob/main/docs/linux-v2.md). The original feed remains frozen at 0.9.0. Its clients retain their trusted key. Use the portable migration above for those installations.

### Screen recognition on Linux

**X11** can follow active game windows directly. **Native Wayland** uses your desktop's screen-sharing picker. Open **Game sync → More options → Screen sharing on Wayland**, select **Choose window or screen**, then pick the game or display in your desktop dialog. The selected source stays active until you choose **Stop sharing**, including while you switch apps.

**Use the last one again** requests the last saved source. Turn on **Share it again when I press Play** if you want Bardwidth to request it when playback starts. Your desktop controls permission and may ask you to choose again. A compatible desktop portal and PipeWire service must be available. The selected source is analyzed locally. Native Wayland sharing does not provide the same foreground-window identity and Alt+Tab behavior as X11, and Bardwidth cannot tell which program's sound belongs to a shared window.

Games running through Xwayland also use this explicit sharing path on a Wayland desktop. Xwayland cannot reliably establish whether a native Wayland window covers the game. Its known window identity can still provide a provisional activity estimate. Bardwidth does not treat that estimate as a fresh captured frame.

Playback, playlists and the player window work in both desktop sessions. If no picture is available, choose **Relaxed**, **Upbeat** or **High energy** under **Music energy** and keep using the player.

## Start playing

Open your game, then press **Play** in Bardwidth. A new session starts with a fresh selection for the current game or app. Your listening history survives closing the app, so reopening it does not reset the rotation. To continue exactly where you left off, choose **Resume last song** on **Now playing** or under **Queue → Queue options**. A song that was almost over starts again. Pausing and pressing Play again during the same session resumes the current song.

During automatic queue startup, a missing or unreadable local file can trigger a limited retry with another eligible song. If an explicitly resumed song cannot open, playback returns to selection for the current context. A failed direct song selection keeps the file's playback error visible. Switching to a local song cancels an earlier online start that is still being prepared.

Bardwidth notices the game by itself and starts with music that fits it. You do not need to teach it anything before pressing Play. When a game has only just started, the music begins in the middle and follows as soon as the game gets quieter or busier. **Now playing** shows what Bardwidth notices, and the reason for each song appears below its title.

With **YouTube** or **Local + YouTube** selected, Bardwidth can find music on YouTube itself. You do not need to paste a song link or build a playlist to get started. Your selected sources, likes-only setting, dislikes and category filters still apply. In **Local music** mode, add local music with **Add music** or link folders first.

**Auto queue is on by default.** Bardwidth keeps upcoming music ready after playback starts. Open **Queue** or **Settings → Audio & playback** to choose **Follow game & screen**, choose **Related music**, or turn Auto queue off. Your own **Play next** requests take priority. See [automatic queue](#automatic-queue) for the controls.

Every game is followed by default. No list is needed. Open **Game sync → Installed games** to see the games of your launchers and remove one that should never change your music.

Open **Settings → Audio & playback → Audio output** to choose an available audio output. Bardwidth remembers your choice. **System default** uses the output configured in your operating system. Use **Refresh devices** after connecting a headset, speakers, or DAC. On Linux, some devices managed by PipeWire or PulseAudio appear only in the desktop sound settings. Choose **System default** to use that route.

If that output disappears, playback waits with its position preserved. Switching to another system output is off by default. Enable **Switch to System default if the output disconnects** under **Advanced playback** if you want that behavior. A manually selected new output takes effect immediately. Output failures keep a prepared song available instead of marking the song as broken.

![Audio output, volume and crossfade controls in Settings](docs/settings-audio-v1.0.0.png)

### Music during other activity

Open **Settings → Audio & playback → During calls & other audio** to choose **Keep playing**, **Lower music** or **Pause music** for dialogue, cinematics and calls, and separately for other applications playing audio. Lowering defaults to 25 percent of your normal music volume. Your volume slider stays where you set it, and the music returns smoothly when the interruption ends.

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

Other-app audio handling needs **Match the game**. A fixed music energy stops following games, so Bardwidth leaves other-audio attribution unavailable in that mode. Calls, session locking and device recovery continue to use their separate system signals.

The optional idle timeout also observes supported controllers through XInput on Windows and readable joystick devices on Linux. Settings reports controller availability. This does not cover every controller API or desktop. Leave idle pause off when watching without input. A motionless image alone never means the user is away.

Calls and unrelated media are evaluated together. The strongest active response applies, so keeping music during a call does not override a separate Pause choice for a video. **Watch other audio on** defaults to Bardwidth's playback output. Choose **All audio outputs** if you want activity on another virtual or physical route to affect music. A missing selected route stays unavailable. Known game audio includes guarded child processes in the game's specific installation directory, while browsers, launchers and unrelated sibling processes remain separate.

**Keep track volumes more consistent** is optional and starts off. It applies a measured static gain, without rewriting your files or continuously compressing the music. Analysis is bounded and runs outside playback. Incomplete analysis can reduce a loud track but cannot boost unseen audio. This is RMS and sample-peak matching, not a broadcast loudness or true-peak guarantee.

## Find your way around

| Screen | Use it for |
| --- | --- |
| **Search** | Find a song in your library or on YouTube, or paste the link of a YouTube song or playlist |
| **Now playing** | See the current song, where it comes from, the live sound display, what your game is doing and the next songs |
| **Library** | Browse, sort and filter songs, link music folders and choose what can play |
| **Playlists** | Paste a YouTube playlist, check its songs, arrange them, and play nothing else or add them to the queue |
| **Queue** | Choose what plays next, manage suggestions and see recently played songs |
| **Game sync** | See what Bardwidth notices in your game, choose the music energy, how long songs play and which games count, and set rules for one game |
| **Settings** | Change appearance and audio, manage backups and updates, or view diagnostics and artist credits |

The search field and **Add music** are available on every screen. **Music source** in the left navigation switches between local music, YouTube and both. **Song language** below it chooses the languages that automatic picks can use. Rest the pointer on a choice to see what it does. The player stays at the bottom while you browse.

### Control music from the keyboard

Media keys on a keyboard or headset work while your game has the focus. On Windows, songs appear in the system media overlay. On Linux, they appear in the desktop's media controls through MPRIS.

These shortcuts work in the Bardwidth window. Press **F1** to see them in the app.

| Keys | Action |
| --- | --- |
| Space | Play or pause |
| Ctrl + Right, Ctrl + Left | Next song, previous song |
| Ctrl + Up, Ctrl + Down | Change the volume |
| M | Mute or unmute |
| L | Like the current song |
| Ctrl + F | Search |
| Ctrl + 1 to 6 | Open a page |

**Previous** restarts a song that has played for more than four seconds. Press it again to go back. **Next** then returns through the songs you skipped back over, unless you have a new request waiting.

## Choose your music

| Source | What plays |
| --- | --- |
| **Local music** | Choose from your local files, with automatic queuing when enabled. Music works offline. |
| **YouTube** | Find music automatically or play saved YouTube links. Use the search field for a song and **Playlists** for a whole playlist when you want a specific choice. |
| **Local + YouTube** | Use local tracks, saved links and automatically discovered YouTube music in one player. |

### Play YouTube audio in Bardwidth

1. Choose **YouTube** or **Local + YouTube** and press **Play**. Bardwidth can find a starting song using recognized game, app and HUD cues. To choose a particular song instead, type its name or paste its link in the search field and press **Enter**.
2. The full Windows download uses its bundled, verified playback components. Linux, source builds and the compatibility Windows ZIP can obtain the required components automatically. Keep the app open if it shows **Preparing YouTube**.
3. Leave **Auto queue** enabled to keep music coming. You can switch between music related to the current song and music selected for the screen context.

![Search results with the source, language and version of each sample upload](docs/search-v1.0.0.png)

Every result shows what Bardwidth knows about it, such as the anime it comes from, its language, or that it is a cover or a fan edit. **Play** starts it, the list button plays it next, and the plus button saves it to your library. Songs you only play are temporary. Bardwidth contacts YouTube for a search when you press **Enter**, never while you type. A result outside your music filters says which filter leaves it out.

**Add music → YouTube song** still lets you save a link with your own title, genre, tempo, energy and mood. It can read the title and artist for you.

The Windows full download loads verified helpers from the `runtime` folder beside the app. The fallback download location is `%LOCALAPPDATA%\Bardwidth\runtime`. Linux uses `$XDG_DATA_HOME/Bardwidth/runtime` or `~/.local/share/Bardwidth/runtime`. These components run when Bardwidth searches for or prepares YouTube audio.

Bardwidth buffers a supported online track before playback, which enables seeking with the progress slider. While playing, it prepares up to two upcoming online tracks when eligible queue items are available. Ready buffers reduce the wait when you skip. The last six songs from YouTube stay in memory, up to 48 MiB, so none of them is downloaded again when a moment in your game comes back. Slow requests, unavailable tracks or service changes can still leave a gap. Personal files work offline.

This version supports public audio that yt-dlp can access and Bardwidth can decode. Premium-only playback is unavailable. Automatic discovery avoids obvious long compilations and mixes. Very long or unsupported audio can exceed the playback size limit. A failed request keeps its error visible. Temporary connection failures retry with bounded backoff. Rate limits pause new online requests, while already-buffered songs remain usable. Stop cancels the pending start, and Pause holds it. **Settings → Backup & diagnostics → Retry playback now** retries a connection failure without bypassing a service rate limit. Update Bardwidth if YouTube changes its service. Switching sources puts requests from the disabled source on hold.

Discovery asks YouTube for full songs first and for shorter themes in every third search, so long compilations do not fill the results. Automatic picks have a 15-minute limit. Direct playback still has a 24 MiB audio limit and a 30-second preparation budget after component setup. Manually chosen songs are not rejected solely for exceeding the automatic selection duration.

Use music you own or have permission to play and mix. Supported local formats include MP3, FLAC, WAV, Ogg Vorbis, M4A and AAC. Playback depends on the codec inside the file.

<details>
<summary>See how to link multiple folders</summary>

![Three sample music folders within Library, with Rescan and Unlink controls](docs/library-folders-v1.0.0.png)

Linked folders include subfolders. Bardwidth checks them on startup when personal music is enabled. Use **Rescan** after adding or retagging songs. **Unlink** removes that folder from Bardwidth and leaves the files on disk.

</details>


### Play your own YouTube playlist

1. Copy the link of a public or unlisted playlist on YouTube or YouTube Music.
2. Open **Playlists**, paste the link and select **Load playlist**. The search field at the top takes playlist links as well.
3. Every song arrives with a check mark. Uncheck what you do not want.

Loading a playlist only saves it. Your music goes on as before until you choose what to do with it:

| Choice | What happens |
| --- | --- |
| **Play only this playlist** | Nothing but the checked songs plays, also after a restart, until you select **Play other music again**. Songs you pick or queue yourself still play. |
| **Add to queue** | The checked songs join your queue. Your other music goes on between or after them. |

You also choose who arranges the songs:

| Order | While only the playlist plays | From the queue |
| --- | --- | --- |
| **Match the game** | Bardwidth plays the song of the playlist that fits what is happening in your game. | Each song waits until it fits your game. When none of them does, one plays after three other songs. |
| **My order** | The songs play from top to bottom and then start over. Nothing in your game changes the song. | The songs play next, one after the other. |

![A pasted playlist loads, one song loses its check mark, another one is dragged to the top, and then only the playlist plays](https://raw.githubusercontent.com/HaytamElbouhmidi/Bardwidth/3a6740ebd5181eac69e05780539eceab36cac9cc/docs/playlist-v1.0.0.gif)

*This recording uses actual clicks in the native app. The songs and the loading time are sample data.*

In **My order**, drag a song by its handle to move it. A right-click on a song offers **Move to the top**, **Move up**, **Move down** and **Move to the end**. **More → Back to the order on YouTube** undoes your own arrangement.

![A sample playlist in its own order with one song left out](docs/playlist-order-v1.0.0.png)

While only a playlist plays, **Now playing**, **Queue** and **Game sync** say so and offer the way back to your other music.

![Now playing while nothing but one playlist plays](docs/playlist-only-v1.0.0.png)

<details>
<summary>How Bardwidth finds the song that fits</summary>

YouTube does not say whether a song is relaxed or powerful. While a playlist that matches the game plays alone or waits in the queue, Bardwidth loads its songs one after the other in the background, a few per minute, and listens to each one once. The result is saved. Until then Bardwidth guesses from the title. The playlist shows how many songs it has not heard yet.

The [minimum play time](#choose-how-long-every-song-plays) counts for playlists as well. With only a few songs in a playlist, the same song comes back sooner than usual.

</details>

<details>
<summary>What a playlist leaves out, and its limits</summary>

- Your music filters still count. When songs lie outside your categories, languages or **Liked only**, the playlist says how many and offers **Play them anyway**. That applies to this playlist and leaves your filters alone.
- Disliked songs, blocked channels, blocked genres, a disabled music source and streaming-safe music are never bypassed.
- Private playlists, **Watch later**, liked videos and the mixes that YouTube makes for each person cannot be loaded.
- Bardwidth reads up to 1,000 entries. Private, deleted and live videos are skipped, and the message after loading says how many.

</details>

**Update** loads the playlist from YouTube again. Your check marks and your order stay, and new songs join at the end of an order you arranged yourself. **Remove** takes the playlist off the list and leaves its songs in your library. **More** also likes or dislikes all checked songs together.

![A loaded sample playlist with a check mark for every song](docs/playlists-v1.0.0.png)

## Build your queue

### Automatic queue

**Auto queue** starts enabled. After you press Play, Bardwidth keeps choosing upcoming tracks so you can continue playing without adding each song yourself. Open **Queue** or **Settings → Audio & playback** to change its behavior.

| Setting | What happens |
| --- | --- |
| **Follow game & screen** | Choose upcoming music using the game genre and the latest recognized situation. This is the default. |
| **Related music** | Choose upcoming music using the current song's available artist, genre, mood and energy details. |
| **Auto queue off** | Finish the current track and your manual requests, then stop. You can still press Play to choose starting music. |

While [only a playlist plays](#play-your-own-youtube-playlist), upcoming songs come from that playlist, whatever this setting says.

The **Suggestions** list is a flexible shortlist. A new scene can reorder it, bring in another eligible song, or trigger a crossfade once the current song had its time. **Now playing → Up next** shows the present choice and whether it is a request or an automatic suggestion. Use **Play next** to make a suggestion an explicit request, or its thumbs-down button to exclude it. Your manual requests appear above the automatic list. Changing the automatic queue mode does not remove them.

Automatic choices skip the current recording and active queued copies. A saved history of up to **1,024 recordings** tracks play order across sessions without a four-hour reset. Selection considers suitable songs at the same or adjacent energy and treats an exact mood tag as a preference. Unheard and older suitable recordings take priority over repeatedly replaying a tiny exact-mood category. Automatic changes during a song also exclude the **last 12 recordings across all moods**. If no fresh improvement is ready, the current song continues. At a natural song ending, a small suitable pool can revisit its oldest song while retaining your filters. Suggested songs do not count as listened to.

Playback matching ignores common upload labels such as Official Audio when the artist and song can be identified. It keeps distinct performances, remixes and unrelated generic soundtrack titles separate. Buffered tracks and prepared local files also receive a bounded local audio fingerprint. A sufficiently long, close match can identify the same recording under misleading titles. Silence, short samples and weak matches do not establish a duplicate. A ready buffer is rechecked against history and the current scene before automatic playback. Explicit song choices remain available. Fingerprints are compact local summaries, with no audio submitted to an identification service. This improves duplicate detection but does not establish universal matching across altered recordings.

Music discovery considers playback history and active requests before selecting its search results. It can look for more music when fewer than three fresh suitable choices remain, even if an older favorite still matches the scene. Searches use a bounded retry budget and a background throttle. Your categories, likes and permission filters still apply. You can explicitly play or queue a recent song again, and **Resume last song** remains available. If no other recording fits the active restrictions, Bardwidth identifies that limitation instead of claiming your filters are invalid or looping the current recording immediately.

**Queue options → Vary artists and soundtracks** is enabled by default. It prefers different known artists and albums among fitting songs. This is a ranking preference, so it does not exclude the last usable song or override an explicit request. If automatic playback has no next choice, Bardwidth may offer **Replay least recent song**. This deliberate repeat preserves likes, dislikes, sources and streaming permissions. It does not erase the repeat history.

Both modes respect the selected source, music categories, **Liked only**, dislikes and blocked genres. Local music uses your local library. YouTube and Local + YouTube can discover more songs online. Turning Auto queue off clears its generated selections and keeps your manual queue.

**Clear queue** removes every upcoming request and generated selection, then turns Auto queue off so it does not immediately fill again. The current song keeps playing. Turn Auto queue back on when you want continuous music again.

### Add your own requests

In **Library → Songs**, use **Play next** or **More → Queue when it fits**.

![The dedicated Queue screen in Dark mode with manual requests and adaptive suggestions](docs/queue-dark-v1.0.0.png)

- **Play next** reserves the next slot, even when a song has a different energy. Your newest Play next request goes first.
- **When it fits** waits until the energy of the song fits your game. When no such moment comes, it plays after three other songs. Of several waiting songs, the one that comes closest to the moment plays first. Play next still comes before all of them.
- **Queue** lets you play a request now, change its priority or remove it. The highlighted row is the next pick.
- **Queue → Recently played** lists the songs you heard. Play or queue one again, or search for it when it was only borrowed from a search.
- **More → Edit song details** lets you correct the genre, BPM, energy and mood in Bardwidth. Your original file stays unchanged.

Bardwidth needs to know how energetic a song is. Your own edit counts first, then a recognized mood tag. For every other song it listens: your files are read once in the background, one minute of each, and a YouTube song is measured while it loads. **Library** shows how many files are still waiting. Until then Bardwidth estimates the energy from tempo and genre, and uses **Upbeat** if it has too little information. Everything stays on your computer. BPM comes from file tags or your entry. Unknown values are left out. Personal tracks show the JPEG or PNG cover embedded in the file. YouTube links show the original video thumbnail. If artwork is unavailable, Bardwidth uses a [pixel-art cover matched to the song’s mood](#credits).

<details>
<summary>See the rating buttons and song editor</summary>

![The actual song menu with thumbs up and thumbs down ratings, queue choices and song details](docs/song-menu-v1.0.0.png)

![The native Edit song dialog with genre, tempo and energy controls](docs/song-details-v1.0.0.png)

</details>

## Choose which music plays

Use the thumbs in the player to rate the current song. To rate a song without playing it, use the like and dislike buttons in **Library → Songs**. Ratings stay on this device.

| Control | What it does |
| --- | --- |
| **Thumbs up** | Saves the track to your likes in Bardwidth. Select it again to remove the like. |
| **Thumbs down** | Excludes the track from automatic picks and requests. You can restore it in **Library → Music filters**. |
| **Liked only** | Plays tracks you have liked, using the sources you selected. |
| **Music categories** | Select one or more categories such as video game music, anime, film and TV soundtracks, pop, or rap. A song can match any selected category. |
| **Surprise me** | Considers every category and ranks eligible songs by how well their tempo, genre, mood and theme fit the game. It respects the selected sources, **Liked only**, dislikes and blocked genres. |

When YouTube is enabled, starting playback and the automatic queue can search YouTube for music candidates. Follow game & screen uses situation terms such as *tense stealth music*. Related music uses the available song details to find similar music. Selected categories, dislikes and blocked genres apply to both modes. Local lyrics from audio tags or a same-name `.lrc` file can help match a song’s theme. Bardwidth keeps the lyric text on your PC and uses the available song details when tags are sparse.

Every category search keeps the current mood and energy, including relaxed but tense music, quiet planning and your own rules for a moment. Related searches retain the anchor song and artist when video game or anime filters are selected.

You can select **Video game music** and **Anime music** together. A song may match either selected category. When a search lacks usable metadata, startup can try another selected category and reviewed starter songs while keeping your source, likes-only and exclusion settings. Online discovery retains duration, channel details and a short description so category matching has more evidence than a song title alone. Bardwidth applies your filters while selecting results, preserving eligible songs farther down the results. Reviewed starter choices remain available after an unhelpful search.

The reason for the current song appears below its title on **Now playing**. Hover an upcoming queue entry for its reason. It can identify your own request, a saved session, a relationship to the current track, or the moment in your game. The **Game sync** card shows the game, its activity and the music that brings. **Game sync → More options → Details** lists the exact signals for a question or a problem report.

Without a game, Bardwidth looks at the active program and its window title. Document work, text editing and browsing get relaxed music. Document and text programs keep their label in fullscreen. **Pause**, **Keep playing** and **Match the other window** decide what happens to the music when you leave a game.

![Music categories and the song language choice in Library](docs/library-filters-v1.0.0.png)

### Music that belongs in its category

Each category needs proof. Bardwidth reads the title, the channel and the video's own details, and compares the names with [offline lists](https://github.com/HaytamElbouhmidi/Bardwidth/blob/main/data/reference/SOURCES.md) of 251,189 game, 82,845 anime, 40,490 anime song, 50,181 film and series, and 60,394 artist names. The lists include small and older titles, and they work offline.

| Upload | How it is read |
| --- | --- |
| A known title beside a word such as OST, soundtrack, opening or theme | Music from that game, anime, film or series |
| A known performer with one of their songs | The performer's own categories, such as rock or rap |
| A phonk edit, type beat, AMV or rap about a character | Never game, anime or film music, whatever the picture or tags say |
| A song somebody wrote about a character, a talk about music or a video of a game's ending | Never game, anime or film music |
| A title that only mentions a game or anime | Checked against the video's own category and tags before it plays |

**Now playing** names the source it found, such as the anime or game. Names that are missing from the lists are not treated as mislabeled. They stay out of a category you selected until another detail proves it.

### Song languages

Select **Song language** below **Music source** on any page, or open **Library → Music filters → Song language**.

| Choice | What automatic picks use |
| --- | --- |
| **Any language** | Songs in every language. Searches favor English and the languages of songs you like. This is the default. |
| **Only these** | Songs in the languages you select |
| **All except these** | Every language apart from the ones you select |

Titles often name their language, and the writing system helps too. When a title says nothing, Bardwidth checks the language YouTube reports for the audio while the song loads, before you hear it. A song without a reported language can still play, which keeps instrumentals available. Your files, liked songs and songs you choose yourself are never held back by this setting.

### Versions, words and channels

**Skip these versions** leaves out fan edits and videos that are not music, nightcore, slowed or sped up versions, and covers. These three start enabled. A translation sung by somebody else, such as a Hindi version of an anime opening, counts as a cover unless you asked for its language. You can also skip remixes and live performances. **Block words and channels** keeps a word or an uploader out of automatic picks.

![Skipped versions, blocked words and blocked channels](docs/filters-versions-v1.0.0.png)

### Correct a song in one step

Select **Not right?** on **Now playing** when a song does not belong. You can mark it as the wrong kind of music, stop its language, skip that kind of version, or block its channel. Bardwidth moves on to the next song, and **Undo** appears for a few seconds.

![The Not right? menu on a sample song in an unwanted language](docs/correct-a-song-v1.0.0.png)

### Streaming and game-music filters

Open **Library → Music filters** to use either of these independent controls.

| Control | What it allows |
| --- | --- |
| **Streaming-safe music** | Reviewed official releases with a creator-streaming permission policy and a saved credit. Unreviewed uploads and personal files without that evidence are held while this mode is enabled. |
| **Only video game music from YouTube** | YouTube music identified as game-derived by reviewed origin or available music metadata. Reviewed anime origin takes precedence over a shared game-franchise name. This filter leaves personal music under its other filters. |

Both controls can be enabled together. The current catalog contains 42 reviewed releases. Streaming-safe mode permits 36 GameChops and NCS releases. Both filters together permit 27 game-derived releases. Seven entries are anime-derived, including one reviewed creator-streaming cover and six category-only releases. Anime plus Streaming-safe music is therefore still a small selection. Metadata classification does not grant streaming permission.

**Why songs are excluded** shows counts for source, dislikes, channels, genre, liked-only, category, permission, language, version and word restrictions. Incompatible choices are explained without silently changing them. For example, Anime alone with YouTube game-only requires changing one of those choices. A small eligible collection repeats sooner, but automatic selection rotates through suitable recordings and prefers the least recently played when it needs to revisit one.

The player shows **Stream credit** for an approved track. Use **Copy credit** and include the attribution required by the linked creator policy. These policies cover specified background uses in your own content and have additional conditions. They do not guarantee that a platform or composition rights holder will never make a claim. Check the current [GameChops creator policy](https://gamechops.com/about/) or [NCS terms](https://ncs.io/usage-policy/terms) for the intended use. The bundled source review and exact official links are recorded in the [music policy review](https://github.com/HaytamElbouhmidi/Bardwidth/blob/main/docs/music-policy-0.16.0.md) and [music source catalog](https://github.com/HaytamElbouhmidi/Bardwidth/blob/main/data/music-sources-0.16.0.json).

## Hide songs and genres

Use **thumbs down** to hide a song from the library, playlists, queue and automatic picks. **Undo** appears for a few seconds. To bring it back later, open **Library → Music filters → Disliked songs** and choose **Restore**. Matching artist and title tags can tie together local files and links, including different recordings with the same labels. Files with incomplete tags use a file fingerprint.

Enter comma-separated genres in **Library → Music filters** or choose **More → Block** on a song. Any matching genre tag excludes the song. Capitalization does not matter.

<details>
<summary>See genre exclusions and how to restore songs</summary>

![Library music filters with excluded genres and a restore action for a disliked sample song](docs/filters-exclusions-v1.0.0.png)

</details>

## Game sync

![Game sync with the activity of the game, the music energy and how long every song plays](docs/game-sync-v1.0.0.png)

| Part of the page | What it is for |
| --- | --- |
| **Right now** | The game, how busy it is, the moment Bardwidth noticed and the music that brings. **Hears the game** and **Sees the game** show what the reading is based on. |
| **Music energy** | Let the music follow the game, or keep one kind of music |
| **Every song plays at least** | How long a song stays before Bardwidth may change it by itself |
| **Softer in quiet moments** | Lets a powerful song step back when a fight is over, instead of cutting it off |
| **Games to follow** | Every game, only games you pick, or whatever you use |
| **When I switch to another window** | Pause, keep playing, or match the other window |
| **Installed games** | Games found in your launchers, with a way to remove one |
| **More options** | A fixed screen or window, Wayland screen sharing and exact details. Most people never need these. |
| **Rules for each game** | Different music for one game, moment by moment |

Every choice explains itself. Rest the pointer on it, or reach it with the keyboard. The small **i** beside a heading explains the whole setting.

![An explanation opens while the pointer rests on a choice](docs/game-sync-explained-v1.0.0.png)

### Choose the music energy

| Choice | What plays |
| --- | --- |
| **Match the game** | The music follows what happens in your game. Quiet moments get relaxed songs and fights get high energy. This is the default. |
| **Relaxed** | Soft and slow songs all the time |
| **Upbeat** | Songs with a steady beat all the time |
| **High energy** | Fast and powerful songs all the time |

The same control is on **Now playing**. Earlier versions called these choices Auto, Calm, Steady and Intense.

### Choose how long every song plays

![The four choices for how long a song plays at least, with the explanation of softer music in quiet moments](docs/song-changes-v1.0.0.png)

| Choice | What happens |
| --- | --- |
| **30 seconds** | The music follows your game closely |
| **1 minute** | A balance between staying with a song and following your game. This is the default. |
| **2 minutes** | Songs change less often. A short fight rarely changes the song. |
| **The whole song** | Every song plays to its end. Only the next song is chosen to fit your game. |

Bardwidth never changes a song by itself before this time is over, whatever happens in your game. Only the time you really heard counts, so a pause does not use it up. **Next**, a song you pick and your other choices always work at once.

After that time, a change still has to be worth it:

- A song whose energy fits stays, even when another one has a slightly better mood.
- A fight that lasts about three to five seconds brings strong music. In a calmer moment, a song that is only one step off stays twice as long.
- After a fight, a strong song waits at least 45 seconds for the next one. In a game whose fights come back after a short walk, it waits longer, up to two minutes.
- A song with less than 25 seconds left plays to its end, and the next one fits the moment.
- A song that starts by itself in the middle of a fight skips a long quiet introduction. A song you pick always starts at its beginning.
- Jingles under 45 seconds play by themselves only when nothing longer fits.

**Softer in quiet moments** lets the music follow your game without changing the song. When a fight is over, a powerful song gets a little softer and less bright over three seconds and goes on. It opens up again within a second when the next fight begins. A song you picked yourself keeps its full sound.

In an hour with each of three [recorded games](https://github.com/HaytamElbouhmidi/Bardwidth/blob/main/tests/action/README.md), v0.23.0 replaced a song before its end 49, 84 and 80 times. v0.24.0 does so 4, 6 and 15 times, and more of the fight time gets strong music.

### Choose which games count

| Choice | What Bardwidth follows |
| --- | --- |
| **Every game** | Each game you start, new or old, in a window or fullscreen. Browsers and office programs do not count. This is the default. |
| **Only games I pick** | Your installed games and the programs you add. All others are ignored. |
| **Whatever I use** | The window in front, even when it is not a game |

If you chose **Fullscreen** in an earlier version, it stays as **Only fullscreen** until you pick another choice.

A game does not have to come from a launcher. Bardwidth recognizes it by one of these signs:

- Steam, Epic Games, GOG, Riot, Battle.net, Minecraft launchers and others list it.
- Its folder holds the files of a game engine or a game store, such as Unity, Unreal, Godot, RPG Maker or the data archives of older games.
- It lies in a folder for games, such as `D:\Games` or `~/Games`.
- Windows lists it as a game for Game Mode, or Linux shows it in the Games menu.
- On Linux, it loads a library that games use, such as SDL.
- It runs in an emulator or a program for old games, such as DOSBox, ScummVM, MAME, RetroArch, Dolphin or Ruffle.
- It fills a whole screen and is not a known desktop program.

Bardwidth only reads the names of files and folders for this. It opens none of them, and nothing is sent.

### When you switch to another window

| Choice | What you hear |
| --- | --- |
| **Pause** | The music fades out over 0.65 seconds and pauses in place. Returning fades it back in. A pause you chose yourself stays. |
| **Keep playing** | The music goes on as it was in the game. This is the default. |
| **Match the other window** | The music fits what you do next, such as relaxed music while you write |

Switching between two games you follow keeps the music going.

### Installed games

Open **Installed games** and select **Scan installed games**. Bardwidth reads the records of supported launchers and adds the games it can identify. The scan runs in the background and does not launch any games. Supported sources include Steam, Epic, GOG, Riot, Battle.net and several Minecraft launchers. The exact entries depend on the launcher data on your computer.

Select **Remove** beside a game that should never change your music. It stays removed when you scan again. Open **Removed games** and select **Restore** to bring it back. Saved games on a disconnected drive remain listed. **Launcher scan details** reports unreadable records, limits and unavailable install locations.

![Expanded launcher scan details and sample saved game status](docs/game-scan-v1.0.0.png)

### A fixed screen or window

Bardwidth finds the right window by itself, on any screen. Open **More options** only if you want to limit it.

**Screen** keeps it on one display. If that display is disconnected, Bardwidth says so and does not look at another one. **Refresh** looks for screens that were connected or removed.

**One window only** keeps following a single window while you work in another one. Select **Show open windows** and choose it. Leave the window visible, because a covered or minimized window shows nothing new. If it closes, choose another one or select **Stop following it**. A launcher and its game can be two windows. Native Wayland uses screen sharing instead, and a shared source takes precedence until you stop sharing.

### Rules for each game

![Music for each moment of one game in the Navy theme](docs/game-rules-v1.0.0.png)

Bardwidth already picks fitting music. Open **Rules for each game** if one game should sound different. **Kind of game** decides the style, for example epic music for fights in a role-playing game. **Music energy** can keep one kind of music for this game. **Music for each moment** lists quiet moments, travel, action and menus first, then danger, winning and losing, waiting for a match, and story. Rest the pointer on a moment to see what it means.

**Teach Bardwidth a moment with screenshots** is only needed when Bardwidth keeps missing something you care about.

## How Bardwidth follows a game

Every game has sound and movement, whether it is from 1995 or came out today. Bardwidth reads two simple values from them.

| Value | How often | What it is |
| --- | --- | --- |
| Loudness of the game itself | About 20 times a second | The level meter your system keeps for each program |
| Movement in the picture | 4 times a second | The share of a small picture that changed since the last one |

Loudness is compared with the last minute or two of the same game. A quiet puzzle and a loud shooter each get a calm end and a busy end of their own, and it does not matter how loud you set the game. Movement tells whether anything happens at all. Loud music over a picture that stands still is a menu, a puzzle or a conversation, not a fight.

- The result is **quiet**, **on the move** or **action**. In my recordings, most fights were noticed 1 to 4 seconds after they began.
- Calming down takes 5 seconds, so a short pause does not end a fight. A single bang does not start one.
- When a game blocks pictures, its sound is enough. When a game is muted, its picture is enough. Without both, the music stays as it is.
- The first seconds of a game never count as action, because most games start with loud music.
- A soundtrack that swings between very quiet and very loud can still look like action. The [recordings](https://github.com/HaytamElbouhmidi/Bardwidth/blob/main/tests/action/README.md) show how often that happened.

Text, health bars and match data then add what loudness cannot tell, such as a menu, a lost match or low health. **This part is incomplete.** A moment that Bardwidth does not recognize still has its sound and movement. The [verification results](#what-has-been-verified) list what was missed.

| Genre | Example cues |
| --- | --- |
| Racing | Final lap or a race result |
| Turn-based | A battle menu, boss cue or victory |
| Platformer | A boss health bar or stage clear |
| Shooter | Buy phase, a visible objective warning or a round result |
| Fighting | A visible win or loss banner |
| Simulation | A menu or a pause screen |
| MOBA | Visible objective warnings, low-health cues or the match result |
| Other genres | Recognized boss, combat, victory and recovery cues |

A boss health bar has to stay for about a second and keeps the music intense through slow phases. Supported low-health meters and screen-edge effects can provide a health cue. A separate combat cue follows a visible health meter across fresh captures and requires confirmed loss of health. A static bar or one flicker does not satisfy it. If a track finishes loading after the moment that triggered it has passed, the player checks the situation again before switching.

Matchmaking distinguishes **Waiting for a match**, **Match found**, **Choosing a character** and **Before the match**. Recognized searching, queue timers, match-found prompts and waiting-for-players messages guide relaxed music. The League client can be followed before the separate match window opens, including in windowed mode. Selecting a scanned or manually added League game also includes its recognized matchmaking client. A generic Play button or a message in chat does not establish an active queue. When a full-screen reading is unclear, focused reads inspect queue labels at the top right, bottom right or top center of the original game window. Simulation and racing contexts also have a focused left-panel scan for menu controls.

Other supported phases include dialogue, cinematics, being downed, death, respawning, spectating, defeat, results, reconnecting, planning, crafting and explicit idle screens. These use specific supported text, layout or health evidence. A corroborated scorecard can establish **Results** without guessing which side won when the heading is obscured. Winning while dead remains a victory, and a finished match's zero-health feed cannot restore a death cue after the result. Old combat, health and motion observations are cleared when a corroborated lifecycle panel replaces them.

With **Settings → Audio & playback → Advanced playback → Keep game context during brief app switches** enabled, a fully visible native game can remain the source for up to 5 seconds. It must stay on the selected monitor. A partial overlay can preserve identity for that bounded interval, but covered pixels do not count as a fresh scene. The configured Alt+Tab policy applies after the interval. If a specifically selected monitor disappears, choose another monitor explicitly. Bardwidth does not silently analyze a different screen.

The text reader prepares its models while automatic game detection is enabled and processes one snapshot at a time. It requests new readings at intervals between 0.75 and 2 seconds, adjusted to the time the last read took. A useful first cue can update the **Now playing → Game sync** card before a song changes. Music follows sustained phases. Every song plays for the time you chose first, and there is a longer quiet period before leaving combat music. Brief gaps in combat, respawn messages and small matching improvements do not each restart the soundtrack. Matchmaking and the start of a match do not cut a song short either. Automatic changes use the selected crossfade duration once a suitable song is ready. Bardwidth prepares the next song and one for the opposite kind of moment ahead of time, so a change rarely has to wait for a file or a download. The current song keeps playing during preparation, and the new choice is checked again before it starts. Dialogue uses your interruption preference. Explicit song choices and **Play next** requests retain their priority.

On Windows, League of Legends can also use fresh data from its local game client. Health loss, personal combat events, death and respawn support the soundtrack alongside screen cues. This works from the reported player state without requiring a particular HUD or a whitelist of game modes, so ARAM: Mayhem uses the same path. A fresh running-match reading can establish a provisional game baseline when pixels are unavailable. It does not turn an idle player or an unrelated kill elsewhere on the map into a combat cue. Open **Game sync → Rules for each game**, select League of Legends, and expand **League of Legends match data** to turn off **Use what the game reports**. An earlier choice to turn it off stays.

## Appearance

Open **Settings → Appearance** to change how Bardwidth looks. Changes apply immediately and are saved for the next launch.

The native window frame follows the selected mode on desktops that support application theme requests.

| Mode | Appearance |
| --- | --- |
| **Light** | Light panels and dark text. This remains the default for existing libraries. |
| **Dark** | Dark charcoal panels and light text throughout the player, settings, lists and dialogs. |
| **Follow system** | Follows the light or dark appearance reported by your desktop. Uses Light when the desktop does not report a preference. You can select Light or Dark directly at any time. |

Choose **Green**, **Navy**, **Teal**, **Slate** or **Amber** as a preset theme. Each preset works with either light or dark mode. Green uses the original green in light mode and a brighter mint in dark mode. Selecting a preset turns off the custom accent override.

![Bardwidth appearance and animation controls in Dark mode](docs/settings-appearance-v1.0.0.png)

Enable **Custom accent color** to choose a different color with the color picker. To enter an exact color, type a hex value such as `#167C80`, then select **Apply color** or press **Enter**. The accent is used for primary controls, selected items and highlights. Text and hover colors adjust to remain readable with very light or very dark accents. Warning and error indicators keep their status colors.

![Bardwidth with a custom accent color and hex input](docs/settings-custom-accent-v1.0.0.png)

Use **Reset appearance** to restore light mode and the green accent. It keeps your animation preference.

Under **Motion**, turn **Interface animations** off for a still interface on slower PCs. The setting saves immediately and controls page transitions, expanding panels, loading indicators, the live sound display, the turning record and the small bars beside the playing song. Audio crossfade stays under **Settings → Audio & playback**.

The sound display measures the music Bardwidth is playing, from 45 Hz to 15 kHz. It moves only while a song plays in the window you are using. Behind a game, minimized or paused, Bardwidth stops measuring and drawing it. The timeline in the player shows the loudness of the song once the file has been read.

### Watch the interface

These short recordings use actual clicks in the native app with sample data.

<details>
<summary>Move between the main screens</summary>

![Actual navigation through Now playing, Library, Playlists, Queue, Game sync and Settings](https://raw.githubusercontent.com/HaytamElbouhmidi/Bardwidth/3a6740ebd5181eac69e05780539eceab36cac9cc/docs/navigation-v1.0.0.gif)

</details>

<details>
<summary>See the player while a song plays</summary>

![The native Now playing page with its sound display, turning record and playing marks](https://raw.githubusercontent.com/HaytamElbouhmidi/Bardwidth/3a6740ebd5181eac69e05780539eceab36cac9cc/docs/live-player-v1.0.0.gif)

</details>

<details>
<summary>See the activity of a game</summary>

![The activity mark follows a recorded run of Freedoom while a strong song steps back in quiet moments, then a choice explains itself](https://raw.githubusercontent.com/HaytamElbouhmidi/Bardwidth/3a6740ebd5181eac69e05780539eceab36cac9cc/docs/game-sync-v1.0.0.gif)

</details>

<details>
<summary>Choose a song language</summary>

![Two clicks leave one language out of automatic picks](https://raw.githubusercontent.com/HaytamElbouhmidi/Bardwidth/3a6740ebd5181eac69e05780539eceab36cac9cc/docs/song-language-v1.0.0.gif)

</details>

<details>
<summary>Turn off animations for a still interface</summary>

![The actual Interface animations switch is turned off, then Now playing opens as a still page](https://raw.githubusercontent.com/HaytamElbouhmidi/Bardwidth/3a6740ebd5181eac69e05780539eceab36cac9cc/docs/disable-animations-v1.0.0.gif)

</details>

## Backups and diagnostics

Open **Settings → Backup & diagnostics → Library backups** to export, import or restore a library backup. Successful saves retain a valid previous snapshot. A damaged or missing primary file with a saved backup opens a recovery session instead of overwriting that backup. Explicit restore preserves the pre-restore file. A second Bardwidth window cannot restore over the window holding the library writer lock, and exports cannot target the active data folder.

**Copy diagnostic report** creates a report you can review and share yourself. The button shows **Copied** and a clipboard confirmation for four seconds. The report includes version, output scope, automatic or fixed display selection, successful capture counts, display-fallback counts, mood, filter counts, buffering state, the activity of the game as a percentage, whether it was heard or seen, local League data availability, the selected crossfade duration, how long every song plays at least, whether a powerful song is softer right now, whether only a playlist plays with its order and song counts, and recording-variety counts. It keeps up to 256 recent changes with a heartbeat every 30 seconds, so a long unchanged reading remains visible. Song-selection decisions are separate from pause and volume handling. It omits screen images, OCR text, document titles, song and playlist names, personal paths, device names and account details.

Enable **Settings → Backup & diagnostics → Verbose logging** before reproducing a music-selection or capture problem. It adds bounded detail to copied reports, including anonymous recording labels, hold and rejection reasons, candidate fit, song starts and capture freshness. The option is off by default and saves with your preferences. Its detailed history stays in memory, so copy the report before closing the app. Turning the option off clears that detail. Anonymous labels let the report expose repeated recordings without including song titles or personal paths.

![Bardwidth confirming that the diagnostic report was copied with verbose logging enabled](docs/diagnostics-copied-v1.0.0.png)

## Report a bug

[Report a bug on GitHub Issues](https://github.com/HaytamElbouhmidi/Bardwidth/issues). Include your Bardwidth version, operating system, how you installed the app, steps to reproduce the problem and what you expected to happen. Issues are public. Leave out personal information, file paths, diagnostic reports and library backups.

## Privacy and playback

Bardwidth reads the system level meter for game volume. It does not record, save or send game audio. It compares 64 × 36 images for movement and reads HUD geometry at 384 × 216 up to four times per second. Text recognition uses snapshots of the followed window or the source you shared through the desktop picker. These images are processed locally and discarded. Personal music files are read locally.

**Online services.** YouTube searches send search terms to [Google](https://policies.google.com/privacy). Automatic discovery can use terms derived from your game or current track. Playback and playlist requests include video or playlist IDs. Visible YouTube tracks can request thumbnails from `i.ytimg.com` using the saved video ID. Bardwidth caches up to 96 images in memory and uses [local mood art](#credits) if a cover is missing.

Portable update checks and downloads contact [GitHub](https://docs.github.com/en/site-policy/privacy-policies/github-general-privacy-statement). Automatic checks are off by default for portable copies. When a playback helper is missing, portable copies can download it from GitHub or [Node.js](https://privacy-policy.openjsf.org/). These services receive your IP address when you connect. Microsoft Store installations get updates and bundled helpers through the Store. [Microsoft's privacy statement](https://privacy.microsoft.com/privacystatement) covers the Microsoft Store.

The game, anime, film and artist lists are part of the app, so checking a song sends nothing. The system media controls receive the title, artist, album and length of the current song, and for YouTube songs the address of its public thumbnail. Local cover images and file locations stay in Bardwidth.

Set **Crossfade** under **Settings → Audio & playback → Volume & transitions**. The default is 4 seconds, adjustable from 0.5 to 12 seconds. Automatic changes use this setting. The outgoing song fades down as the next song fades in, with a smooth volume dip that makes the transition more distinct. Short songs or a track that is already ending can shorten the overlap. Fades follow elapsed time without beat matching, and your playback volume setting stays the same.

Windows stores settings, queue and library entries in `%LOCALAPPDATA%\Bardwidth\library.json`. On Linux, they are in `$XDG_STATE_HOME/Bardwidth/library.json` or `~/.local/state/Bardwidth/library.json`. The window size is saved in `window.json` in the same folder. A second instance has read-only access to saved settings.

To remove your saved library and preferences, close all instances and delete `library.json`, `library.backup.json` and `window.json` from that folder. Remove any exported or recovery copies you no longer need. Your music files stay in their original folders. You decide whether to share a [diagnostic report](#backups-and-diagnostics).

Windows communication signals report observed call events. A call already in progress when Bardwidth opens may initially appear only as another app's audible audio. Linux activity reporting requires a reachable PulseAudio-compatible server, and session lock reporting requires the desktop's session service. Unsupported or unavailable signals remain explicitly unavailable. Native Wayland does not offer the same general input-idle and foreground-window information as X11.

Windows outputs with unique device names use their stable endpoint identity, with migration from older saved names. Devices with indistinguishable names still require careful explicit selection. On Linux, a desktop audio server may move a virtual default stream before a polling observer can detect the route change. Select an explicit hardware output when preventing any automatic speaker routing is essential.

## Verify downloads

For the current GitHub release, run the following [GitHub CLI](https://cli.github.com/) command in the download folder. Substitute the smaller ZIP or the Linux archive filename if needed.

```sh
gh attestation verify Bardwidth-Windows-x64-full.zip --repo HaytamElbouhmidi/Bardwidth --signer-workflow HaytamElbouhmidi/Bardwidth/.github/workflows/windows.yml --source-ref refs/heads/main --deny-self-hosted-runners
```

These checks identify the GitHub workflow and file digest. Windows checks publisher signatures separately.

For **Linux**, download the archive and its matching `.asc` signature from the [same release](https://github.com/HaytamElbouhmidi/Bardwidth/releases). Download the [v2 public key](https://raw.githubusercontent.com/HaytamElbouhmidi/Bardwidth/main/linux/bardwidth-v2.asc) as `bardwidth-v2.asc`. Verify the primary fingerprint against an independently trusted copy before using it. The commands below use a temporary keyring.

```bash
(
  set -euo pipefail
  export GNUPGHOME="$(mktemp -d)"
  trap 'rm -rf -- "$GNUPGHOME"' EXIT
  key=$(gpg --batch --with-colons --show-keys bardwidth-v2.asc | awk -F: '$1=="pub"{p=1} p && $1=="fpr"{print $10;p=0}')
  [[ "$key" == 3E2C2775ACAE767A7E5443103AA8E96A0330774F ]]
  gpg --batch --import bardwidth-v2.asc
  gpg --batch --verify Bardwidth-Linux-x64.tar.gz.asc Bardwidth-Linux-x64.tar.gz
)
```

<details>
<summary>Verify the original 1.0.0 release</summary>

For [v1.0.0](https://github.com/HaytamElbouhmidi/Bardwidth/releases/tag/v1.0.0), GitHub Actions [compared all three downloads](https://github.com/HaytamElbouhmidi/Bardwidth/actions/runs/51905985836) with the retained outputs of the original build and signed the result. To verify it with the [GitHub CLI](https://cli.github.com/), run this command in the download folder. Substitute the filename for the smaller Windows ZIP or the Linux archive if needed.

```sh
gh attestation verify Bardwidth-Windows-x64-full.zip --repo HaytamElbouhmidi/Bardwidth --signer-workflow HaytamElbouhmidi/Bardwidth/.github/workflows/verify-v1.yml --source-ref refs/heads/main --predicate-type https://github.com/HaytamElbouhmidi/Bardwidth/release-verification/v1 --deny-self-hosted-runners
```

</details>

## Code signing policy

The portable Windows executable on GitHub is unsigned. Bardwidth has applied to SignPath Foundation and is awaiting review.

[Haytam Elbouhmidi](https://github.com/HaytamElbouhmidi) is the committer, reviewer for outside contributions and signing approver. Each signing request requires his manual approval. Only `Bardwidth.exe` built from this repository by GitHub Actions is eligible. Bundled tools such as yt-dlp and Node.js keep their upstream binaries. Microsoft Store certification is separate.

If approved, releases signed through the program will carry this credit — Free code signing provided by [SignPath.io](https://about.signpath.io), certificate by [SignPath Foundation](https://signpath.org).

See [Privacy and playback](#privacy-and-playback) and the [Microsoft Store privacy notice](https://github.com/HaytamElbouhmidi/Bardwidth/blob/main/docs/privacy.md).

## Build from source

Bardwidth includes playback code from [ytm-rs](https://github.com/grapedjuice/ytm-rs) and is distributed under [GPLv3](LICENSE). Each GitHub release includes the exact version's source archive. See [third-party notices](THIRD-PARTY-NOTICES.md) for the upstream code and playback components.

Use stable Rust. On Windows x64, install the Visual Studio C++ build tools and Windows SDK. On Linux x64, install your distribution's ALSA, OpenSSL, Wayland, OpenGL and XKB development packages. For example, on Ubuntu these are `libasound2-dev`, `libssl-dev`, `libwayland-dev`, `libgl1-mesa-dev`, `libxkbcommon-dev`, `libxkbcommon-x11-dev`, `libpipewire-0.3-dev`, `libspa-0.2-dev`, `libpulse-dev` and `libclang-dev`. The desktop build workflow verifies and packages the OCR models. A source build without the models can still read HUD cues and motion.

```sh
cargo test --locked
cargo build --release --locked
```

The executable is at `target/release/bardwidth.exe` on Windows and `target/release/bardwidth` on Linux.

## What has been verified

The [desktop build history](https://github.com/HaytamElbouhmidi/Bardwidth/actions/workflows/windows.yml) shows which Windows and Linux tests ran for each release. [Linux package signing](https://github.com/HaytamElbouhmidi/Bardwidth/actions/workflows/linux-v2.yml) runs separately.

<details>
<summary>Test results and screenshots for 1.0.0 and earlier releases</summary>

For 1.0.0, **950 standard tests** and **24 screen recognition tests** passed on Linux. The portable archive also passed both the updater and installer checks. See the [release notes](docs/release-v1.0.0.md) for the scope of these checks. At the minimum window size, interaction tests start and cancel playback preparation, open the local import dialog, switch music energy, check three distinct upcoming tracks under a long title and open the controls for each queue mode.

The [38 screenshots](tests/ui_screenshots/manifest-1.0.0.json) and [six recordings](tests/ui_screenshots/motion-manifest-1.0.0.json) show the native interface with sample data. They cover navigation, playback, changing game activity, playlist ordering, language filters and reduced motion.

### Earlier releases

The v0.25.0 source passed **880 tests on Windows** and **944 on Linux**, plus the **24 required asynchronous Reader cases on each platform**. The tests load, check, arrange and play sample playlists through the code of the app, and paste, uncheck and drag them in the real interface. On a build server, Bardwidth loaded the first 1,000 songs of a real public playlist in 7 seconds. Beside a real duel in OpenArena, a playlist that matches the game kept to its own songs, and each one had its minute before a fight changed it. The [v0.25.0 release record](docs/release-v0.25.0.md) lists the results and what remains unverified.

How long songs play has not changed since v0.24.0. One test plays an hour of random moments with each choice of **Every song plays at least** and fails if a single song gets less than its time. Another one replays an hour of three [recorded games](https://github.com/HaytamElbouhmidi/Bardwidth/blob/main/tests/action/README.md) through the complete rules. There, 88% to 94% of the fight time got strong music, with 4 to 15 changes in the middle of a song. Nobody has judged the softer playback by ear yet. The [v0.24.0 release record](docs/release-v0.24.0.md) has the details.

How the pace of a game is read has not changed since v0.23.0. In five runs of Doom, 94% of the fight time was read as action, and 8% of the calm time. A run that I kept out of the tuning reached 71% and 13%. The complete app also followed twelve real games on a Linux desktop. The level meters of Windows are compiled and checked, but still need a check beside a running game. The [v0.23.0 release record](docs/release-v0.23.0.md) has the details.

The category lists of v0.22.0 were checked with 670 live uploads. v0.21.0 accepted 128 of them, and 73 of those were top lists, quizzes, fan videos, raps, phonk or covers. v0.22.0 rejected all 73 and accepted 259 uploads. In a fresh sample from every category, 92% of 779 accepted uploads were the right music in a fitting category. Some mislabeled uploads still get through, which is what **Not right?** is for. The [v0.22.0 release record](docs/release-v0.22.0.md) lists the runs and the mistakes that were found.

**Broad visual scene recognition remains incomplete.** v0.20.1 corrects excessive switching, improves variety across moods, makes crossfades more distinct and adds guarded Windows capture recovery. The [v0.20.1 release record](docs/release-v0.20.1.md) records the behavior and validation. The historical [v0.20.0 release record](docs/release-v0.20.0.md) retains the earlier checks and limitations.

The v0.20.1 native validation passed **738 tests on Windows** and **780 on Linux**, plus **24 required asynchronous Reader cases on each platform**. Its controlled playback replay preserves musical phrases through the reported rapid scene changes, and its 44-recording rotation test visits every recording across mood changes and saved-session reloads. The [release record](docs/release-v0.20.1.md) links the exact source and native build results.

The separate v0.20.0 frozen development replay processed all **265 images**. It matched **31 of 174 positive scenes**, abstained on 142, and assigned one incorrect positive label. It produced **0 false triggers on the 91 abstention controls**. The [v0.20.0 recognition report](tests/gameplay/REPORT-0.20.0.md) preserves the exact source, original labels, raw reports and limitations. These results do not establish live ARAM: Mayhem performance or reliable scene recognition across every game.

In the published v0.19.0 follow-up, **all seven positive scenes were missed**. That source recognized **0 of 4 Menu** and **0 of 3 Planning** examples in a separately frozen 12-image selection, with **0 false scenes on 5 controls**. This result is preserved as historical evidence. The v0.20.0 work subsequently inspected development failures, so later checks of those images are development regressions rather than new unseen evaluations.

The automated checks cover playback state, saved sessions, queue cancellation, scan exclusions, package validation and update rollback. The v0.16.0 regressions add independent call and media handling, output scope, pinned source identity, controller activity, recording fingerprints, connection retries, library recovery and startup-confirmed update transactions. The [scenario verification matrix](https://github.com/HaytamElbouhmidi/Bardwidth/blob/main/docs/scenarios-v0.16.0.md) records the specific paths and remaining live-hardware checks. These checks do not establish reliable gameplay recognition for every game or scene.

The final v0.19 development replay retains **54 images across 11 titles**, including the same **19 positive labels and 35 controls**. Both runs use the release profile at optimization level 2 with one OCR thread. The [v0.19 recognition report](https://github.com/HaytamElbouhmidi/Bardwidth/blob/main/tests/gameplay/REPORT-0.19.0.md) records final source hashes, individual results, the earlier pre-card snapshots and the independent evaluations.

| Evaluation | Exact positive matches | Coarse Results mismatches | Positive abstentions | False scenes on controls |
| --- | --- | --- | --- | --- |
| One Full pass | 11 of 19 | 2 of 19 | 6 of 19 | 0 of 35 |
| Production-region discovery on each still image | 12 of 19 | 2 of 19 | 5 of 19 | 0 of 35 |

Both modes recognize the retained Hades low-health and boss examples, the VALORANT menu, queue and loading previews, and all six SuperTuxKart menu examples. Discovery additionally recognizes the Euro Truck Simulator 2 menu through its focused control panel. The VALORANT images labeled Victory and Defeat produce only **Results**, so both remain exact-label mismatches. Discovery still abstains on the Hollow Knight boss and menu and all three combat-labeled stills. The original expectations remain unchanged.

These 54 inputs were inspected during development. Discovery reads successive regions of the same still image, without native capture, asynchronous Reader freshness or temporal combat tracking. Its results are development regressions, not a measurement of live discovery latency or complete game coverage. The separate [visual and temporal evidence report](https://github.com/HaytamElbouhmidi/Bardwidth/blob/main/tests/gameplay/VISUAL-REPORT-0.19.0.md) distinguishes component checks and genuine video sequences from broad pipeline accuracy. Historical reports, including the [v0.18 findings](https://github.com/HaytamElbouhmidi/Bardwidth/blob/main/tests/gameplay/REPORT-0.18.0.md), retain their original results.

The first evaluation of a separately frozen **24-image unseen selection** recognized **0 of 3 Menu examples** and produced **0 false scenes across 21 controls**. That initial result is retained unchanged. After those misses were examined, targeted choice and inventory rules recognized **2 of 3 menus**, still with **0 false scenes across 21 controls**. The shop remains missed. This later run is explicitly development-exposed. The selection contains no labeled boss, low-health, combat or match-outcome positives and cannot establish their recall.

Both v0.19 native jobs passed in [workflow run 49165187599](https://github.com/HaytamElbouhmidi/Bardwidth/actions/runs/49165187599) at production source `44930e04329e558799cfe9e4f0df75f8f1654cbe`. The general unit suites passed **585 tests on Windows** and **628 on Linux**, with zero failures. Each platform also passed all **nine required Reader cases**, delivering 18 observations from supplied fixture pixels. Maximum capture-to-observation age was **628.094 ms on Windows** and **500.542 ms on Linux**, within the unchanged **2.5-second lifecycle freshness limit**. These are asynchronous Reader ages on the CI runners, not physical screen-capture latency.

The Reader cases cover the rendered Final Lap control, Dota queue and discovery readings, the legacy League preview, the VALORANT queue, two coarse Results previews, and the supplementary League queue and lobby frames. The latter two are only 498 by 281 pixels and come from one retained client clip. They remain supplementary same-session evidence. These small sets do not establish coverage of every current client or matchmaking layout. The exact observations and native source hashes are retained in the [final Reader record](https://github.com/HaytamElbouhmidi/Bardwidth/blob/main/tests/gameplay/reader-final-0.19.0.json).

The same successful native run passed Clippy, packaged-model and platform integration checks. It validated and installed the actual portable Linux archive in a disposable user folder, including the application layout, version marker, launcher and preservation of saved library data. Update recovery tests cover interrupted replacement, failed startup and rollback. The Windows package gate also exercised the frozen v0.13 updater against the built compatibility ZIP.

The [controlled resource workload](https://github.com/HaytamElbouhmidi/Bardwidth/blob/main/tests/resources/README.md) measures repeated selection from 5,000 song records, a bounded five-song queue, recent history and local audio analysis. It does not measure gameplay frame rates or complete application memory.

The metadata coverage audit is also incomplete. Verified Steam Store metadata and partial public SteamDB observations are recorded separately in the [coverage audit](https://github.com/HaytamElbouhmidi/Bardwidth/blob/main/data/coverage/AUDIT.md). This release does not claim complete current rankings or complete gameplay recognition across Steam tags.

See the [Windows publishing guide](docs/windows-publishing.md), [SignPath configuration](docs/signpath.md) and [Linux release guide](docs/linux-v2.md) for signing and verification.

</details>

## Credits

Open **Settings → Credits** to see each cover and visit the artist’s page. The **[GitHub](https://github.com/HaytamElbouhmidi/Bardwidth)**, **[Ko-fi](https://ko-fi.com/haytamelbouhmidi)** and **[Patreon](https://www.patreon.com/c/HaytamElbouhmidi)** buttons open in your browser. Supporting Bardwidth is optional. All features are free.

| Any mood | Ambient | Tense | Energetic | Epic | Somber |
| --- | --- | --- | --- | --- | --- |
| <img src="https://raw.githubusercontent.com/HaytamElbouhmidi/Bardwidth/3a6740ebd5181eac69e05780539eceab36cac9cc/assets/moods/any.png" alt="Cabin in the mountains" width="94"> | <img src="https://raw.githubusercontent.com/HaytamElbouhmidi/Bardwidth/3a6740ebd5181eac69e05780539eceab36cac9cc/assets/moods/ambient.png" alt="Green tree in a forest" width="94"> | <img src="https://raw.githubusercontent.com/HaytamElbouhmidi/Bardwidth/3a6740ebd5181eac69e05780539eceab36cac9cc/assets/moods/tense.png" alt="Blue shadows in the woods" width="94"> | <img src="https://raw.githubusercontent.com/HaytamElbouhmidi/Bardwidth/3a6740ebd5181eac69e05780539eceab36cac9cc/assets/moods/energetic.png" alt="Orange sunset" width="94"> | <img src="https://raw.githubusercontent.com/HaytamElbouhmidi/Bardwidth/3a6740ebd5181eac69e05780539eceab36cac9cc/assets/moods/epic.png" alt="Sunlit mountain peaks" width="94"> | <img src="https://raw.githubusercontent.com/HaytamElbouhmidi/Bardwidth/3a6740ebd5181eac69e05780539eceab36cac9cc/assets/moods/somber.png" alt="City at dusk" width="94"> |

Thank you to the artists who shared these scenes under CC0.

- **KARSIORI STUDIO** made the cabin for **Any mood** and the peaks for **Epic** in [Mountains](https://karsiori.itch.io/free-pixel-art-mountains-tileset-and-backgrounds), the trees for **Tense** in [Woods](https://karsiori.itch.io/woods-tileset-and-background), and the skyline for **Somber** in [City Landscape Version 2](https://karsiori.itch.io/free-pixel-art-city-landscape-version-2-parralax).
- **Vladimir Hovakimyan (Val_DeMar)** made the glowing tree for **Ambient** in [Ambient Forest](https://val-demar.itch.io/ambient-forest).
- **Gianqui** made the sunset for **Energetic** in [Pixel Skies](https://gianqui.itch.io/pixel-skies).

[Preview Credits in 2.0.2.0](docs/settings-credits-v2.0.2.0.png) · [Source images and crop details](https://github.com/HaytamElbouhmidi/Bardwidth/blob/3a6740ebd5181eac69e05780539eceab36cac9cc/assets/moods/README.md)
