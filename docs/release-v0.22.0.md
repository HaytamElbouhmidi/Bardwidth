# Bardwidth v0.22.0

Author: Haytam Elbouhmidi, Mechanical Engineer

This update makes Bardwidth pickier about YouTube uploads, adds a song language choice, and gives the player a new look with a live sound display, search, media keys and Undo. Your library, likes, playlists, themes and settings carry forward.

## Music that belongs in its category

Earlier versions trusted words such as anime in a title, tag or description. An upload with an anime picture could play as anime music even when it was phonk or rap. Every upload now needs proof.

Bardwidth compares the title, channel and video details with offline lists of names. They hold small and older titles as well as the famous ones, and many appear under several spellings.

| List | Names |
| --- | ---: |
| Video games | 251,189 |
| Anime titles | 82,845 |
| Anime openings, endings and insert songs | 40,490 |
| Films and series from every country | 50,181 |
| Artists in every category | 60,394 |

- A known title needs a soundtrack term, a known performer or a known theme song beside it.
- Phonk edits, type beats, AMVs, reactions and gameplay clips no longer count as game, anime or film music. Neither do songs that fans write about a character.
- Official uploads are found under the names performers use, including Japanese titles such as 廻廻奇譚 or アイドル.
- The same check covers every category, including rock, rap, pop, electronic, jazz and classical.
- Automatic searches now use real names from the lists instead of a general phrase such as anime music. Famous names, lesser known ones and small or older ones take turns.
- An unknown name is not treated as a mislabeled upload. It stays out of a category you selected until another detail proves it.

