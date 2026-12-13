# Steam tag coverage tools

Version 0.14.0. Built by Haytam Elbouhmidi, Mechanical Engineer.

I use this audit to keep three separate questions visible.

1. Does an authorized SteamDB observation contain the first 50 ranks for each expected Steam tag, with player counts and source AppIDs?
2. Can Bardwidth resolve those exact titles and select a bundled genre profile?
3. Has actual gameplay recognition been verified?

The first question needs chart evidence. The second is exercised through the shipped Rust modules. This tool does not test the third question. A metadata match cannot establish that health, combat, traversal or a music transition was recognized in a real game.

## Current evidence

The checked in observation file contains the publicly retrieved Action, Horror and Racing charts. Only ranks 1 through 50 contribute to the top 50 audit. Additional observed rows are retained for provenance.

The source response did not expose a precise chart update time. The collection timestamp records when the observation was saved. It does not make the player counts current at the time of a later audit. Numeric AppIDs were not present in the rendered chart text. Exact names matched against primary Steam Store responses can be recorded as `steam_store_exact_title`. They remain distinguishable from numeric IDs supplied by an authorized chart export.

The baseline has 429 expected tags and only three observed tag charts. The JSON and Markdown reports list every missing tag and rank. No global chart is substituted for a missing tag chart.

## Source access

SteamDB's [FAQ](https://steamdb.info/faq/) prohibits automated scraping and crawling. A direct chart request returned HTTP 403. I stopped those requests and did not attempt a challenge bypass. There is no SteamDB downloader in this tool.

`import-charts` accepts an authorized local export. It never performs network requests. The export must retain the tag ID, exact source URL, current player count, per-tag rank and collection time. Source update time must be null when it is unknown. A timestamp without a timezone is rejected.

The optional network commands contact Valve's public Steam Store with an identified user agent. They read the current robots policy, use request timeouts and response size limits, and stop on access errors. Each metadata or search invocation is limited to 25 explicit AppIDs or titles. There are no retries or unbounded catalog crawls.

Primary metadata sources are:

- [Valve's English tag inventory](https://store.steampowered.com/tagdata/populartags/english)
- Steam Store search results for exact title candidates
- Steam Store appdetails responses for AppID, title and application type
- Public Steam Store app pages for ordered community tags when the page exposes them

Store tags and names do not provide SteamDB player rankings. The source URL, collection time and response SHA-256 are retained for each Store record. An unavailable or gated page remains incomplete.

The older bundled catalog comes from the MIT licensed FronkonGames Steam Games Dataset at the commit documented in `THIRD-PARTY-NOTICES.md`. A match against that historical catalog is reported as bundled metadata, not current primary-source verification.

## Reproduce the checked in audit

Run these commands from the repository root.

```bash
cargo build --manifest-path tools/coverage/Cargo.toml --locked
python -m unittest discover -s tools/coverage -p 'test_*.py'
python tools/coverage/coverage.py audit \
  --charts data/coverage/chart_observations.json \
  --inventory data/coverage/steam_tag_inventory.json \
  --report data/coverage/audit.json \
  --markdown data/coverage/AUDIT.md
```

The Rust probe includes the actual `game_titles`, `steam_catalog`, `steam_tags` and `profile` modules. It does not open audio devices, capture windows, or access the network. The audit process requires its explicitly supplied executable path or the default local debug build.

`metadata_available_rows` includes profiles resolved through a bundled exact title even when the external chart AppID is still unresolved. The unresolved rank list remains visible so those two measures cannot be mistaken for each other. `specific_genre_rows` counts a profile whose genre is more specific than `Auto`. Neither count means that gameplay was tested.

Current snapshot coverage requires all expected tags, all required ranks, resolved AppIDs, a source update time no older than 15 minutes, a source update window at most 10 minutes wide, and a tag inventory collected within 24 hours. These are explicit engineering audit thresholds. Historical imports still report their rank and identity completeness without being called current.

## Import an authorized export

The smallest valid import has this shape. Values shown here are synthetic schema examples.

```json
{
  "schema_version": 1,
  "charts": [
    {
      "tag_id": 19,
      "tag_name": "Action",
      "metric": "current_concurrent_players",
      "source_url": "https://steamdb.info/charts/?tagid=19",
      "collected_at": "2026-12-13T00:00:00Z",
      "source_updated_at": null,
      "source_exhausted": false,
      "rows": [
        {
          "rank": 1,
          "appid": 123,
          "appid_resolution": "steamdb_export",
          "name": "Synthetic schema example",
          "current_players": 100
        }
      ]
    }
  ]
}
```

```bash
python tools/coverage/coverage.py import-charts permitted-export.json validated-export.json
```

The importer rejects global chart URLs, a tag URL that differs from `tag_id`, peak-count metrics, duplicate ranks, duplicate AppIDs, negative counts and player counts that rise as rank falls. Gaps are permitted in a partial observation and explicitly listed by the audit. A chart with fewer than 50 rows stays incomplete unless `source_exhausted` is true and `source_exhausted_evidence` explains a verified total. A false or missing claim never fills ranks.

## Verify and update primary metadata

```bash
python tools/coverage/coverage.py fetch-inventory data/coverage/steam_tag_inventory.json
python tools/coverage/coverage.py search-store --names titles.json --output store-searches.json
python tools/coverage/coverage.py fetch-store --appids 730,570 --output store-metadata.json
python tools/coverage/coverage.py enrich-charts \
  --charts permitted-export.json \
  --store store-metadata.json \
  --output enriched-export.json
python tools/coverage/coverage.py apply-store store-metadata.json
```

`titles.json` is a JSON array with at most 25 exact titles. Search results supply candidates. They do not resolve chart identities until appdetails verifies one unambiguous normalized title. A search does not silently select its first result.

`apply-store` only writes the two supplemental TSV files. It requires Steam's application type to be `game`, excludes unknown tag IDs, limits profiles to 20 ordered tags, keeps the tables sorted and stops on a conflicting exact title. New titles come from the primary Store name. Existing base-table identities are retained. Wallpaper Animator is explicitly excluded because its [Store page](https://store.steampowered.com/app/4484970/) describes desktop wallpaper software even though appdetails reports `game`. The reported chart rank is preserved. Run the audit and the normal Rust tests after updating the tables.

An access error preserves completed cache entries and stops the command. Existing metadata records are not refreshed implicitly. Use a new output path when a fresh collection is intended. Never use another access route to bypass a denied source.
