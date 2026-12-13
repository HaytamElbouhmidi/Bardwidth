# Bardwidth music source review

Version 0.14.0  
Haytam Elbouhmidi, Mechanical Engineer  
Reviewed 12 December 2026

## Result

I added a reviewed catalog of 27 official YouTube releases. It gives the video game and anime categories a starting set even when a song title has no soundtrack keywords. It also provides a bounded set for the separate streaming-safe preference.

| Release group | Total | Video game category | Anime category | Streaming-safe approval |
| --- | ---: | ---: | ---: | ---: |
| GameChops game remixes and covers | 17 | 17 | 0 | 17 |
| NCS singles | 4 | 0 | 0 | 4 |
| Official YOASOBI and Kenshi Yonezu anime songs | 6 | 0 | 6 | 0 |
| Total | 27 | 17 | 6 | 21 |

The intersection of streaming-safe and YouTube game music contains 17 releases. The catalog is a starting set, not a claim of full provider or soundtrack coverage. Six anime seeds alone do not provide an unlimited rotation under the recent-song exclusion rule. Continued variety also depends on eligible discovery results.

## Permission decisions

I use the exact official video ID, a per-release approval flag and a reviewed provider policy. An edited title, artist, genre, copied provenance object, source channel name or search query cannot grant streaming permission. Observed channel IDs are retained as source metadata only. A missing catalog match fails closed.

