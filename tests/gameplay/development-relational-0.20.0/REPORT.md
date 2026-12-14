# Bardwidth 0.20.0 relational recognition results

Author: Haytam Elbouhmidi, Mechanical Engineer  
Candidate revision: 3  
Evidence revision: 1

**The candidate recognizes 35 of 144 Menu or Planning targets, compared with 29 of 144 for the frozen c24 baseline. It produces zero false Menu or Planning outputs on 121 non-target controls. There are still 109 missed targets.** All six changed predictions are gains, and the other 259 predictions are unchanged. These results cover exposed development images in an accuracy-only replay. They do not establish live Reader freshness or recognition on independent games. [Exact comparison](comparison-with-c24.json), [independent verification](independent-verification.json).

## Measured result

| Scope | Cases | c24 exact matches | Candidate exact matches | Remaining misses |
| --- | ---: | ---: | ---: | ---: |
| Menu | 103 | 13 | 15 | 88 |
| Planning | 41 | 16 | 20 | 21 |
| Menu and Planning | 144 | 29 | 35 | 109 |

The complete selection contains 265 images. Its 121 non-target controls comprise 91 Abstain labels and 30 other scene labels. The zero false-target count means that none of these controls received Menu or Planning. It does not mean that all 30 other scene labels were recognized correctly. All 91 Abstain controls remained Abstain. [All-row verification](publication-verification.json).

Recognition remains incomplete. The measured increase is six exact targets, from 20.1% to 24.3% of the selected Menu and Planning cases. This result supports a limited improvement on these development layouts, with 109 target cases still unmatched. The selection and prior OCR failures were available during development. Historical split fields remain provenance and do not make this replay an independent validation set.

## The six changed predictions

Every changed row was Abstain in the c24 baseline and matches its unchanged label in this candidate.

| Original ID | Game | Recorded layout | Candidate output |
| --- | --- | --- | --- |
| `1385380-0` | Across the Obelisk | Card hand | Planning |
| `1385380-7` | Across the Obelisk | Card hand | Planning |
| `1076200-1` | Roguebook | Card hand | Planning |
| `1188930-1` | Chrono Ark | Card hand | Planning |
| `1076200-5` | Roguebook | Shop | Menu |
| `960690-8` | One Step From Eden | Choice | Menu |

The source image hashes, original labels and both predictions for every row are preserved in [comparison-with-c24.json](comparison-with-c24.json). The full reports retain recognized text, geometry, refinement passes and region outcomes for successful and unsuccessful cases.

The c24 baseline already contained the Planning recoveries `1075740-6`, `1668690-2` and `2742830-2`. Those three results are retained and are not attributed to the relational candidate. The exact earlier baseline remains in [development-runtime-baseline-0.20.0](../development-runtime-baseline-0.20.0/REPORT.md).

## Candidate and test scope

Candidate revision 3 adds three bounded alternatives. Reward selection requires distinct physical choice columns and an independent skip control, while allowing repeated printed names and exact functional Take or New wording. A shop requires an explicit exit and a distinct aligned offer grid. The hand alternative requires a canonical player-turn control, multiple physical labels, an independent resource and distinct marker associations. Existing outcome, lifecycle and opponent-turn precedence remain on the source path. The frozen source and earlier revisions are preserved under [relational-candidate-v3](../relational-candidate-v3/README.md).

All 11 focused tests passed in the native run. They cover the recorded positive structures, physical marker independence, instructions that do not establish an action, outcome and opponent precedence, and the recorded non-target controls. The individual test logs and records are retained beside [focused-tests.json](focused-tests.json). This is the focused suite selected for the candidate, not a full application unit-suite result.

Revision 2's nine passing tests and two failed test assertions remain in the parent evidence. Revision 3 corrected only those two test oracles. Its runtime detector code is byte-identical to revision 2. One negative had left other legitimate choice columns available. The other had expected Victory from recorded text that the unchanged c24 baseline classified as Unknown. The original Victory image label and that miss remain unchanged, with a separate supported heading test for precedence. The [test-oracle rationale](../relational-candidate-v3/amendments/v3-test-oracle-rationale.json) and failed records remain available.

