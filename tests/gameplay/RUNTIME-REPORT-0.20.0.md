# Bardwidth v0.20.0 runtime validation

Author: Haytam Elbouhmidi, Mechanical Engineer

**Development validation, not a published release or a completed recognition coverage gate.** This report records the exact `c24cda8cea3c299fc6b1befa10b1892171dd001a` source, tree `8ad579adc0ca7b14b5651869b7e8106ff623518a`. The native workflow passed while the broader unfamiliar-game recognition gate remains open.

## Native Windows and Linux results

[Desktop builds run 49205037630](https://github.com/HaytamElbouhmidi/Bardwidth/actions/runs/49205037630) completed successfully on both platforms. The [complete evidence record](runtime-validation-0.20.0/native-c24cda8/evidence.json) retains job and step outcomes, artifact identities, source provenance and full log hashes.

| Gate | Windows | Linux |
| --- | ---: | ---: |
| General unit tests | 705 passed, 0 failed, 40 ignored | 746 passed, 0 failed, 43 ignored |
| Required Reader cases | 24 passed, 0 failed | 24 passed, 0 failed |
| Accepted observations in that required suite | 48 | 48 |
| Smallest capture-to-observation age | 250.413 ms | 375.300 ms |
| Largest capture-to-observation age | 1,002.421 ms | 1,501.660 ms |

The [Windows](runtime-validation-0.20.0/native-c24cda8/reader-windows.json) and [Linux](runtime-validation-0.20.0/native-c24cda8/reader-linux.json) records retain every reported capture and observation timestamp. Each age is calculated as observation time minus the corresponding original capture time. The earlier packaged Final Lap check is separate and is not counted as a 25th independent Reader case.

These cases exercise the actual asynchronous Reader on the native runners with verified original images and a rendered Final Lap control at production sampling geometry. They exclude operating-system capture, live gameplay and consumer-hardware guarantees. The 2,400 ms worker deadline was unchanged. Cases expecting an abstention retain that expectation.

The additional Monster Train 2 hand-refinement fixture, `2742830-2`, now produces both expected Planning readings. Their ages were **752.152 and 877.938 ms on Windows**, and **1,251.682 and 1,251.261 ms on Linux**. Its previous native failures remain retained.

The native gates also passed formatting, Clippy, X11 foreground capture, PipeWire compatibility, external-audio exclusions, packaged recognition models and automatic playback-helper checks. All **22 Linux installer checks passed, including the test of the actual built archive**. That conditional case is skipped before an archive exists. Windows passed its published update-package check and full-download compatibility with the frozen v0.13 updater.

The development workflow did not perform trusted-publisher signing, publish package feeds or create a release. Those main-only jobs remained skipped.

## Preserved failures and local timing limit

The preceding runtime checkpoint, `acaecfab9ac0fbf868a109388de71d050d1d9d86`, failed native Clippy before unit and Reader execution. The [failure record](runtime-validation-0.20.0/native-acaecfab/evidence.json) and [exact diagnostic excerpts](runtime-validation-0.20.0/native-acaecfab/diagnostics.json) preserve the unused platform imports and constructors, unused preparation/freshness helpers and unnecessary test clone. The later seven-file correction is a separate [publication record](runtime-validation-0.20.0/native-c24cda8/publication.json).

Local build3 passed **742 unit tests**, with zero failures and 43 ignored, before the final queue-promotion and cache corrections. Its required Monster Train 2 Reader case then [failed with Unknown instead of Planning](runtime-validation-0.20.0/local-build3/initial-reader-failure.txt). A single bounded synchronous diagnosis on that same build returned Planning in **3,223.096 ms** of context inference, exceeding the unchanged Reader deadline.

The [comparison](runtime-validation-0.20.0/local-build3/comparison.json) verifies that all 37 ordered OCR lines, their bounds, the three input geometries and final canonical merged lines matched the saved d52bc diagnostic exactly. The hand-detail retention repair changed the classification. The raw [diagnostic](runtime-validation-0.20.0/local-build3/case-discovery.json) and [execution record](runtime-validation-0.20.0/local-build3/execution.json) retain its model, source and binary hashes.

Deadline exhaustion is the leading explanation for that local Reader failure. Its earlier failed run did not record an internal trace, so the later synchronous result does not establish the exact stop point. Native CI success does not erase this observed local limit, and CI and local timings are not a paired speed benchmark.

Local build4 then passed release Clippy and **746 unit tests**, with zero failures and 43 ignored. Its [execution record](runtime-validation-0.20.0/local-build4/execution.json) pins binary SHA-256 `640a311442db3ac25098ed1e17d19fe2b0b420f3bfab69acf0011cbf23b2da98`. The controlled selection workload is reported [separately](../resources/runtime-0.20.0/REPORT.md).

## Native UI evidence

The workflow captured **14 native viewport images at 1160 × 740 pixels**. The exact [manifest](../ui_screenshots/manifest-0.20.0.json), [integrity verification](../ui_screenshots/verification-0.20.0.json) and [visual review record](../ui_screenshots/review-0.20.0.json) bind the images to compiled UI source and workflow commit.

The reviewed Dark queue, Resume last song, automatic monitor selector, League game-data preference and custom accent views show the expected controls and explicit sample-data notices. No concrete visual defect requiring another render was identified. The complete image set is retained in [the versioned screenshot directory](../../docs/screenshots/v0.20.0).

These renders use explicit sample state. They do not demonstrate live League connectivity, a physical multi-monitor handoff, recognition accuracy, playback or operating-system title-bar decoration.

## Recognition and live-session scope

The earlier complete d52bc replay retains **26 of 144 exact Menu or Planning matches** across the exposed 265-image selection, with **0 false target scenes on 121 non-target images**. The original seven positives had reached **5 of 7**, with zero false scenes on their five controls. Those results remain tied to d52bc and do not become current c24 aggregate results merely because the native fixture suite passed.

A separate [full c24 development replay](https://github.com/HaytamElbouhmidi/Bardwidth/actions/runs/49208134939) verified all 346 exact c24 source files and retained the same 265 selected original images. It matches **29 of 144** target labels, comprising **13 of 103 Menu** and **16 of 41 Planning**, with **0 false target scenes across 121 non-target rows**. All 91 Abstain controls remain correct. Exactly three predictions change from Abstain to Planning, `1075740-6`, `1668690-2` and `2742830-2`. No previously matched prediction is lost.

The original seven positives remain **5 of 7**, with zero false scenes on their five controls. All 20 rows carrying a navigation-map family label remain missed. The replay is a sequential still-image diagnostic with no live capture or asynchronous freshness gate. Its source and model hashes, all primary and detail OCR passes, and every failed prediction remain in the report artifact. Historical manifests, labels, prior failures and the unscored independent selections remain unchanged.

The local League adapter and its parser, continuity, event and freshness tests do not establish a measured live **League of Legends ARAM: Mayhem** session. Live verification of that mode remains outstanding. The original 96-image selection has curator-to-implementer exposure, and the required future blind evaluation has its own candidate-freeze and selection requirements. No broad coverage or production-release completion is claimed here.
