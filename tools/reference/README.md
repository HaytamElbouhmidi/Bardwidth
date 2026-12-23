# Music reference builder

Bardwidth v0.22.0. Author: Haytam Elbouhmidi

This script turns the pinned open sources into the five tables in `data/reference`. Run it only to refresh the tables. The app never downloads them.

## Build the tables

You need Python 3.11 or newer, Git, about 2 GB of free space and two English word lists. On Ubuntu they are the `wamerican` and `wbritish` packages.

```bash
python3 tools/reference/build_reference.py --cache /tmp/bardwidth-reference
```

The first run downloads the sources into the cache folder. Later runs reuse it and take about a minute. The same inputs always give the same tables.

## Change what it knows

| File | Use it to |
| --- | --- |
| `curated/artists.txt` | Add an artist, or correct the category, energy or language of one |
| `curated/composers.txt` | Add game, anime and film composers |
| `curated/titles.txt` | Add titles and short names, or mark a name as ordinary or distinctive |
| `curated/japanese.txt` | Add the Japanese name of a performer or an anime song |
| `curated/not-suggested.txt` | List artists the app should not look up on its own |

Curated entries win over every downloaded source.

## Check a change

Put one upload per line in a text file, with the title, a tab and the channel name. This prints how each one is read:

```bash
BARDWIDTH_TITLES=titles.txt cargo test music_evidence::tests::report -- --ignored --nocapture
```

The live review searches YouTube in every category and writes one line for each upload, with the decision, what the title proves and why it was left out:

```bash
BARDWIDTH_MUSIC_REPORT=uploads.tsv cargo test public_uploads_must_prove_their_category -- --ignored --nocapture
```

Set `BARDWIDTH_MUSIC_SEED` to another number to look up other names. After changing a rule, judge the saved uploads again without contacting YouTube. The result is written beside the report as `uploads.again.tsv`:

```bash
BARDWIDTH_MUSIC_REVIEW=uploads.tsv cargo test saved_uploads_can_be_judged_again -- --ignored
```

Then run the regular tests:

```bash
cargo test music_reference
cargo test music_evidence
```

## Update a source

Change its commit or release and checksum at the top of `build_reference.py`, rebuild, review the difference and update the versions in `data/reference/SOURCES.md`.

`key` in the script and `key` in `src/music_reference.rs` must fold names the same way. A test compares both sides through the generated tables.
