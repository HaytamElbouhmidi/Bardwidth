# Bardwidth music reference

Version 0.22.0. Prepared by Haytam Elbouhmidi, Mechanical Engineer.

## Why it exists

A YouTube upload can show an anime picture, use the word anime and still be a phonk edit. Bardwidth now checks each upload against known names before it counts as anime, game, film or any other category. The tables work offline. Nothing about your music is sent anywhere to use them.

## Contents

| Table | Names | Used for |
| --- | ---: | --- |
| `games.tsv` | 251,186 | Video game titles on PC, consoles and handhelds, popular or not |
| `anime.tsv` | 82,845 | Anime titles in English, Japanese and other languages, with their common spellings |
| `anime-songs.tsv` | 40,490 | Openings, endings and insert songs with their performers |
| `films.tsv` | 50,181 | Films and series from every country |
| `artists.tsv` | 60,394 | Artists with the categories they record in |

Counts exclude the two comment lines at the top of each file.

## How a name becomes proof

1. The title, uploader and video details are split into names and folded to a common spelling.
2. The longest known name wins. A distinctive title counts for more than an ordinary word such as Control or Journey.
3. A title needs a soundtrack term beside it, a known performer, or a known theme song. The word anime alone proves nothing.
4. Phonk, type beat, edit, AMV, rap, reaction and gameplay terms cancel a game, anime or film match. So does a song that fans wrote about a character.
5. A probable match without a soundtrack term is confirmed from the video's own category and tags before it plays.

## What is left out

Explicit titles are not part of any table, because automatic searches can use every name in them. A short list of artists is not suggested either. A song you add or choose yourself still plays, whatever its name.

A name shared by performers of different styles is left out too. Lucero is a country rock band and a pop singer, so the name alone proves neither.

## Sources

Every source is pinned to a commit or a checksum in [build_reference.py](https://github.com/HaytamElbouhmidi/Bardwidth/blob/main/tools/reference/build_reference.py).

| Source | Pinned version | Terms | Used in |
| --- | --- | --- | --- |
| [Anime Offline Database](https://github.com/manami-project/anime-offline-database) by manami-project | Release 2026-27, updated 2026-07-04 | ODbL 1.0 and DbCL 1.0 | `anime.tsv` |
| [AMQ Artists DB](https://github.com/xSardine/AMQ-Artists-DB) by xSardine | `1964e0f` | MIT | `anime-songs.tsv`, `artists.tsv` |
| [SteamDB dataset](https://github.com/leinstay/steamdb) by leinstay | Release 2026-12-21 | GPL-3.0 | `games.tsv` |
| [libretro database](https://github.com/libretro/libretro-database) by the libretro contributors | `f673228` | CC BY-SA 4.0 | `games.tsv` |
| [titledb](https://github.com/blawar/titledb) by Blake Warner | `d424690` | MIT | `games.tsv` |
| [Wikipedia biography dataset](https://github.com/DavidGrangier/wikipedia-biography-dataset) by Lebret, Grangier and Auli | `d0d6c78` | CC BY-SA 3.0 | `artists.tsv` |
| [Wikipedia movie data](https://github.com/prust/wikipedia-movie-data) by Peter Rust | `cef043a` | MIT, titles from Wikipedia | `films.tsv` |
| [Filming Locations of the World](https://github.com/Flightmussy/filmmap-dataset) by Flightmussy | `2e12b20` | CC0 1.0 | `films.tsv` |
| [Curated lists](https://github.com/HaytamElbouhmidi/Bardwidth/tree/main/tools/reference/curated) by Haytam Elbouhmidi | This repository | GPL-3.0-only | All tables |

`anime.tsv` is a derivative database and stays available under ODbL 1.0. `artists.tsv` stays available under CC BY-SA 4.0 because its Wikipedia source allows a later version of the same license. The other tables follow Bardwidth's GPL-3.0-only license and keep the notices in [THIRD-PARTY-NOTICES.md](https://github.com/HaytamElbouhmidi/Bardwidth/blob/main/THIRD-PARTY-NOTICES.md).

The biography dataset is described in *Neural Text Generation from Structured Data with Application to the Biography Domain*, EMNLP 2016, [arXiv 1603.07771](https://arxiv.org/abs/1603.07771).

## Sources that were not used

| Source | Reason |
| --- | --- |
| WASABI song corpus | Its terms exclude commercial use |
| agerating film database | Its terms exclude commercial use |
| Music genre datasets collected from Last.fm or Spotify | The collected data had no clear permission |
| Steam and store lists without a license file | No stated permission |

## Known limits

- The artist source describes Wikipedia as of September 2015. Newer artists come from the curated lists, so a recent or small artist can be missing.
- Games and anime released after the pinned versions are missing until the tables are rebuilt.
- Alphabets outside Latin, Japanese, Chinese and Korean are not included in the name tables. Titles in those alphabets still get their song language.
- An unknown name is not treated as a mislabeled upload. It stays out of a chosen category only until another detail proves it.
