# Bardwidth privacy notice

**Microsoft Store for Windows · Bardwidth 2.0.2 (package 2.0.2.0) · December 27, 2026**

This notice also covers Bardwidth 1.0.0 and 1.0.1.

Bardwidth is a music player by Haytam Elbouhmidi. It works without a Bardwidth account. Your library and settings live on your computer. The app has no developer-operated analytics or automatic diagnostic reporting service.

**For local playback**, choose **Music source → Local music** before pressing Play. The default is **Local + YouTube**, which allows automatic online searches. **Match the game** also starts enabled. To stop automatic game matching, choose **Game sync → Music energy** and select **Relaxed**, **Upbeat** or **High energy**.

## What the app uses on your PC

- **Music.** Bardwidth reads files and folders you select, including subfolders, tags, artwork and matching lyric files. It analyzes audio to estimate energy, compare recordings and adjust volume. Audio fingerprints and lyric themes stay on your computer. Bardwidth does not upload your music files or lyrics.
- **Game activity.** To follow the pace of a game, Bardwidth can read process names, paths, window titles, sound levels and images of the window or display it follows. This can include other visible content. The app analyzes movement, game indicators and text locally. It does not save or upload live screen images or send raw recognized text. Teaching a custom cue saves a compact description of the selected image region and its label.
- **Installed games.** A scan you start reads launcher records and installation folders to find games. Bardwidth saves detected games, paths and your rules. For League of Legends, the app can read player identifiers, in-game health, scores and match events from the game client on this PC. To disable this, open **Game sync → Rules for each game**, select League of Legends and turn off **Use what the game reports** under **League of Legends match data**.
- **Playback controls.** The app uses audio devices, session activity, call signals, lock state and idle or controller activity to manage playback. It does not record your microphone, conversations or other apps' audio. Windows media controls can display playback status, song title, artist, album, duration and a public thumbnail for online tracks.

## When information leaves your PC

YouTube and Google's delivery services receive requests for searches, video and playlist identifiers, thumbnails and audio. The bundled yt-dlp and Node.js tools help make these requests. Bardwidth configures yt-dlp to run without browser cookies. The services can see your IP address, request time and client information. Requests use HTTPS. [Google's privacy policy](https://policies.google.com/privacy) explains how Google handles its data.

With YouTube enabled, pressing Play or using **Auto queue** can start searches without you typing a query. **Follow game & screen** can use general terms such as “tense stealth music.” **Related music** can send the title, artist, genre and mood of a local or online track. If a local file lacks a title, its filename without the extension can become the title. Choose **Local music** to stop online song discovery and playback.

Opening a playlist, viewing artwork or preparing upcoming songs can trigger additional requests. Online audio and artwork are buffered in memory. The app can retain track information in your library and listening history.

Microsoft handles Store installation and updates under the [Microsoft privacy statement](https://privacy.microsoft.com/privacystatement). The packaged app does not use Bardwidth's GitHub updater.

In **Settings → Credits**, you can open an artist’s site in your browser. Starting with Bardwidth 1.0.1, you can also open GitHub, Ko-fi or Patreon. The selected site receives a request from your browser and applies its own privacy policy. Support is optional. Bardwidth does not receive your payment details.

## Storage, access and removal

Bardwidth keeps your library, paths, playlists, queue, ratings, recent plays, analysis results, game profiles, device choices and preferences in your Windows user profile. It uses `%LOCALAPPDATA%\Bardwidth`. Windows may [redirect packaged app files](https://learn.microsoft.com/en-us/windows/msix/desktop/desktop-to-uwp-behind-the-scenes) to private package storage. The app relies on Windows account and file permissions. It does not encrypt its JSON files or exported backups. Store backups in a private location.

Use **Settings → Backup & diagnostics → Library backups** to export and inspect a copy of the library. A successful save keeps a previous snapshot. Restoring can leave a separate copy of the earlier library. Saved information remains until replaced or removed.

To erase the package's saved data, close Bardwidth and use [Reset in Windows app settings](https://learn.microsoft.com/en-us/windows/msix/desktop/managing-your-msix-reset-and-repair). This permanently removes package data. Separately check for exported backups and any shared data in `%LOCALAPPDATA%\Bardwidth` from a portable installation. Removing shared files can affect that installation too.

## Diagnostics and questions

**Copy diagnostic report** places playback and capture status on your clipboard. Verbose logging is off by default. It adds recent decisions held in memory until you turn it off or close the app. Review reports before sharing them and consider whether your clipboard syncs across devices.

For support and privacy questions, use [Bardwidth Issues](https://github.com/HaytamElbouhmidi/Bardwidth/issues). This forum is public. Leave out personal information, file paths, diagnostic reports and library backups.
