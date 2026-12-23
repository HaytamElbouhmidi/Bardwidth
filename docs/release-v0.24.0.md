# Bardwidth v0.24.0

Author: Haytam Elbouhmidi, Mechanical Engineer

This update gives every song its time and lets the music follow a fight without cutting songs off. Your library, likes, playlists, themes, rules and settings carry forward.

## Every song gets its time

A new match could replace a song after 7 seconds in earlier versions, and a fight after 25 seconds. Now you decide.

**Game sync > Every song plays at least** offers **30 seconds**, **1 minute**, **2 minutes** and **The whole song**. One minute is the default. Bardwidth never changes a song by itself before that time is over, whatever happens in your game. Only the time you really heard counts. **Next**, a song you pick and your other choices still work at once.

- A song whose energy fits stays. A slightly better mood is no reason to interrupt it any more.
- A song with less than 25 seconds left plays to its end, and the next one fits the moment.
- **Resume last song** starts a song again when only its last seconds were left.
- Jingles under 45 seconds play by themselves only when nothing longer fits.

## The music still keeps up

- **Softer in quiet moments.** When a fight is over, a powerful song gets a little softer and less bright over three seconds and goes on. It opens up again within a second when the next fight begins. You can turn this off below the choice above.
- **A strong song waits for the next fight**, at least 45 seconds. In a game whose fights come back after a short walk, it waits longer, up to two minutes.
- **A song that starts by itself in the middle of a fight** skips a long quiet introduction. A song you pick starts at its beginning.
- **Bardwidth prepares two songs ahead of time**, the next one and one for the opposite kind of moment. A change no longer waits for a file to be read.
- A game that has only just started gets an upbeat song, which is close to whatever comes next.

I replayed an hour with each of three recorded games through the complete rules, with 120 songs of three and a half minutes:

| Recording | Changes in the middle of a song | Fight time with strong music | Shortest play |
| --- | --- | --- | --- |
| Doom | 49 before, 4 now | 83 % before, 94 % now | 25 seconds before, 60 now |
| Duel in OpenArena | 84 before, 6 now | 72 % before, 91 % now | 25 seconds before, 60 now |
| Walking under a soundtrack, with fights | 80 before, 15 now | 83 % before, 88 % now | 25 seconds before, 64 now |

"Before" is v0.23.0. The test suite repeats this hour with every build. Another test plays an hour of random moments with each of the four choices and fails if a single song gets less than its time.

## Bardwidth listens to your songs

Matching a game only works when Bardwidth knows how energetic a song is. It used to guess from the tempo and genre tags, and most files have neither.

Now it listens. One minute of each of your files is read once in the background, slowly and at the lowest priority, and even slower while a game runs. YouTube songs are measured while they load. Your own edits and a recognized mood tag always count first. **Library** shows how many songs are still waiting. Everything stays on your computer.

My test folder holds 127 free songs from games. Before, every one of them counted as upbeat, so a fight and a quiet walk got the same music. Now 31 are relaxed, 53 upbeat and 43 high energy.

## Other improvements

- **A bar on a still screen is not a boss.** When a picture stands still without a sound for ten seconds, a red bar in it no longer counts as a fight. The last screen of Doom was read as a boss for minutes before.
- **Less work for your computer.** With 5,000 songs, choosing upcoming music took about 43 % of one processor core on my test machine while a song played. It now takes about 2 %.
- The problem report names the time every song plays at least, whether a strong song is softer right now, and how many songs are not measured yet. It still contains no song names.

## Validation

Native validation at source `d8493114ae5ceb02490d996892208ead2387c28f` passed in [Desktop builds run 51440429070](https://github.com/HaytamElbouhmidi/Bardwidth/actions/runs/51440429070):

| Check | Windows | Linux |
| --- | --- | --- |
| General unit suite | 854 passed, 0 failed | 913 passed, 0 failed |
| Required asynchronous Reader cases | 24 passed, 0 failed | 24 passed, 0 failed |
| Maximum observed Reader age | 1,755.080 ms | 1,501.997 ms |
| Formatting and Clippy | Passed | Passed |

Reader ages stayed within the unchanged 2.5-second limit. The builds also checked the packages and the updater.

### Live runs

The complete app logic ran beside real games on a Linux desktop, with their real sound and picture and with real playback:

| Game | What Bardwidth did |
| --- | --- |
| Duel in OpenArena, five minutes | One change in the middle of a song, right after it had its minute. The strong song then stayed for every later fight and got softer in each of the six pauses between them |
| Doom, its demo and the still screen after it | An upbeat song first, then strong music once that song had its minute and the next fight lasted five seconds. The song got softer when the demo ended, and the last screen no longer counted as a boss |
| SuperTux, 90 seconds | The upbeat song stayed for all the running and jumping |

### Interface

The 34 [screenshots](https://github.com/HaytamElbouhmidi/Bardwidth/blob/main/tests/ui_screenshots/manifest-0.24.0.json) and five [recordings](https://github.com/HaytamElbouhmidi/Bardwidth/blob/main/tests/ui_screenshots/motion-manifest-0.24.0.json) come from the native window with sample data.

### Not verified

- Nobody has judged the softer playback and the later start of a song by ear yet. The tests check the sound levels and the positions.
- The level meters of Windows still need a check beside a running game on a physical PC, and so does pressing **Update and restart** on Windows.
- The recorded games were played by their own demos and simple scripts.
- YouTube asked the build server to sign in when it opened a single video link, as in earlier builds, so that check did not pass there. The live search did.

## Known limits

- When a fight begins right after a relaxed song has started, the fight has relaxed music until the song had its time. Choose **30 seconds** if you want the music to follow your game more closely.
- How energetic a song is comes from its sound. A quiet song with a dramatic mood can still count as relaxed. **More > Edit song details** lets you correct it, and your choice stays.
- A small library repeats less energetic songs sooner than it repeats the same strong song.
- The limits of the activity reading in the [v0.23.0 release record](https://github.com/HaytamElbouhmidi/Bardwidth/blob/main/docs/release-v0.23.0.md) are unchanged.
- The Windows download has no trusted publisher signature yet, so Windows may show an unknown publisher or SmartScreen warning. Bardwidth is not in the Microsoft Store.
- Copies installed through APT, DNF or pacman do not receive this version, because the original package signing key is missing. [Move such a copy to portable updates](https://github.com/HaytamElbouhmidi/Bardwidth#move-a-package-installation-to-portable-updates) to get it. Your library and settings stay.

## Install or update

To update from inside the app:

1. Open **Settings > Updates** and select **Check for updates**. Versions before v0.21.0 call this area **App updates**.
2. Select **Update and restart** when you are ready to stop playback.

This works from v0.9.0 on Windows and from v0.18.0 on portable Linux copies. Older copies need the current download once. Automatic update checks remain optional.

For a new Windows installation, extract **Bardwidth-Windows-x64-full.zip** and open **Bardwidth.exe**. Keep the extracted files together. Linux installation and migration instructions are in the [setup guide](https://github.com/HaytamElbouhmidi/Bardwidth#linux-setup).
