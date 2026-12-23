# Bardwidth v0.23.0

Author: Haytam Elbouhmidi, Mechanical Engineer

This update makes Bardwidth follow the action in every game, new or old, and gives Game sync choices that explain themselves. Your library, likes, playlists, themes, rules and settings carry forward.

## Every game, not only the ones on a list

Earlier versions told quiet from busy only in a few kinds of games. In every other game the music kept one steady level unless a known text or health bar appeared on the screen.

Bardwidth now follows two things that every game has:

- **Sound.** Your system keeps a level meter for each program. Bardwidth reads how loud your game is, about 20 times a second. These are only numbers. No sound is recorded, saved or sent.
- **Movement.** Bardwidth compares small pictures of your game four times a second.

Loudness is compared with the last minute or two of the same game, so a quiet puzzle and a loud shooter each have a calm end and a busy end. It does not matter how loud you set your game. Loud music over a picture that stands still is a menu, a puzzle or a conversation, not a fight.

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

Native validation at source `390b38aeb71031adc3dc37602275c6854c9980c4` passed in [Desktop builds run 51421474370](https://github.com/HaytamElbouhmidi/Bardwidth/actions/runs/51421474370):

| Check | Windows | Linux |
| --- | --- | --- |
| General unit suite | 830 passed, 0 failed | 889 passed, 0 failed |
| Required asynchronous Reader cases | 24 passed, 0 failed | 24 passed, 0 failed |
| Maximum observed Reader age | 1,505.055 ms | 1,501.728 ms |
| Formatting and Clippy | Passed | Passed |

Reader ages stayed within the unchanged 2.5-second limit. The builds also checked the packages and the updater.

### Recorded games

I recorded the sound level and movement of free games while I watched them, and the test suite replays those numbers. The [recordings](https://github.com/HaytamElbouhmidi/Bardwidth/blob/main/tests/action/README.md) contain no picture and no sound.

| Runs | Fight time read as action | Calm time read as action | Time until a fight was noticed |
| --- | --- | --- | --- |
| Five Doom runs | 94 % | 8 % | 0.8 to 4.3 seconds. Two of ten short fights were missed |
| Three duels in OpenArena | 95 % | 10 % | 0.8 to 3.5 seconds. One of nine short fights was missed |
| Six games with a soundtrack and three fights each | 98 % | 10 % | 0.8 to 4 seconds |
| One more Doom run that I kept out of the tuning | 71 % | 13 % | 2 and 7.5 seconds. One of three was missed |
| Twelve minutes of calm after fights | | 0 % | |
| Eight soundtracks without any fight | | 34 % | |

Races, menus, a puzzle, a long conversation and the results after a race were read the way they were played. The results are the same when the game is turned down by 24 decibels.

### Live runs

The complete app logic also ran beside real games on a Linux desktop, with their real sound and picture:

| Game | What Bardwidth did |
| --- | --- |
| Chocolate Doom, OpenArena, TORCS, Extreme Tux Racer, SuperTux, Chromium B.S.U., Frozen-Bubble, Armagetron, Teeworlds, Hedgewars, OpenTTD and an adventure in ScummVM | Recognized each one within about a second, without a launcher or a setting |
| Doom and an OpenArena duel | Changed to high energy music in a fight, and to relaxed music after it |
| SuperTux and Frozen-Bubble | Followed the running and jumping, and stayed calm in the puzzle |
| A terminal window | Not taken for a game |

None of these games has a launcher entry on that computer. Several of them are more than twenty years old.

### Interface

The 33 [screenshots](https://github.com/HaytamElbouhmidi/Bardwidth/blob/main/tests/ui_screenshots/manifest-0.23.0.json) and five [recordings](https://github.com/HaytamElbouhmidi/Bardwidth/blob/main/tests/ui_screenshots/motion-manifest-0.23.0.json) come from the native window with sample data.

### Updating

Every version since v0.9.0 on Windows and v0.18.0 on portable Linux copies asks for the same files that this release provides. The updater checks the download before it replaces anything, and goes back to the old version if the new one does not start.

### Not verified

- The level meters of Windows are compiled and checked by the build server, which has no sound device. They still need a check beside a running game on a physical PC, and so does pressing **Update and restart** on Windows.
- On native Wayland, a shared window does not say which program it belongs to. Bardwidth follows its picture only.
- The recorded games were played by their own demos and simple scripts.
- Text and health bar recognition is unchanged. The [v0.20.0 recognition report](https://github.com/HaytamElbouhmidi/Bardwidth/blob/main/tests/gameplay/REPORT-0.20.0.md) keeps its results and limits.

## Known limits

- Loudness and movement show how much is going on. They cannot tell a boss from an ordinary fight, or a win from a loss.
- A soundtrack that swings between very quiet and very loud can look like action while you only walk around.
- In a game that never pauses, the fight slowly becomes the usual state, and Bardwidth then reads it as **On the move** at times.
- The change to a fitting song still waits until the current song has played for a while. The next update improves that timing.
- The Windows download has no trusted publisher signature yet, so Windows may show an unknown publisher or SmartScreen warning. Bardwidth is not in the Microsoft Store.
- Copies installed through APT, DNF or pacman do not receive this version, because the original package signing key is missing. [Move such a copy to portable updates](https://github.com/HaytamElbouhmidi/Bardwidth#move-a-package-installation-to-portable-updates) to get it. Your library and settings stay.

## Install or update

To update from inside the app:

1. Open **Settings > Updates** and select **Check for updates**. Versions before v0.21.0 call this area **App updates**.
2. Select **Update and restart** when you are ready to stop playback.

This works from v0.9.0 on Windows and from v0.18.0 on portable Linux copies. Older copies need the current download once. Automatic update checks remain optional.

For a new Windows installation, extract **Bardwidth-Windows-x64-full.zip** and open **Bardwidth.exe**. Keep the extracted files together. Linux installation and migration instructions are in the [setup guide](https://github.com/HaytamElbouhmidi/Bardwidth#linux-setup).
