# Bardwidth v0.20.0 recognition validation

Author: Haytam Elbouhmidi, Mechanical Engineer

The final source passed the native Windows and Linux test gates. The fixed screenshot replay also completed with every original fixture accounted for. Its positive recognition rate remains limited, so a green replay job does not establish that all requested scenes are detected.

## Source and evidence

- Production source: [`c3b37e2cfc069e0b9e854425d6bea9e9514c8f43`](https://github.com/HaytamElbouhmidi/Bardwidth/tree/c3b37e2cfc069e0b9e854425d6bea9e9514c8f43).
- Replay overlay: [`4f757d9dd82e479bc570fa7da0df9f39ad16c79e`](https://github.com/HaytamElbouhmidi/Bardwidth/tree/4f757d9dd82e479bc570fa7da0df9f39ad16c79e), harness revision 4.
- [Replay run 49203570435](https://github.com/HaytamElbouhmidi/Bardwidth/actions/runs/49203570435), artifact `16714425273`.
- [Native run 49203402385](https://github.com/HaytamElbouhmidi/Bardwidth/actions/runs/49203402385), Reader artifacts `16712879204` for Windows and `16713747241` for Linux. Both artifacts identify the exact production source above.
- [Frozen replay workflow](https://github.com/HaytamElbouhmidi/Bardwidth/blob/4f757d9dd82e479bc570fa7da0df9f39ad16c79e/.github/workflows/recognition-evaluation.yml) and [harness](https://github.com/HaytamElbouhmidi/Bardwidth/blob/4f757d9dd82e479bc570fa7da0df9f39ad16c79e/tools/gameplay/replay_development.py).

Acquisition reports 265 of 265 original fixtures verified with no missing or changed files. Execution reports 265 complete result rows. The audit matched every row ID, original source hash, expected label, and split against the frozen manifests. It also verified report digests, source hashes against the production commit, and both model pins. The artifact contains reports and acquisition records, not the original screenshot bytes. The byte verification of those originals is recorded by CI.

The repository preserves the [original replay artifact](replay-0.20.0.zip), [acquisition record](replay-acquisition-0.20.0.json), [execution summary](replay-execution-0.20.0.json), and [native Reader logs and original artifacts](reader-0.20.0/README.md). The Reader text copies normalize line endings. Their original ZIP archives retain the exact downloaded log bytes used by the digests below.

## Fixed screenshot replay results

| Dataset | Frames | Positive labels | Exact positive matches | Positive abstentions | Wrong positive scene | Abstain controls | False triggers on controls |
|---|---:|---:|---:|---:|---:|---:|---:|
| Development main | 211 | 140 | 26 | 113 | 1 | 71 | 0 |
| Development supplement | 36 | 34 | 5 | 29 | 0 | 2 | 0 |
| Application controls | 18 | 0 | 0 | 0 | 0 | 18 | 0 |
| **Combined** | **265** | **174** | **31** | **142** | **1** | **91** | **0** |

Exact positive recognition was **31/174, or 17.8%**. Main and supplement rates were 26/140 and 5/34 respectively. Menu and Planning together matched 29/144 labels, or 20.1%.

| Expected scene | Exact matches / cases |
|---|---:|
| Menu | 13/103 |
| Planning | 16/41 |
| Combat | 0/19 |
| LowHealth | 0/2 |
| Victory | 1/3 |
| Dialogue | 0/3 |
| Defeat | 1/2 |
| Boss | 0/1 |
| Abstain control | 91/91 |

There was one wrong positive scene: Across the Obelisk fixture `1385380-8` expected `Menu` and predicted `Boss`. Therefore, the supported statement is **zero false triggers on 91 Abstain controls**. A claim of zero false scenes across the full replay would be incorrect.

The frozen original 12-image follow-up subset matched **5/7 positive labels and 5/5 controls**. Two original menu cases still abstained: Monster Train `1102190-2` and Inscryption `1092790-1`. This replay does not establish completion of all seven original positive recognition targets.

The workflow preserves recognition misses while checking that acquisition and evaluation are complete and reproducible. Its green result certifies those checks. It does not turn the missed labels into passing detections.

## Native Reader validation

| Platform | Ordinary suite | Reader cases | Recorded observations | Maximum capture-to-observation age | Reader test duration |
|---|---|---:|---:|---:|---:|
| Windows | 709 passed, 40 ignored | 24/24 passed | 48 | 1379.7312 ms | 41.47 s |
| Linux | 750 passed, 43 ignored | 24/24 passed | 48 | 1376.38451 ms | 43.28 s |

Every Reader timing record reported one inference task in flight. The recorded Monster Train two-hand refinement case passed on both platforms. Maximum age is the difference between each observation timestamp and its corresponding capture timestamp. It is not elapsed time from the beginning of a two-observation sequence.

These Reader tests use supplied image pixels at production geometry and a warmed native Reader. They exercise the asynchronous observation path without physical window capture. They do not measure live gameplay capture, audio switching latency, or Riot local API behavior.

## Scope and release interpretation

The broad replay uses previously exposed development images and sequential discovery on unchanged screenshots. Original split labels remain provenance, not evidence of a fresh holdout. Capture overrides and baseline mode were disabled. The replay does not apply live Reader freshness rules. The independent 96-image holdout was not evaluated in this run.

This evidence supports successful native builds, the tested Reader behavior, and a complete reproducible development replay for the final source. It also documents substantial screenshot recognition gaps, including the two original menu misses and the single wrong Boss scene. Live League ARAM: Mayhem recognition and music response still require real-session verification. Static replay results alone cannot establish those outcomes.

## Evidence digests

| Evidence | SHA-256 |
|---|---|
| Replay artifact ZIP | `5e6176b40e4f22bd3741b8a873728dc9d44d5cbdd8eac80e215ef99c5e454554` |
| Acquisition JSON | `5fb962aea2bfdd9f58597d30775ed7ff0eba45176859ace9d79b36d7c8e62a00` |
| Execution JSON | `bddc73b72ad9dcb3e9ce590ad56e70bf6ef5dbd5887a5ab176de57b272ef069e` |
| Main report | `5b8ba4bd5c285442ebdf6d5f74385923f46c4152b8fe10a9966096f663522f9f` |
| Supplement report | `61d10f67da119bd85ac7a25360cef54902c12a1959c242d2e9e7e9614249efc1` |
| Application controls report | `124fd8f2ef11bc9158cfa1d12a15f5818774a813880b1c7b5b145cc02f84b67b` |
| Original Windows Reader log inside its ZIP | `9434878306cfb6510213d77f191f1173af0664f654bd898355e9ea526aa50b32` |
| Original Linux Reader log inside its ZIP | `92984b3f229d51c60e8effc388846eb0e1dcac8a193f9a7db6333725ae1d5494` |