## Exact execution provenance

| Item | Recorded value |
| --- | --- |
| Native workflow | [49220409339, attempt 1](https://github.com/HaytamElbouhmidi/Bardwidth/actions/runs/49220409339) |
| Evaluated commit | `57734fd1d6b36bf948e83370bdf11475a96f63e3` |
| Evaluated tree | `c552500a7f4e99131f23f33adfebf3693a3b1bfd` |
| Source baseline | `c24cda8cea3c299fc6b1befa10b1892171dd001a` |
| Candidate freeze SHA256 | `952ebf7c8e1d9900e20d4f321653c6a8ef8eb2e8c0c49a1dea2ca8be3306dcd5` |
| Native test binary SHA256 | `7654946b6fb63c6f74a85613bc164698bf30c052e1be77c278dc1dc01f62b1b4` |
| Build and inference | Native Linux release profile, one RTen thread |
| Retained artifact | `16721610517`, 558,516 bytes |
| Artifact SHA256 | `1bb4ca46dd25c3d1662fa519a1e84ec496670c011fbf239ddb1ddcb7e2b4b4df` |

The [execution record](execution.json) retains compiler, host, model, source, fixture, harness and workflow pins. It confirms all 265 selected rows completed. The [source publication receipt](source-publication.json) identifies the evaluated tree and preserved parent evidence. The [native CI record](native-ci.json) and [artifact verification](artifact-verification.json) preserve the successful job and archive digest.

| Exact raw report | Rows | SHA256 |
| --- | ---: | --- |
| [development-main-0.20.0.json](development-main-0.20.0.json) | 211 | `7a4d89946f9f429e4cf6ee0afb405fef2ec036ae20c15cf9a4779ce9a1f4dbb2` |
| [development-supplement-0.20.0.json](development-supplement-0.20.0.json) | 36 | `935c26b9cc2cef922df4c13c2ca819d404c24ca9a6c7ff73c812a5e22d5d2d64` |
| [application-controls-0.20.0.json](application-controls-0.20.0.json) | 18 | `922ee6c7773a28548067a7f909d08cae594629ff2d5e18f30ae0407bc4b94a45` |

These are byte-identical copies of the native artifact reports. Every row was checked against its frozen manifest and c24 counterpart for ID, source hash, label, split and original dimensions. The [evidence index](evidence-index.json) lists the exact size, hash and origin of each retained file. Three redundant replay console transcripts remain identified in the complete artifact index, with the full JSON reports retained here. No source images, model weights, application binaries or private user diagnostics are included.

## Timing and reproduction boundary

The evaluator scans unchanged still images through sequential production text regions and retains each region's output. It does not exercise a continuous game session, native screen capture, asynchronous Reader scheduling or playback. The production worker deadline remains 2,400 ms, but the accuracy evaluator does not reject its rows using that deadline. Its recorded durations therefore cannot be used as a Reader freshness pass. No latency or CPU-footprint improvement is claimed from this replay.

Reproduction is defined by the existing [native replay protocol](../relational-candidate-v3/native-replay-protocol-v1.md), [harness](../../../tools/gameplay/replay_relational.py) and [workflow](../../../.github/workflows/recognition-evaluation.yml) at evaluated commit `57734fd1d6b36bf948e83370bdf11475a96f63e3`. Use that commit and fresh local output paths to preserve the historical reports. The native run fetched the pinned public inputs, built one release evaluator, ran the 11 focused tests, and replayed every row of the three frozen manifests.

This comparison concerns the isolated c24-based candidate. It is not a measurement of the later released source or the current integration branch. Independent inputs were not accessed. A native Reader check and the separately frozen independent recognition gate remain necessary before this candidate could support a production readiness claim.
