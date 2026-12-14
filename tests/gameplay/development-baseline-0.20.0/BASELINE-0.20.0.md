# Bardwidth 0.20.0 development recognition baseline

Author: Haytam Elbouhmidi, Mechanical Engineer

## Result and scope

The current OCR and context pipeline recognized 13 of 144 frozen Menu or Planning cases exactly. It produced one false Menu result among the 121 cases outside those two classes. All 265 selected original files were downloaded, hash verified and included in the reports. There were no acquisition, decode or recognition execution failures.

This is exposed development evidence. The main and supplemental galleries were selected to cover interface families, and their labels were frozen before this replay. These results do not establish unfamiliar-game generalization. The independent 96-image corpus was not read or evaluated.

The run used native Linux release code from source checkpoint `3f60fe59620aa52f8c3f19fe04adea21319d2e9c`. The isolated evaluation commit `03f29e5f2f6085765fe4bc769e3b9a7530a0a97a` added only the reviewed replay harness, its workflow and the three development manifests. It did not modify production code.

Workflow: <https://github.com/HaytamElbouhmidi/Bardwidth/actions/runs/49182812725>

## Exact results

| Dataset | Selected originals | Menu exact | Planning exact | Abstain controls | False control results |
| --- | ---: | ---: | ---: | ---: | ---: |
| Main development | 211 | 5/85 | 7/33 | 71 | 1 |
| Supplement | 36 | 1/18 | 0/8 | 2 | 0 |
| Application controls | 18 | No Menu positives | No Planning positives | 18 | 0 |
| Combined | 265 | 6/103 | 7/41 | 91 | 1 |

The remaining 30 labeled events contain 19 Combat, three Dialogue, three Victory, two Defeat, two LowHealth and one Boss cases. Only one Victory and one Defeat matched exactly. The other 28 abstained. A separate Menu case incorrectly emitted Boss, as recorded below.

| Frozen positive layout family | Exact matches | Cases |
| --- | ---: | ---: |
| Navigation map | 0 | 20 |
| Settings or configuration | 0 | 14 |
| Shop | 0 | 14 |
| Other menu | 0 | 9 |
| Choice | 4 | 25 |
| Collection or inventory | 2 | 23 |
| Card hand | 7 | 39 |
| Tactical board | 2 | 8 |

Some cases carry two layout families. The family rows therefore overlap and must not be added into a new denominator.

## Concrete failure mechanisms

### Pause status incorrectly treated as a menu

Development case `212680-8` contains a paused event narration with only one Continue prompt over an encounter view. The Full OCR pass recognizes the centered paused status and ordinary HUD text. The old classifier treats the status itself as Menu without requiring menu controls. The original label remains Abstain.

This prompted a separate production repair requiring actual nearby navigation controls. That repair was made after this baseline. These saved predictions must not be presented as repaired-source results.

### Clear turn controls without sufficient hand geometry

Of the 34 missed Planning cases, the final Full-pass text already contains exact `end turn` in 12 cases and separate exact `end` and `turn` tokens in four cases. Eighteen other misses lack that exact control text in the Full pass. These are lexical counts, not assertions that every detected control is enabled, correctly positioned or independently corroborated.

In development case `2742830-0`, the existing parser can join the correctly recognized stacked End and Turn control. The hand text is instead merged into two wide strings. Those strings fail the requirement for three separate compact card labels. The Full context pass spends its two detail rereads on the upper quadrants, leaving the hand unrefined. Cases `2742830-2` and `2742830-5` expose the same general difficulty. The issue is corroborating layout detail, rather than an absent stacked-word parser.

Other cases retain useful control text but lose either small counters, distinct card names or their geometry. For example, the Across the Obelisk Planning cases include exact End Turn text or a counter fused to the control. The Alina of the Arena cases retain End Turn and several action or card words. These failures need bounded handling of actual interface evidence while preserving opponent-turn, resolving-turn and instruction vetoes.

### Maps require evidence beyond a phrase list