The [reference record](https://github.com/HaytamElbouhmidi/Bardwidth/blob/main/data/reference/SOURCES.md) lists every source, its license, its date and its limits.

## Choose your song languages

Select **Song language** below **Music source** on any page, or open **Library > Music filters > Song language**. Choose **Any language**, **Only these** or **All except these**, then select from 35 languages or language groups. With **Any language**, searches favor English and the languages of songs you like. One in four looks further.

Bardwidth reads the language from the title first. When the title says nothing, it checks the language YouTube reports for the audio while the song loads, so an unwanted version is replaced before you hear it. Instrumentals and songs without a reported language can still play. Your files, liked songs and songs you choose yourself are never held back.

## Fix a wrong song in one step

**Not right?** on **Now playing** marks an upload as the wrong music, stops its language, skips that kind of version or blocks its channel. **Undo** appears for a few seconds after each choice, and after a dislike or a removal.

**Library > Music filters** also gains:

- **Skip these versions** for fan edits and non-music videos, altered speed versions, covers, remixes and live performances. The first three start enabled. A translation by somebody else, such as a Hindi version of an anime opening, counts as a cover unless you asked for its language.
- **Block words and channels** with a list you can edit.

## A new player

- **Now playing** shows larger artwork, where the song comes from, its language and tempo, and the reason it was chosen.
- A live sound display measures the music that is playing, from 45 Hz to 15 kHz.
- The timeline shows the loudness of the song once it has been read. Hover it to see the time before you jump.
- The game energy choice is one control: Auto, Calm, Steady or Intense.
- Lists show a moving mark beside the playing song. A record turns when a file has no cover.
- Settings and filters use switches, chips and choices that slide between states. Headings are bold, and green is kept for actions and states.
- Japanese, Chinese and Korean titles now show their characters instead of empty boxes when your system has a matching font.

Motion stops while Bardwidth is behind another window, minimized or paused, and **Interface animations** turns all of it off.

## Easier to use

- **Search** from every page. It finds songs in your library as you type and asks YouTube when you press **Enter**. Paste a YouTube link to find that song without typing its title.
- **Media keys** work while a game has the focus, with song details in the Windows media overlay and in Linux desktops through MPRIS.
- **Previous**, and **Queue > Recently played**.
- Keyboard shortcuts for playback, volume, search and pages. Press **F1** to see them.
- **Library** can be sorted by title, artist, energy, tempo or length, and filtered to liked songs, files or YouTube.
- Double-click a song to play it. Right-click it for the same menu as **More**.
- Mute with one click, and change the volume with the pointer wheel.
- Messages appear above the player instead of moving the page.
- The window opens at the size it had when you closed it, and dialogs fit their content.
- When a filter blocks a song you chose, Bardwidth says which one.

## Validation

Native validation at source `8bb486227b024961e0d18b39d776c0c00ed57265` passed in [Desktop builds run 51227386949](https://github.com/HaytamElbouhmidi/Bardwidth/actions/runs/51227386949):

| Check | Windows | Linux |
| --- | --- | --- |
| General unit suite | 809 passed, 0 failed | 867 passed, 0 failed |
| Required asynchronous Reader cases | 24 passed, 0 failed | 24 passed, 0 failed |
| Supplied-frame Reader observations | 48 | 48 |
| Maximum observed Reader age | 1,379.108 ms | 750.679 ms |
| Formatting and Clippy | Passed | Passed |

Reader ages stayed within the unchanged 2.5-second limit. The builds also checked the packages, the updater, the Windows media overlay and media keys, and a live YouTube search.

### Mislabeled uploads

The live review searches YouTube in every category and records each decision. The final run judged 2,142 uploads from 90 searches. It accepted 1,189 and rejected 953.

Both versions then judged the same 670 uploads from 29 anime and game music searches:

| | v0.21.0 | v0.22.0 |
| --- | ---: | ---: |
| Uploads accepted | 128 | 259 |
| Top lists, quizzes, fan videos, raps, phonk and covers among those 128 | 73 | 0 |

Version 0.22.0 also leaves out two good uploads that v0.21.0 accepted. Its rules were improved with this sample, so a fresh one shows better what to expect. [Run 51223998343](https://github.com/HaytamElbouhmidi/Bardwidth/actions/runs/51223998343) accepted 779 uploads that no earlier sample contained, across every category:

| Result | Uploads | Share |
| --- | ---: | ---: |
| Right music in a fitting category | 713 | 92% |
| Wrong recording, such as an interview, a cover or another song with the same name | 31 | 4% |
| Right performer in a style that does not fit, because the source lists it | 35 | 4% |

The final rules correct 17 of those 66. Uploads were checked by title, channel and description, not by listening to each one. Mistakes are therefore rarer than before, not gone. **Not right?** removes the ones that remain.

### Speed

The [controlled resource workload](https://github.com/HaytamElbouhmidi/Bardwidth/blob/main/tests/resources/results-0.22.0.json) picks from 5,000 songs. Choosing one song had an 11.409 ms median and a 12.349 ms 95th percentile. A five-song preview had an 18.473 ms median and a 22.612 ms 95th percentile. These times exclude screen capture, network delivery and audio output, and do not describe gameplay frame rates.

### Interface

The 32 [screenshots](https://github.com/HaytamElbouhmidi/Bardwidth/blob/main/tests/ui_screenshots/manifest-0.22.0.json) and four [recordings](https://github.com/HaytamElbouhmidi/Bardwidth/blob/main/tests/ui_screenshots/motion-manifest-0.22.0.json) come from the native window with sample data. Tests cover the 960 by 600 minimum window, keyboard focus, both themes, custom accents, and animations on and off.

### Updating

Before publication, the official v0.21.0 Linux build updated itself to this version with **Update and restart**, using a local copy of the release page. It reopened with all 5,000 sample songs, the queue, filters, theme and volume kept, and then reported that it was up to date.

On Windows, the build server unpacked both ZIP files with the update code that v0.21.0 uses, and the smaller one with the v0.13 code. Versions 0.9.0 through 0.13.0 share that code.

### Not verified

- YouTube asked the build server to sign in when it opened a single video link, so that check did not pass there. The live search did.
- Playback beside a running game on a physical PC still needs a check. So does pressing **Update and restart** on one that runs Windows.
- Game and scene recognition is unchanged. The [v0.20.0 recognition report](https://github.com/HaytamElbouhmidi/Bardwidth/blob/main/tests/gameplay/REPORT-0.20.0.md) keeps its results and limits.

## Known limits

- The artist source describes Wikipedia as of September 2015, extended with a curated list. A recent or small artist can be missing.
- YouTube does not report a language for every video. A song without one can still play.
- An opening theme on its own usually plays in Japanese. It counts as Japanese unless its title or audio says otherwise.
- The Windows download has no trusted publisher signature yet, so Windows may show an unknown publisher or SmartScreen warning. Bardwidth is not in the Microsoft Store.
- Copies installed through APT, DNF or pacman do not receive this version, because the original package signing key is missing. [Move such a copy to portable updates](https://github.com/HaytamElbouhmidi/Bardwidth#move-a-package-installation-to-portable-updates) to get it. Your library and settings stay.

## Install or update

To update from inside the app:

1. Open **Settings > Updates** and select **Check for updates**. Versions before v0.21.0 call this area **App updates**.
2. Select **Update and restart** when you are ready to stop playback.

This works from v0.9.0 on Windows and from v0.18.0 on portable Linux copies. Older copies need the current download once. Automatic update checks remain optional.

For a new Windows installation, extract **Bardwidth-Windows-x64-full.zip** and open **Bardwidth.exe**. Keep the extracted files together. Linux installation and migration instructions are in the [setup guide](https://github.com/HaytamElbouhmidi/Bardwidth#linux-setup).
