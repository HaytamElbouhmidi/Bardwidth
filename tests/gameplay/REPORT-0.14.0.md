# Recognition evaluation report

Version 0.14.0  
Haytam Elbouhmidi, Mechanical Engineer  
Evaluation date: December 12, 2026

## Finding

The built-in detector remains selective. The final corpus contains 54 publisher frames across 11 games. It correctly withheld event cues on all 35 ordinary-scene controls. It recognized 2 of 19 labelled positive scene or menu cases and missed 17. This is evidence of limited coverage, not broad gameplay understanding.

I fixed one concrete menu failure and added conservative localized text handling. I did not lower visual thresholds to make the remaining screenshots pass. Those failures remain available for future work.

## Measured outcomes

| Expected observation | Frames | Matched | Missed or false triggers |
| --- | ---: | ---: | ---: |
| Ordinary scene, abstain | 35 | 35 | 0 |
| Inactive menu or loading screen | 11 | 2 | 9 |
| Boss encounter | 2 | 0 | 2 |
| Combat | 3 | 0 | 3 |
| Low health | 1 | 0 | 1 |
| Victory | 1 | 0 | 1 |
| Defeat, mapped to Recovery | 1 | 0 | 1 |

These are counts for a small, deliberately selected corpus. I do not report a general accuracy or precision estimate from this sample. In particular, the 35 safe abstentions must not conceal the 17 positive misses.

The corpus includes 43 Steam publisher gameplay or store screenshots, 6 SuperTuxKart developer menu screenshots, and 5 Riot interface preview images. The Riot images show a proposed 2022 interface. They are useful layout challenges but do not establish coverage of the current VALORANT client.

## Full application crate confirmation

I reran all 54 recorded images through the complete Bardwidth 0.14.0 application crate test binary on Linux. The entry point was `game_text::gameplay_evaluation::publisher_gameplay_corpus`, invoked by `tools/gameplay/run.py`. This run did not use the earlier stand-alone recognition harness. It loaded the cached release OCR models and verified every frame against the corpus hash. No new files were downloaded.

The integrated run produced exactly the same recognized text and predictions as the earlier harness for all 54 images. It confirmed 2 positive matches, 17 positive misses and no false triggers on the 35 abstention controls. Both positive matches were SuperTuxKart settings screens. Boss, combat, low-health, victory and defeat positives still failed.

| Full application test measure | Result |
| --- | ---: |
| Images evaluated | 54 |
| OCR dimensions | 384 by 216 pixels |
| Positive median inference | 1,142 ms |
| Positive mean inference | 1,264 ms |
| Positive reads exceeding 2,500 ms | 0 |
| Longest inference across all images | 2,270 ms |
| Test duration including setup | 121.42 s |

The application used its development test profile with OCR and numeric dependencies optimized at level 2 and one inference thread. These host timings do not establish release-build or user-hardware performance. `results-full-app-0.14.0.json` records the observations. `full-app-execution-0.14.0.json` records the command, toolchain, test binary hash, input and model hashes, and source provenance. The recognition modules, evaluator and corpus were unchanged during the run. A concurrent formatting-only change to `game.rs` is recorded with both hashes in the execution provenance. The integration owner confirmed that `text_sample_size` and application behavior did not change.

The evaluator's test result was 1 passed, 0 failed and 0 ignored because the requested ignored test was explicitly enabled. That pass confirms successful execution and report generation. It does not mean that the 17 missed scenes were recognized. Strict mode would fail on those retained misses.

This is an integration check within the full application crate, not a live GUI test. It reads individual cached frames and calls the production sampling and recognition functions. It does not exercise capture drivers, game identity, motion estimates, temporal scene decisions, audio playback or queue transitions.

## Fix supported by the images

SuperTuxKart places its settings heading near the top edge of the screen. The previous generic banner rule excluded that location. The light-theme calibration screenshot read as `Unknown` even though OCR correctly returned the heading and sidebar labels.

I added a settings-specific rule. It requires a short Settings or Options heading near the top, at least three exact distinct categories aligned in a sidebar, and at least two core categories among graphics, audio, and controls. When those exact categories already corroborate the layout, a longer category can tolerate one substituted, inserted, or omitted character. This handles the observed reading of Controls as `cnntrols`. A title by itself, repeated copies of one control, chat-like fragments, or scattered category names cannot establish an inactive menu. Outcome and event labels remain exact.

Before the sidebar rule, none of the six SuperTuxKart menu images produced an inactive result in the earlier 640 by 360 diagnostic. At the actual 384 by 216 production size, the initial rule recognized only the dark theme. The bounded category correction also recovers the light theme. The light theme is the calibration frame. The dark theme was withheld from rule selection and provides the one additional positive evaluation match. The other four menu layouts remain misses.

| Split | Positive frames | Positive matches | Positive misses | Abstention controls | False triggers |
| --- | ---: | ---: | ---: | ---: | ---: |
| Calibration | 1 | 1 | 0 | 0 | 0 |
| Evaluation | 18 | 1 | 17 | 35 | 0 |