All 20 navigation maps missed. Some maps contain little useful text. The Monster Train map reports counters and a location name, while an Inscryption map reports location narration. A Griftlands map produces only one short OCR fragment. Other maps expose a Map Legend label without a unique action phrase. The images were labeled from their visible route structure and selectable destinations, not from any requirement to contain a particular title word.

Recognizing these maps requires visual layout evidence or another independently supported navigation interface signal. A loose map-word rule would not distinguish a full route-selection interface from a gameplay minimap, a road view or ordinary application graphics.

### Run configuration, stores and collections exceed existing text patterns

The settings/configuration family includes run setup and character configuration, not only audio or graphics settings. Several misses have readable controls. Development `1102190-7` retains Customize Challenge, Primary Clan, Allied Clan, Back and Submit Challenge. Development `601840-7` retains card-set and mutator options with Back and Start. Restricting this family to a graphics, audio and controls sidebar cannot cover those layouts.

Store evidence varies in quality. Development `1076200-5` retains separate Leave and Shop words plus item text and prices. Development `1075740-2` retains Hire with a price and Exit Tavern. The Slay the Spire store still mostly exposes prices, item descriptions, Leave and a card-removal service. The latter remains a useful constraint against promoting generic prices or service wording into a menu without corroborating layout evidence.

Collection misses include legible interface tabs and controls. Development `1385380-10` retains Hero Deck, Character Sheet, Equipment, Perks and Exit. Development `212680-7` merges the Upgrades, Crew and Equipment tabs into one string but retains Cargo and Accept. The first points to missing generic interface corroboration. The second also exposes grouping and recognition quality limits.

### Reward and narrative choices

Some missed choices have readable headings and action language. Development `1385380-1` retains Choose One of These Rewards and Accept the Challenge. Development `1385380-6` retains Combat Rewards, Choose One and Choose Shards, but parts of the instruction are split across lines. These examples support bounded phrase joining and independent controls. They do not justify interpreting every narrative continuation or card instruction as a menu.

Development `1385380-8` is an event-book choice interface. OCR abstains and the visual detector emits Boss. This is the second incorrect positive prediction in the baseline. Its frozen Menu label and the incorrect Boss prediction are both retained. It is distinct from the paused-status false control.

## Execution and provenance

The harness built one exact test executable and ran all three datasets serially with one RTen thread. It checked every report ID, original SHA-256, expected label and split against the corresponding frozen manifest. An independent metadata check repeated those associations and exact-match counts after artifact download.

| Item | SHA-256 |
| --- | --- |
| Main development report | `253c80e185e87cdb57b19e0e0eb9189b094ce6697fd151cb266f2eb6540db13e` |
| Supplemental report | `ca7c6dd6f0e409240d36d19d91dcf3216c1a3773939010ac10efbd1ea37a95bc` |
| Application-control report | `33d8e6d082c256e9f314498d417cce9e7e3463f312b8f3d5035797c4045f3013` |
| Exact test executable | `bb17eccd213df67e4cdf5d3301e33c9e6b4688e124b619f6cbb8a66b0667efca` |
| Downloaded artifact archive | `af79d8ee76098a61bbc6011a510ca801350bba9d2cc78283b73dfc3d78092d4a` |

The execution ledger records all relevant source hashes, the pinned detector and recognizer hashes, Rust and Cargo versions, the build command, CPU identity and per-dataset process status. The runner reported an AMD EPYC 9V45, four available logical CPUs and a release build with `RTEN_NUM_THREADS=1`.

The combined median diagnostic discovery duration was 742.499 ms, the nearest-rank 95th percentile was 1,034.216 ms and the maximum was 1,217.831 ms. These timings include sequential still-image sampling and diagnostic reporting. They do not measure live native capture, application scheduling or asynchronous Reader delivery. This replay applies no live Reader freshness test.

The original source images and model weights are excluded from the repository and report artifacts. The baseline JSON files retain every inconvenient miss and both incorrect positive predictions.
