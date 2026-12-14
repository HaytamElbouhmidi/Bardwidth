# Native frozen54 Qwen diagnostic, v0.20.0

**Result: rejected.** The frozen candidate completed all 54 selected development observations. Its native component timing passed the diagnostic performance check, but its recognition quality failed the required advancement gate. No model was selected for production, and no retry or changed-setting run was performed.

The single [native workflow](https://github.com/HaytamElbouhmidi/Bardwidth/actions/runs/49216159296) used source commit `90d2ce0e9b918aec81c404d43088d8052f91a33c`. The inference step exited with code 2 after the quality check. The independent audit and report upload both completed successfully. The [execution record](execution-freeze.json) pins the compiler, executable, runtime revision, model files, configuration and source bytes.

## Complete selected denominator

The pilot contains 19 Menu, Planning or navigation-map positives and 35 controls. Every selected image remains in the reports. The original 12, ordinary applications and graph applications below are subsets of the complete 54, not additional observations.

| Cohort | Target positives | Correct target events | Controls | False target events on controls |
| --- | ---: | ---: | ---: | ---: |
| Complete frozen pilot | 19 | 6 | 35 | 16 |
| Original seven failures plus five controls | 7 | 3 | 5 | 1 |
| Ordinary applications | 0 | 0 | 19 | 7 |
| Graph applications | 0 | 0 | 7 | 4 |

All six correct positive events and all 16 false control events were inside the unchanged timing budget. The original seven-positive gate required all seven correct and no false event among its five controls. This candidate reached three correct and one false control, so its speed does not support advancement.

| Frozen label family | Exact class predictions | Observed failure |
| --- | ---: | --- |
| MAP | 0/6 | All six were returned as PLANNING |
| MENU | 0/6 | All six were returned as PLANNING |
| PLANNING | 6/7 | One was returned as OTHER |
| OTHER | 17/35 | Sixteen were returned as PLANNING and two reached the output-token limit |

The two token-limit outputs remain abstentions in the complete denominator. They are not counted as valid OTHER predictions. There were 52 valid outputs, no timed-out observations, and 23 exact four-class predictions across all 54. These are development results on exposed inputs. No independent generalization gate was run.

## Timing and cache checks

| Measurement | Milliseconds |
| --- | ---: |
| Non-warmup cached synthetic B | 567.916944 |
| Non-warmup cached synthetic A after B | 560.943806 |
| Median fixture capture plus model time, 54 observations | 649.590938 |
| 95th percentile, linear interpolation | 688.750055 |
| Maximum fixture capture plus model time | 698.132382 |

The two non-warmup cached synthetic checks both met the frozen strict 1,600 ms diagnostic condition. The live eligibility condition remains strictly below 2,400 ms. No deadline was extended. The independent audit checked finite, nonnegative timing components and their sums, output token associations, raw output bytes and end-of-generation behavior.

The full 248,320-value float32 logit arrays for uncached A and cached A after B were finite and byte-identical. The report records a 22,085,842-byte prefix state and 1,365.326456 ms prefix preparation. The original local performance failures remain preserved in the audit and are not superseded by the faster native result.

This run used two model threads on a Linux GitHub runner reporting an AMD EPYC 7763 processor and four available CPUs. Capture timing measures reconstruction from fixed original files through the pinned Rust geometry. It excludes a physical display provider, prior OCR work and asynchronous Reader delivery. It is not evidence of a complete native capture-to-decision deadline or consumer-device performance.

## Evidence and preservation

All 54 downloaded original-file hashes and all 54 reconstructed capture hashes matched the frozen selection before prediction. The prompt, model pair, two-thread setting, 32 image-token cap and strict output parser remained unchanged. The synthetic checks ran before the complete pilot. No original media, model weights or executable is added by this evidence commit.

- [Raw observations](result.jsonl)
- [Independent native audit](audit.json)
- [Complete scored rows](score.json)
- [Independent row and token recomputation](independent-review.json)
- [Capture input pins](capture-inputs.json)
- [Source and capture verification](capture-verification.json)
- [CI status and steps](ci.json)
- [Original source publication](source-publication.json)
- [Artifact file hashes](artifact-verification.json)

The raw observations have SHA-256 `9e5abe12a2c4a9f221ef4843565f324a39ba8a3d8011d3d483c0611f5c1b5ff1`. The independent audit has SHA-256 `ad1dd086a13aa82b65b8593877a562840eb25639c23c29f231dc8886784f01f1`. The score report has SHA-256 `0c1c359f85bc47f44aeb7b8b3fc12dbdb89d051143dea71512e03b36ba4b3bd2`.
