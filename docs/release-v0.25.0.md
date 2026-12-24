# Bardwidth v0.25.0

Author: Haytam Elbouhmidi, Mechanical Engineer

This update lets you bring your own YouTube playlist. Play nothing else, add it to your queue, keep your own order, or let Bardwidth pick the song that fits your game. Your library, likes, playlists, themes, rules and settings carry forward.

## Paste a playlist and choose its songs

Open **Playlists**, paste the link of a public or unlisted playlist from YouTube or YouTube Music, and select **Load playlist**. The search field at the top of every page takes playlist links as well.

Every song arrives with a check mark. Uncheck what you do not want. Loading a playlist only saves it, so the music that plays goes on until you decide:

- **Play only this playlist.** Nothing but the checked songs plays, also after a restart, until you select **Play other music again**. **Now playing**, **Queue** and **Game sync** say so and offer the way back. Songs you pick or queue yourself still play.
- **Add to queue.** The checked songs join your queue. Your other music goes on between or after them.

## Your order, or the one that fits the game

- **Match the game.** Bardwidth arranges the songs itself and plays the one that fits what is happening. From the queue, each song waits until it fits. When none of them does, one plays after three other songs.
- **My order.** The songs play from top to bottom and then start over. Nothing in your game changes the song. Drag a song by its handle to move it, or right-click it to move it to the top or the end. From the queue, the songs play next, one after the other.

**More > Back to the order on YouTube** undoes your own arrangement. **Update** loads the playlist again. Your check marks and your order stay.

The minimum play time from v0.24.0 counts for playlists as well, so no song is cut off after a few seconds.

## Bardwidth listens to the playlist

YouTube does not say whether a song is relaxed or powerful. While a playlist that matches the game plays alone or waits in the queue, Bardwidth loads its songs one after the other in the background, a few per minute, and listens to each one once. The result is saved. The playlist shows how many songs it has not heard yet. Until then Bardwidth guesses from the title.

## Your filters still count

When songs of a playlist lie outside your music categories, languages or **Liked only**, the playlist says how many and offers **Play them anyway**. That applies to this playlist and leaves your filters alone. Disliked songs, blocked channels, blocked genres, a disabled music source and streaming-safe music are never bypassed.

## Fewer downloads

Bardwidth prepares the next song and one for the opposite kind of moment. When a game went back and forth between fighting and walking, it downloaded the same songs from YouTube again and again. Now the last six songs stay in memory, up to 48 MiB. Two duels of four and a half minutes with a new playlist needed 34 downloads before this change and 19 after it, and 15 of those 19 were songs it had never heard. This helps without a playlist as well.

## Other improvements

- **When it fits** in the queue does what it says. Songs from YouTube have no known mood, so they never counted as fitting and played after three other songs, in the order of the queue. Now their energy decides, and of several waiting songs the one that comes closest to the moment plays first.
- Links without `https://`, links from the YouTube app and plain playlist numbers work. A link that cannot work says why, for example that a YouTube mix is different for everyone or that **Watch later** is private.
- The page stays still while a playlist loads, and **Cancel** sits beside the link.
- **Remove** offers **Undo**.
- The problem report says whether only a playlist plays, its order and how many of its songs can play. It contains no playlist names, song names or links.

## Validation

Native validation at source `c24d037ecd1303effd207f4ce1da8efb9c45ca3e` passed in [Desktop builds run 51481403873](https://github.com/HaytamElbouhmidi/Bardwidth/actions/runs/51481403873):

| Check | Windows | Linux |
| --- | --- | --- |
| General unit suite | 880 passed, 0 failed | 944 passed, 0 failed |
| Required asynchronous Reader cases | 24 passed, 0 failed | 24 passed, 0 failed |
| Maximum observed Reader age | 1,379.577 ms | 875.729 ms |
| Formatting and Clippy | Passed | Passed |

Reader ages stayed within the unchanged 2.5-second limit. The builds also checked the packages and the updater.

### Live runs

On the build server, Bardwidth loaded a public playlist with 2,195 entries from YouTube in 7 seconds. It read the first 1,000 songs with their titles, channels and lengths.

The complete player also ran beside real games on a Linux desktop, with their real sound and picture and with real playback. My test computer cannot open YouTube, so a stand-in delivered the songs from a folder, four seconds after Bardwidth asked for them:

| Game | Playlist | What Bardwidth did |
| --- | --- | --- |
| Duel in OpenArena, four and a half minutes | 18 songs nobody had heard before, **Match the game** | The first song played six seconds after Play. Each song had its minute before a fight changed it, and strong songs got softer in every pause. All four songs came from the playlist |
| Doom, three minutes | Three songs of 42 seconds, **My order** | The first song started less than six seconds after Play, in the middle of a fight. The songs played in order and started over after the last one. Nothing in the game changed them, and each one was downloaded once |

In the app itself I moved songs by hand, added checked songs to the queue in both ways, played a playlist alone, skipped through it, changed its order while it played, restarted the app and went back to all music.

### Update on Windows

I pressed **Update and restart** in the published Windows program for the first time. It ran under Wine on my Linux computer, with a local stand-in for the release page. v0.23.0 downloaded v0.24.0, checked it, replaced itself, opened again and removed its temporary files in less than five seconds. The installed program was identical to the published one. A physical Windows PC is still missing.

### Interface

The 34 [screenshots](https://github.com/HaytamElbouhmidi/Bardwidth/blob/main/tests/ui_screenshots/manifest-0.25.0.json) and six [recordings](https://github.com/HaytamElbouhmidi/Bardwidth/blob/main/tests/ui_screenshots/motion-manifest-0.25.0.json) come from the native window with sample data.

### Not verified

- The level meters of Windows still need a check beside a running game on a physical PC.
- Nobody has judged the softer playback of v0.24.0 by ear yet.
- The recorded games were played by their own demos and simple scripts.
- YouTube asked the build server to sign in when it opened a single video, as in earlier builds. Loading a real playlist and searching worked there. Playing the songs of one was only tested with the stand-in described above.

## Known limits

- Private playlists, **Watch later**, liked videos and mixes cannot be loaded, because Bardwidth never signs in to YouTube.
- Bardwidth reads up to 1,000 entries of a playlist. Private, deleted and live videos are skipped, and the message after loading says how many.
- A playlist with only a few songs repeats them soon.
- How well **Match the game** works right after loading depends on the titles. It gets better with every song Bardwidth has heard.
- The limits of the activity reading in the [v0.23.0 release record](https://github.com/HaytamElbouhmidi/Bardwidth/blob/main/docs/release-v0.23.0.md) are unchanged.
- The Windows download has no trusted publisher signature yet, so Windows may show an unknown publisher or SmartScreen warning. Bardwidth is not in the Microsoft Store.
- Copies installed through APT, DNF or pacman do not receive this version, because the original package signing key is missing. [Move such a copy to portable updates](https://github.com/HaytamElbouhmidi/Bardwidth#move-a-package-installation-to-portable-updates) to get it. Your library and settings stay.

## Install or update

To update from inside the app:

1. Open **Settings > Updates** and select **Check for updates**. Versions before v0.21.0 call this area **App updates**.
2. Select **Update and restart** when you are ready to stop playback.

This works from v0.9.0 on Windows and from v0.18.0 on portable Linux copies. Older copies need the current download once. Automatic update checks remain optional.

For a new Windows installation, extract **Bardwidth-Windows-x64-full.zip** and open **Bardwidth.exe**. Keep the extracted files together. Linux installation and migration instructions are in the [setup guide](https://github.com/HaytamElbouhmidi/Bardwidth#linux-setup).