[GameChops Creator Use Policy](https://gamechops.com/about/) permits creator videos, livestreams and VODs with song, performer, original composer and release-page credit. It excludes uses such as advertisements, branded content, standalone compilations and film, game or paid-app synchronization. The permission concerns the recording. Underlying composition claims can still occur. I excluded the titles and series listed in its current Content ID caution list from this starting set.

[NCS terms](https://ncs.io/usage-policy/terms), updated 4 December 2026, permit independent creators to use its music in their own platform videos and streams with track credits. Standalone music uploads, music-player streams and other business or media uses fall outside that permission. NCS may withdraw permission and does not guarantee that automated claims will never occur. The [plain-language usage policy](https://ncs.io/usage-policy) supplements those terms.

Streaming-safe describes this reviewed creator-use filter. It is not a public-domain label or a guarantee against Content ID claims. Users still need to follow the linked provider terms and publish the supplied credits. These policies can change after this review date.

The six anime entries establish category identity only. Their artist pages connect a particular music video to a named anime. They have no reviewed streaming permission and remain excluded when streaming-safe is enabled. Unknown local files are also excluded from streaming-safe because a local filename does not establish redistribution rights. Local files remain eligible for the separate YouTube game music preference.

## Source evidence and persistence

`data/music-sources-0.14.0.json` contains only factual release metadata, official links, editorial selection tags and permission decisions. It contains no audio, artwork or copied publisher pages. Each reviewed video ID is linked or embedded by the corresponding official release page below.

`Track.music_provenance` stores the observed channel ID and a canonical release proof with the release URL, policy URL when present, review date, catalog version, provider and original game or anime. New fields use serde defaults so older saved libraries still load. Permission is recomputed from the compiled catalog and actual video ID. Serialized proof is useful for review but is never an authorization source.

Mood and energy are editorial matching tags informed by release descriptions. They are separate from permission and category evidence. Unknown duration remains zero rather than an invented runtime. These sources are individual song releases, with the usual live, duration and download limits still applied by the playback and discovery paths.

## Integration contract

| API | Behavior |
| --- | --- |
| `streaming_allowed(&Track)` | Requires an exact reviewed video, its explicit release approval and its approved provider policy |
| `youtube_game_music(&Track)` | Allows local files, reviewed game releases and the existing metadata-based game soundtrack classifier |
| `stream_credit(&Track)` | Returns canonical approved credits and the provider policy link |
| `reviewed_category(&Track)` | Returns an exact catalog category without invoking the broader classifier |
| `curated_candidates(stream_safe, youtube_game_only)` | Returns reviewed candidates passing the requested new filters, or none if both are off |
| `curated_category_candidates(MusicCategory)` | Returns exact reviewed game or anime category seeds independently of the new filter flags |
| `record_source(&mut Track, channel_id)` | Preserves a valid observed channel ID and refreshes the canonical release proof |
| `discovery_query(query, stream_safe, youtube_game_only)` | Adds a bounded source-focused search hint without granting category or permission |

Game soundtrack classification can also use explicit soundtrack metadata outside this catalog. That category decision is deliberately separate from streaming permission. A broadly classified game soundtrack with an unknown release ID can pass the game music preference and still fail streaming-safe.

The category classifier calls `reviewed_category` through a thin hook. The lookup only reads the catalog, so it does not call the classifier recursively. This lets titles such as Underworld, Pallet Town and KICK BACK retain their reviewed category when their display labels do not name a soundtrack.

## Official release evidence

| Song | Performer | Category source | Official release page | Exact video ID |
| --- | --- | --- | --- | --- |
| Dark World | Lufus | The Legend of Zelda: A Link to the Past | [GameChops](https://gamechops.com/dark-world-zelda-edm/) | `aOHtkRfdilY` |
| Underworld | Coffee Date | The Legend of Zelda | [GameChops](https://gamechops.com/underworld-zelda-chill-lofi/) | `qLV8PAZmdWk` |
| Dire Dire Docks | Super Lofi 64 | Super Mario 64 | [GameChops](https://gamechops.com/dire-dire-docks-lofi/) | `EA0y_h7D_Vc` |
| Diddy Kong Racing Lofi | Snore Lax | Diddy Kong Racing | [GameChops](https://gamechops.com/diddy-kong-racing-lofi/) | `AGqA4sbGb9A` |
| Sheik's Song (lofi) | Shopan and The Deku Trio | The Legend of Zelda: Ocarina of Time | [GameChops](https://gamechops.com/sheiks-song-lofi-mix/) | `yoypPW2CvYU` |
| Pokémon Center Jazz | The Deku Trio | Pokémon | [GameChops](https://gamechops.com/pokemon-center-jazz/) | `olmX4bA3wzA` |
| Pallet Town | Super Lofi 64 | Pokémon Red and Blue | [GameChops](https://gamechops.com/pallet-town-pokemon-lofi/) | `JDVqD9fPb-w` |
| National Park Jazz | Christina Sochor's Trio | Pokémon Gold and Silver | [GameChops](https://gamechops.com/national-park-jazz/) | `dYFK1cPBBaY` |
| Green Hill Zone | Funk Fiction | Sonic the Hedgehog | [GameChops](https://gamechops.com/green-hill-zone-future-funk-cover/) | `oNpuXnRuSHM` |
| Chemical Plant Funk! | Jemma Heigis and Dj Cutman | Sonic the Hedgehog 2 | [GameChops](https://gamechops.com/chemical-plant-funk/) | `X4e6M7CsMZc` |
| Planet Wisp | Coffee Date and Tune In With Chewie | Sonic Colors | [GameChops](https://gamechops.com/planet-wisp-sonic-acoustic-lofi/) | `84qackopOs8` |
| Angel Island Zone | Funk Fiction | Sonic the Hedgehog 3 | [GameChops](https://gamechops.com/angel-island-zone-sonic-future-funk/) | `nn-c1_ATMGo` |
| Coconut Mall | Super Lofi 64 | Mario Kart Wii | [GameChops](https://gamechops.com/coconut-mall-mario-kart-lofi/) | `cgdLPxkes_4` |
| Funk on the Docks | Jered Jones, featuring Lonny Blank | Super Mario 64 | [GameChops](https://gamechops.com/funk-on-the-dire-docks-mario/) | `zw47bBgqhIs` |
| Bob-omb Battlefield | Christina Sochor's Trio | Super Mario 64 | [GameChops](https://gamechops.com/bob-omb-battlefield/) | `NLLN_uvyRbc` |
| Maple Treeway | Coffee Date | Mario Kart Wii | [GameChops](https://gamechops.com/maple-treeway-mario-kart-lofi/) | `dqwSa7jN0l0` |
| Green Hill Emo | Tune In With Chewie | Sonic the Hedgehog | [GameChops](https://gamechops.com/green-hill-emo/) | `eI2O6Yu_p20` |
| Royalty | Egzod, Maestro Chives, Neoni | General music | [NCS](https://ncs.io/royalty) | `C5fLxtJH2Qs` |
| Invincible | DEAF KEV | General music | [NCS](https://ncs.io/invincible) | `J2X5mJ3HDYE` |
| Feel Good | Syn Cole | General music | [NCS](https://ncs.io/feelgood) | `q1ULJ92aldE` |
| Heroes Tonight (feat. Johnning) | Janji, Johnning | General music | [NCS](https://ncs.io/ht) | `3nQNiWdeH2Q` |
| Idol | YOASOBI | Oshi no Ko | [YOASOBI](https://www.yoasobi-music.jp/news/551361) | `ZRtdQ81jPUQ` |
| KICK BACK | Kenshi Yonezu | Chainsaw Man | [REISSUE RECORDS](https://reissuerecords.net/2022/10/25/kick-back_mv/) | `M2cckDmNLMI` |
| Peace Sign | Kenshi Yonezu | My Hero Academia | [REISSUE RECORDS](https://reissuerecords.net/2017/06/02/new-single%E3%80%8C%E3%83%94%E3%83%BC%E3%82%B9%E3%82%B5%E3%82%A4%E3%83%B3%E3%80%8D2017-6-21-%E7%99%BA%E5%A3%B2%E6%B1%BA%E5%AE%9A/) | `9aJVr5tTTWk` |
| Plazma | Kenshi Yonezu | Mobile Suit Gundam GQuuuuuuX Beginning | [REISSUE RECORDS](https://reissuerecords.net/2025/01/21/plazma_mv/) | `fp3F6TqBsAU` |
| BOW AND ARROW | Kenshi Yonezu | Medalist | [REISSUE RECORDS](https://reissuerecords.net/2025/03/05/bowandarrow_mv/) | `M-Eyhjkepy0` |
| Spirits of the Sea | Kenshi Yonezu | Children of the Sea | [REISSUE RECORDS](https://reissuerecords.net/2021/09/28/%E3%80%8C%E6%B5%B7%E3%81%AE%E5%B9%BD%E9%9C%8A%E3%80%8Dmv1%E5%84%84%E5%9B%9E%E5%86%8D%E7%94%9F%E7%AA%81%E7%A0%B4/) | `1s84rIhPuhk` |

## Validation

Focused policy tests passed on the shared Linux build on 12 December 2026: 8 passed, 0 failed and 0 ignored. Command: `bash /workspace/scratch/feeb8fb2124e/run-bardwidth-check.sh test music_policy -- --nocapture`. The test cases cover unknown uploads with spoofed provider names, copied proof, edited display metadata, canonical credits, old library migration, local-file behavior, exact category identity, game soundtrack metadata without permission and bounded query/channel handling.

The completed discovery suite passed 15 tests with 1 live-network test intentionally ignored. Its source metadata extraction test passed, confirming that a valid observed channel ID is preserved, an unknown upload cannot inherit provider approval from its channel name, and a known anime ID gains category evidence without streaming permission. A result-order test rejects the first 24 unrelated rows and keeps matching anime rows later in the bounded 72-row response.

### Live discovery check

The former flat YouTube Music song-row parser discarded artist, album and duration information in the pinned yt-dlp version. Discovery now reads ordinary video-search metadata, preserves a bounded description, and applies the selected playback filters before keeping up to 24 results. The short-duration search bucket prevents hour-long compilations from occupying the front of the result set. Its current filter value came from YouTube's own Videos and Under 3 minutes menu. The separate automatic playback limit remains 15 minutes for saved tracks and imported metadata. Manual imports retain their existing behavior.

An early live check with the broad query returned 24 candidates and no eligible game soundtrack. An identical repeat returned 3 eligible game songs, demonstrating that one search batch is not a reliable source of starting music. After the duration and filter-order corrections, the full application's `public_game_and_anime_searches_find_eligible_music` check passed:

| Selected category | Returned songs | Accepted by the same category classifier |
| --- | ---: | ---: |
| Video game music | 8 | 8 |
| Anime music | 17 | 17 |

The two metadata requests completed in 18.69 seconds. No audio was requested by this check. These are observed results from one live run, not a promise of fixed search counts or permanent video availability.

Startup can try up to three bounded searches when one batch is empty. Reviewed category choices remain available when discovery rotates its cache. A playback regression supplies four consecutive unrelated 24-song batches and confirms that the combined game and anime filters still have five eligible queued choices. The source, dislikes, liked-only setting and streaming permissions continue to apply.

This review establishes source identity and documented use conditions. Live download and decoder success for every catalog entry have not been verified on this host. Restricted YouTube responses here are reported as a validation limit, not treated as proof that a source can play on every installation.

## Maintenance

For a new reviewed entry, I require an official release page that names the work and links the exact video. Streaming approval also requires current provider terms that cover the intended creator use. I record both facts independently, leave category-only releases unapproved, update the review date and catalog version, and run the policy tests. Unknown or revoked permissions remain excluded until reviewed again.
