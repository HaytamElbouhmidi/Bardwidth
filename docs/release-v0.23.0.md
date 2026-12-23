# Bardwidth v0.23.0

Author: Haytam Elbouhmidi, Mechanical Engineer

This update makes Bardwidth follow the action in every game, new or old, and gives Game sync choices that explain themselves. Your library, likes, playlists, themes, rules and settings carry forward.

## Every game, not only the ones on a list

Earlier versions told quiet from busy only in a few kinds of games. In every other game the music kept one steady level unless a known text or health bar appeared on the screen.

Bardwidth now follows two things that every game has:

- **Sound.** Your system keeps a level meter for each program. Bardwidth reads how loud your game is, about 20 times a second. These are only numbers. No sound is recorded, saved or sent.
- **Movement.** Bardwidth compares small pictures of your game four times a second.

Both are compared with how that same game usually is, so a quiet puzzle and a loud shooter each have a calm end and a busy end. Bardwidth remembers the range of each game for the next time.

- When a game does not allow pictures, its sound is enough. Fullscreen games that only show black to other programs now work.
- When a game is muted, its picture is enough.
- A single bang does not start a fight, and a short pause does not end one.
- Menus, results, low health and other known moments still come from text, health bars and match data. They now add detail instead of being the only signal.
- A boss bar has to stay for about a second. Passing shapes in menus and transitions no longer count as a boss.

## Games are recognized without a launcher

A game that no launcher lists used to be followed only in fullscreen. Bardwidth now recognizes it in a window as well, by the files beside it, by a folder for games, by the list Windows keeps for Game Mode, or by the Games menu and the loaded libraries on Linux. This covers games that came out today and games from the nineties.

Programs for old games count too, such as DOSBox, ScummVM, MAME, Snes9x, Mesen, Project64, Flycast, xemu, Xenia and Ruffle. When their window names the game, Bardwidth uses that name.

Only names of files and folders are read. Browsers, office programs, launchers and editors are left out.

## Game sync that makes sense

- **Right now** shows the game, a mark that moves between quiet and action, the moment Bardwidth noticed and the music that brings.
- **Music energy** is one choice: **Match the game**, **Relaxed**, **Upbeat** or **High energy**. It replaces Auto, Calm, Steady and Intense, and the separate switch is gone.
- **Games to follow** has three choices: **Every game**, **Only games I pick** and **Whatever I use**. Your current choice stays.
- **When I switch to another window** offers **Pause**, **Keep playing** and **Match the other window**.
- **Rules for each game** starts with the moments every game has. The other moments are grouped as danger, winning and losing, waiting for a match, and story.
- Options that are seldom needed moved to **More options**.
- **Every choice explains itself.** Rest the pointer on it, or reach it with the keyboard, and a box says what it does. The small **i** beside a heading explains the whole setting.

The reasons for songs, the status texts and the problem report use the same plain words.

## Validation

VALIDATION_TABLE

### Recorded games

I recorded the sound level and movement of free games while I watched them, and the test suite replays those numbers. The [recordings](https://github.com/HaytamElbouhmidi/Bardwidth/blob/main/tests/action/README.md) contain no picture and no sound.

RECORDED_TABLE

### Live runs

The complete app logic also ran beside real games on a Linux desktop, with their real sound and picture:

LIVE_TABLE

### Interface

The 33 [screenshots](https://github.com/HaytamElbouhmidi/Bardwidth/blob/main/tests/ui_screenshots/manifest-0.23.0.json) and five [recordings](https://github.com/HaytamElbouhmidi/Bardwidth/blob/main/tests/ui_screenshots/motion-manifest-0.23.0.json) come from the native window with sample data.

### Updating

UPDATE_TEXT

### Not verified

- The level meters of Windows are compiled and checked by the build server, which has no sound device. They still need a check beside a running game on a physical PC, and so does pressing **Update and restart** on Windows.
- On native Wayland, a shared window does not say which program it belongs to. Bardwidth follows its picture only.
- The recorded games were played by their own demos and simple scripts.
- Text and health bar recognition is unchanged. The [v0.20.0 recognition report](https://github.com/HaytamElbouhmidi/Bardwidth/blob/main/tests/gameplay/REPORT-0.20.0.md) keeps its results and limits.

## Known limits

- Loudness and movement show how much is going on. They cannot tell a boss from an ordinary fight, or a win from a loss.
- Loud music in a menu can look like action for a moment. A game Bardwidth does not know yet therefore needs a clearer signal during its first 45 seconds.
- The change to a fitting song still waits until the current song has played for a while. The next update improves that timing.
- The Windows download has no trusted publisher signature yet, so Windows may show an unknown publisher or SmartScreen warning. Bardwidth is not in the Microsoft Store.
- Copies installed through APT, DNF or pacman do not receive this version, because the original package signing key is missing. [Move such a copy to portable updates](https://github.com/HaytamElbouhmidi/Bardwidth#move-a-package-installation-to-portable-updates) to get it. Your library and settings stay.

## Install or update

To update from inside the app:

1. Open **Settings > Updates** and select **Check for updates**. Versions before v0.21.0 call this area **App updates**.
2. Select **Update and restart** when you are ready to stop playback.

This works from v0.9.0 on Windows and from v0.18.0 on portable Linux copies. Older copies need the current download once. Automatic update checks remain optional.

For a new Windows installation, extract **Bardwidth-Windows-x64-full.zip** and open **Bardwidth.exe**. Keep the extracted files together. Linux installation and migration instructions are in the [setup guide](https://github.com/HaytamElbouhmidi/Bardwidth#linux-setup).
