# Text refinement development replay 0.20.0

Author: Haytam Elbouhmidi, Mechanical Engineer

## Result and scope

The candidate recognizes **22 of 144 Menu or Planning positives** across all 265 frozen development originals, compared with 13 of 144 for the earlier source checkpoint. It produces **zero Menu or Planning predictions on the 121 non-target rows**, compared with one earlier false Menu. The candidate still misses 122 target positives and loses two earlier correct predictions. This diagnostic does not satisfy the recognition release gate.

The original twelve-image Monster Train and Inscryption selection remains a distinct strict subset. This candidate recognizes **5 of 7 positives with zero false scenes on its 5 controls**. Both original graphical Menu cases remain unresolved. The existing seven-positive requirement has not been relaxed.

These images were already exposed during development and several rules were written after inspecting their OCR. The result measures a fixed development replay, not unfamiliar-game generalization. Every selected original, original byte hash, row order and frozen label remains in the reports. No independent validation selection was opened or scored for this run.

## Exact source and execution

| Item | Value |
|---|---|
| Recognition source | `de2761520049ebc730a969637419b371a5a46974` |
| Evaluation checkout | `06249458df940c7f587503d97fd8d6230f0e15e7` |
| Workflow | [49191868663](https://github.com/HaytamElbouhmidi/Bardwidth/actions/runs/49191868663) |
| Job | `151328730121`, development-replay |
| Build | Native Linux release test binary, locked Cargo dependencies |
| Runtime | One RTen thread, sequential discovery replay |
| Compiler | rustc 1.100.1, LLVM 23.1.5 |
| CPU reported by runner | AMD EPYC 9V74 80-Core Processor, 4 allowed logical CPUs |
| Platform | Linux x86_64, kernel 7.0.0-1020-azure, glibc 2.43 |
| Binary SHA-256 | `9c732644ab0836f620cfc3067654b58e52c3da96500f611a99c9170dd94ff577` |

The harness verifies the source checkout against the stated source commit, the emitted classifier and model hashes, all original media hashes and all report identities and labels. All 265 acquisitions succeeded. All three reports completed. There were no acquisition failures, substitutions, missing rows or execution failures in this run. The raw artifact contains reports and execution logs, with no original screenshots.

This checkpoint includes the hand-band context refinement, generic structured menu rules, corroborated pause-menu requirement and sticky opponent-turn veto. It precedes the separate paused-choice, narrow single-digit counter and additional hand-detail repairs. Those later changes must be evaluated separately and cannot inherit these measurements.

## Aggregate comparison

The earlier source checkpoint is `3f60fe59620aa52f8c3f19fe04adea21319d2e9c`. Its immutable reports remain in [development-baseline-0.20.0](../development-baseline-0.20.0/BASELINE-0.20.0.md).

| Measure | Earlier source | This source |
|---|---:|---:|
| Exact Menu | 6/103 | 12/103 |
| Exact Planning | 7/41 | 10/41 |
| Exact Menu or Planning | 13/144 | 22/144 |
| False Menu or Planning on other labels | 1/121 | 0/121 |
| Any false scene on Abstain | 1/91 | 0/91 |
| Any false scene on application controls | 0/18 | 0/18 |
| Correct other event labels | 2/30 | 2/30 |

| Fixed dataset | Rows | Earlier exact targets | This source exact targets |
|---|---:|---:|---:|
| Main development gallery | 211 | 12/118 | 19/118 |
| Supplemental development gallery | 36 | 1/26 | 3/26 |
| Application controls | 18 | No target positives | No target positives |

There are eleven gained exact target predictions and two lost exact target predictions. The eliminated false Menu is the FTL single-Continue scene, where bare Paused text no longer suffices to classify a menu. All row-level changes, including unchanged non-target events, are retained in [comparison.json](comparison.json).

## Family results

The table uses each row's frozen family value. Combined family values are separate rows, so each target appears once. This avoids silently moving difficult examples into a more favorable category.

| Frozen layout family | Earlier exact targets | This source exact targets |
|---|---:|---:|
| card_hand + tactical_board | 1/2 | 1/2 |
| navigation_map + choice | 0/1 | 0/1 |
| shop + collection_inventory | 0/1 | 0/1 |
| tactical_board + card_hand | 1/4 | 1/4 |
| card_hand | 5/33 | 8/33 |
| choice | 4/24 | 3/24 |
| collection_inventory | 2/22 | 5/22 |
| navigation_map | 0/19 | 0/19 |
| other_menu | 0/9 | 0/9 |
| settings_configuration | 0/14 | 2/14 |
| shop | 0/13 | 2/13 |
| tactical_board | 0/2 | 0/2 |

The 19 navigation-map rows and the one map-plus-choice row all remain misses. This source therefore provides no demonstrated map recognition improvement. Run configuration, collection navigation and priced offer panels account for several gains, but these sparse development successes do not establish broad coverage.

## Preserved regressions and label scope

- **FTL 212680-2, Menu:** the earlier parser recognized the scene because of bare Paused text. Removing that unsafe shortcut exposes the missing independent decision-choice evidence. The current result is Abstain. Its paired single-Continue control correctly remains Abstain in this candidate.
- **Slay the Spire 646570-1, Planning:** the candidate retains the turn control and readable hand labels, but the native right-side single-digit counter occupies 11 normalized width units after refinement. The existing 12-unit width floor rejects that counter, while the earlier read occupied 13 units. This is a geometry regression in the current development scope, not a missing screenshot or a changed label.

The Slay original appeared in an older historical report as Abstain. Its later development-only scope correction to Planning was documented and frozen before this development replay. Both source checkpoints in this comparison use the same current Planning label. Historical manifests and their reports remain unchanged.

## Timing and practical limits

The discovery evaluator runs the current source pipeline on each unchanged original and its bounded text regions. It is not the asynchronous runtime Reader and does not apply the live freshness decision. Per-image inference and discovery timing in these reports are environment-dependent diagnostics. They do not establish physical window-capture latency, continuous-gameplay behavior or a consumer CPU deadline guarantee.

The native Reader tests are recorded separately. Passing those selected fixtures cannot convert the misses in this complete development replay into successes. Likewise, these exposed development images cannot substitute for the later independently curated evaluation required by the frozen release gate.

## Exact records

- [Main211 report](development-main-0.20.0.json)
- [Supplement36 report](development-supplement-0.20.0.json)
- [Application18 report](application-controls-0.20.0.json)
- [Acquisition and pinned model verification](acquisition.json)
- [Execution, source hashes and environment](execution.json)
- [Baseline comparison and every changed prediction](comparison.json)

The downloaded workflow artifact is `16708916999`, named `Bardwidth-Development-Replay-0.20.0-49191868663-1`. Its ZIP SHA-256 is `76cd17ac2f22cd6deb237c78cedb2001b13d39bd4eb459951a838c15703b5386`. The three reports are stored byte-for-byte as produced by the workflow, and their SHA-256 values are included in the execution and comparison records.