This is narrow evidence for the sidebar rule. The two settings frames come from the same game and article. They do not prove support for arbitrary customized menus.

## Localization work

The text classifier now normalizes common Latin diacritics and accepts exact upstream labels in German, Spanish, French, Italian, Polish, and Brazilian Portuguese. The supported additions cover final-lap messages, race wins, victory and defeat headings, racing pause controls, and settings categories.

The regression cases keep the existing constraints in place. Chat placement does not create a scene cue. A final-lap phrase keeps its racing gate. Conflicting victory and defeat headings abstain. One race control cannot suppress gameplay. Adjacent split words can form a phrase, while distant text cannot. Other scripts remain in the string instead of being stripped into a misleading English fragment.

All 17 non-model `game_text` tests passed, including the four added locale and settings tests. The supplied strings verify classification logic only. There are no localized screenshot positives in this release corpus, so image-level language coverage remains unmeasured.

## Capture resolution comparison

I compared the current 384 by 216 OCR input with 768 by 432 pixels on all 54 frames before adding the bounded category correction. Both runs used the same production recognition modules and verified OCR models. The harness and numeric dependencies used optimization level 2, with one OCR inference thread.

| Measure | 384 by 216 | 768 by 432 |
| --- | ---: | ---: |
| Positive matches | 1 of 19 | 2 of 19 |
| False event triggers | 0 of 35 | 0 of 35 |
| Median inference on positive frames | 1,108 ms | 1,534 ms |
| Mean inference on positive frames | 1,216 ms | 1,697 ms |
| Positive reads exceeding 2,500 ms | 0 | 3 |

The larger input recovered only the light settings frame. It did not recover the boss, combat, low-health, or result-screen misses. The bounded category correction recovers that menu at the existing size, so I retained the production capture dimensions. The 2,500 ms comparison matters because stale inactive-menu readings are discarded by the runtime. These timing values describe this host and test configuration only.

## Observed misses

The Hades low-health frame visibly shows 23 of 100 health with a red edge warning. The detector abstains. The current vignette rule expects a broad fading effect and does not cover that specific warning reliably. The second Hades frame contains two small, named boss meters. Neither the visual shape detector nor the downscaled OCR identifies them. These are retained as positive misses.

The Hollow Knight boss image has a clearly visible boss encounter without a supported boss banner or meter. The generic combat samples contain visible attacks but no supported event text. A single-frame HUD detector does not understand those characters and actions from their appearance.

The Riot victory and defeat headings are very large but partially covered by character artwork. The OCR pipeline does not return the outcome words. I kept its abstention instead of inferring a result from screen color or incidental scoreboard numbers.

Most remaining menus lack the existing combination of a readable heading and corroborating controls. The SuperTuxKart help image returns imperfect text at production size and no recognized lines at the larger diagnostic sizes, where the text-density guard can apply. That resource limit was retained rather than weakened without a larger performance and false-positive evaluation.

## Coverage that remains open

| Capability | Evidence in this corpus |
| --- | --- |
| Boss scenes | Two positive images, both missed |
| Generic combat | Three positive images, all missed |
| Low health | One positive image, missed |
| Victory and defeat | One image each, both missed |
| Menu detection | Eleven positive images, two matches |
| Objective defense | No positive image |
| Final lap | No positive image |
| Exploration | Ordinary-frame abstention controls only |
| Localized HUD OCR | No image-level evaluation |
| Custom player HUDs | No user-captured evaluation |
| Temporal stability | Outside this single-frame corpus |

Future changes need real, consented or appropriately licensed gameplay sequences with readable HUDs, repeated observations, negative controls, and separate games or sessions held out from calibration. The current results do not justify claiming reliable support across all game titles.

## Provenance and reproduction

Every input hash and source URL is recorded in `corpus.json`. Images and model files are excluded from the checkout. The OCR model hashes match the release workflow. The twelve upstream translation catalog files were fetched at their pinned Git commits and their SHA-256 values were verified.

The primary menu and result sources are the [SuperTuxKart developer GUI article](https://blog.supertuxkart.net/2018/12/refreshing-gui.html) and [Riot interface preview](https://playvalorant.com/en-gb/news/game-updates/preview-the-future-of-valorant-s-interface/). Gameplay images come from the respective publisher Steam pages recorded in the manifest, including [Hades](https://store.steampowered.com/app/1145360/).

I also inspected Bandai Namco's [Elden Ring starter guide](https://en.bandainamcoent.eu/elden-ring/news/elden-ring-starter-guide-tips-know-playing-the-game). Its image CDN denied the download. An official YouTube gameplay video also denied media retrieval. Those routes were stopped and no frames from either source were counted.

Run the commands in `tools/gameplay/README.md` to reproduce the image evaluation. The final JSON includes the manifest and detector source hashes. Strict mode fails on the retained positive misses. A normal evaluator test pass means the measurements were produced successfully, not that every scene passed.
