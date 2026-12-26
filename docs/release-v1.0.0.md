# Bardwidth 1.0.0

Bardwidth puts the song, the pace of your game and the next three tracks together on **Now playing**. Change the music energy here, or open the queue to pick your next song.

## Start listening

- Select **Play music** to start a session, or use **Add music** for a folder, file, YouTube song or playlist. With an empty local library, **Choose music** opens the import dialog.
- **Match the game** follows the action. Choose **Relaxed**, **Upbeat** or **High energy** to hold that level. Open **Game sync** to set a minimum play time and decide whether the music gets softer during quiet moments.
- The status beside search opens the controls that decide what plays next. When a playlist keeps your order, you can open that playlist directly. Related songs and manual requests take you to the queue.

## A clearer player

The bottom bar keeps playback, seeking, volume and ratings in reach while you browse. The sidebar groups the six main pages, with source and language choices together. Search is always available with **Ctrl + F**.

The player preserves the proportions of embedded artwork and video thumbnails. If neither is available, one of six offline pixel-art scenes matches the song’s mood. Open **Settings → Credits** to see [the gallery](settings-credits-v1.0.0.png) and visit the artists’ pages.

In dark mode, the Green preset uses a brighter mint. Existing custom colors and the **Interface animations** setting are preserved.

## Installing and updating

On Windows, extract **Bardwidth-Windows-x64-full.zip** and open **Bardwidth.exe**. On Linux, use the [portable setup instructions](https://github.com/HaytamElbouhmidi/Bardwidth#linux-setup). The portable installer recognizes the verified model files for the 1.0 release family. Existing supported portable installations can use **Settings → Updates** once the release is published. This version keeps the existing library and preferences format.

[Windows publisher signing](windows-publishing.md#sign-the-portable-executable) and Microsoft Store distribution still require maintainer setup. Windows may show an unknown-publisher warning. Linux system package updates still require [recovery of the original signing key](release-maintenance.md#restore-the-existing-signing-setup) or a verified migration. The portable Linux download uses its own update path.

## Verification

The optimized Linux build passed the portable archive check and all 22 installer tests. The standard Rust suite passed all 950 tests on Linux. Separate runs covered 24 screen recognition cases with the bundled models, X11 window capture and queue performance with a 5,000-song library.

The native interface tests exercise startup, cancelling a load, changing the theme and reaching the music energy controls at 960 × 600. The 38 screenshots and six recordings use sample data. Physical audio devices, live games and Windows desktop integration need separate checks.

The source for this version is available under GPLv3 in the release source archive.
