# Bardwidth v0.20.0 current runtime recognition baseline

Author: Haytam Elbouhmidi, Mechanical Engineer

**The complete exposed development replay matches 29 of 144 Menu or Planning labels. The original seven-positive requirement remains at 5 of 7.** This is a source-pinned baseline before further recognition changes. It does not complete the recognition release gate or establish unfamiliar-game coverage.

## Frozen source and complete selection

[Workflow 49208134939](https://github.com/HaytamElbouhmidi/Bardwidth/actions/runs/49208134939) completed acquisition, compilation and all three dataset replays successfully. Its evaluation commit is `be3ed32c0f5a2579827ddb07ef58efdca7708b04`. The harness verified every one of the **346 leaves** in runtime source `c24cda8cea3c299fc6b1befa10b1892171dd001a`, tree `8ad579adc0ca7b14b5651869b7e8106ff623518a`, before building the evaluator.

The selection remains **211 main development images, 36 supplemental development images and 18 ordinary application controls**. All 265 selected originals were acquired and verified against their frozen SHA-256 values. No image, label, failure or inconvenient prediction was removed or substituted. The [acquisition record](acquisition.json), [execution record](execution.json) and [native CI record](native-ci.json) retain the checks and environment.

The release-profile test executable has SHA-256 `1ba63655a553f62d958b534a77c859276adcb51449258de9348c83943c6f4d06`. The runner reports an Intel Xeon 6975P-C, four available logical CPUs, Rust 1.100.1 and one RTen thread. The model, dictionary, classifier, capture, evaluator and supplemental fixture hashes remain explicit in the execution record. The three original reports preserve every primary and detail OCR pass.

## Results against the earlier d52bc checkpoint

| Measure | d52bc | c24cda8 |
| --- | ---: | ---: |
| Exact Menu | 13 / 103 | 13 / 103 |
| Exact Planning | 13 / 41 | 16 / 41 |
| Exact Menu or Planning | 26 / 144 | 29 / 144 |
| False Menu or Planning on non-target rows | 0 / 121 | 0 / 121 |
| False scene on Abstain controls | 0 / 91 | 0 / 91 |
| Exact other positive events | 2 / 30 | 2 / 30 |
| Original seven positives | 5 / 7 | 5 / 7 |
| False scene on their five controls | 0 / 5 | 0 / 5 |

Exactly three predictions change, all from Abstain to Planning: `1075740-6`, `1668690-2` and `2742830-2`. No previously matched row is lost. The [comparison](comparison-with-d52bc.json) verifies equal IDs, source hashes, expected labels, original dimensions and historical label annotations before calculating those changes. The prior d52bc reports remain unchanged.

The non-target total includes 30 other event labels as well as 91 Abstain controls. Zero false target scenes on these rows does not mean the other event labels were recognized. Only two of those 30 positive events are exact matches.

## Target layout families

Each row appears once under its exact frozen family or the sorted combination of its frozen family labels. Combined labels are separate rows in this table, so the denominator still totals 144.

| Frozen family | Cases | d52bc exact | c24cda8 exact |
| --- | ---: | ---: | ---: |
| Card hand | 33 | 9 | 10 |
| Card hand and tactical board | 6 | 4 | 6 |
| Choice | 24 | 4 | 4 |
| Choice and navigation map | 1 | 0 | 0 |
| Collection or inventory | 22 | 5 | 5 |
| Collection or inventory and shop | 1 | 0 | 0 |
| Navigation map | 19 | 0 | 0 |
| Other menu | 9 | 0 | 0 |
| Settings or configuration | 14 | 2 | 2 |
| Shop | 13 | 2 | 2 |
| Tactical board | 2 | 0 | 0 |

All **20** rows carrying a navigation-map family label remain missed. The development gains concern retained hand evidence, while the broader graphical menu and map limitations remain unresolved.

## Scope and retained evidence

This evaluator reads production regions sequentially from the same unchanged still image. It does not run physical capture, asynchronous Reader scheduling, repeated-observation confirmation or the live freshness gate. Its timing includes diagnostic work and must not be substituted for a live scene-recognition latency measurement. The separate c24 native Reader suite is different evidence.

These inputs were inspected during development. The original seven failures are now development-exposed, so their later matches are regressions rather than an independent generalization result. The original 96-image selection remains unscored with documented curator-to-implementer exposure. The future blind evaluation has separate candidate-freeze and selection requirements. Neither set was opened for this replay.

The [main report](development-main-0.20.0.json), [supplement report](development-supplement-0.20.0.json) and [application-control report](application-controls-0.20.0.json) remain exact downloaded bytes. The [artifact verification](artifact-verification.json) retains their hashes and the original archive digest. The [source publication record](source-publication.json) retains the reviewed evaluation tree and its two parents. No source screenshots, downloaded model weights or private diagnostic report is included.
