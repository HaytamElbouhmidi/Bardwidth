# Bardwidth v0.20.1 native Qwen resolution evidence

Author: Haytam Elbouhmidi, Mechanical Engineer

## Decision

**Rejected for production.** The selected configuration recognized **6 of 19** target scenes and produced **14 false triggers among 35 controls**. On the original seven failures and five controls, it recognized **3 of 7** target scenes and falsely triggered on **1 of 5** controls. It recovered **none of the six MAP positives and none of the six MENU positives**. The unchanged quality gate therefore failed. The workflow exited with code 2 after completing and retaining the full experiment. [Native score](native/pilot/score.json), [independent audit](independent-audit.json), [outcome](native/outcome.json).

Increasing resolution within these three declared CPU-budget caps did not solve the recognition failures. This conclusion applies to this model, prompt, runtime and fixed selection policy. Larger caps, different models and gameplay accuracy at the two unselected caps were not evaluated in this run.

This checkpoint changes no production classifier, capture provider, model, Reader deadline or release artifact. It preserves the single authorized research execution and its rejection.

## Fixed execution

The source commit was [`72b98e89da81faec8ab1a77b86e1e1adb9ac0cf0`](https://github.com/HaytamElbouhmidi/Bardwidth/commit/72b98e89da81faec8ab1a77b86e1e1adb9ac0cf0), with sole parent `f0434c7080677740f79fb95a9d8f723f50a6f6c0`. Native Linux workflow [49223151443](https://github.com/HaytamElbouhmidi/Bardwidth/actions/runs/49223151443) ran once, with attempt 1 and the pinned llama.cpp revision `0f8f3d7b93ffb4db5b0ab5b159fe94b13d6593c9`. The executable SHA-256 was `85f958b2b7e2bddd46fe4d6f475118f22c4ddd93dda47d4cc7dcb9a402460b6d`. [Publication receipt](source-publication.json), [native provenance](native/before.json), [execution freeze](native/experiment-execution-freeze.json).

The Qwen3.5 0.8B Q4_0 decoder and Q8_0 projector, prompt, exact-output parser, two CPU threads, 1,024-token context and eight-token generation limit remained fixed. Only the predeclared maximum image-token cap changed between calibration processes. The runtime reported four available affinity CPUs and two decoder and batch threads. The frozen protocol and producer source remain unchanged in the parent commit under `research/qwen-native-resolution-v1`.

The selector used only the four synthetic observations at each cap. It selected the largest complete passing cap before any original-image prediction. A new process then repeated the selected cap's full cache and timing check. There was no retry, fallback, reselection or gameplay-dependent parameter change. [Selection](native/selection.json), [selected configuration](native/selected-candidate.json), [selected-process freeze](native/pilot/stage-freeze.json).

## Every calibration outcome

All three caps passed the fixed synthetic checks. Each produced exact `OTHER` at native end of generation on all four observations. Each retained bit-identical finite first-step logits for uncached A and cached A after a completed distinct B, with identical generated tokens and stop reason. The synthetic inputs used 60, 91 and 120 actual visual tokens under the declared caps of 64, 96 and 128. [Independent recalculation](independent-audit.json).

| Declared cap | Actual synthetic visual tokens | Cached B, ms | Cached A after B, ms | Cache and exact OTHER checks | Strict cached time below 1,600 ms |
|---|---:|---:|---:|---|---|
| 64 | 60 | 606.924 | 605.659 | Pass | Pass |
| 96 | 91 | 990.267 | 869.097 | Pass | Pass |
| 128 | 120 | 1,211.283 | 1,134.372 | Pass | Pass |

The selected cap was 128. Its separate pilot-process synthetic check also passed, with cached B at 1,132.124 ms and final cached A at 1,187.142 ms. These checks establish the recorded synthetic state-isolation and latency results. They do not establish game-scene accuracy. Raw records and audits are retained for [cap 64](native/calibration/cap-64/result.jsonl), [cap 96](native/calibration/cap-96/result.jsonl), [cap 128](native/calibration/cap-128/result.jsonl) and the [pilot process](native/pilot/result.jsonl).

## Complete 54-image diagnostic

Every original row, source hash, captured-input hash, label and order was retained. The fixed development pilot contained six MAP positives, six MENU positives, seven PLANNING positives and 35 controls. All 54 observations completed with valid exact enum output at native end of generation. No timeout, malformed output or error was omitted. The independent audit reproduced the source association, parser, timing and score calculations for every row. [Raw 54-row result](native/pilot/result.jsonl), [score](native/pilot/score.json), [independent audit](independent-audit.json).

| Check | Required | Observed |
|---|---:|---:|
| Correct target events within the prototype timing bound | At least 16 of 19 | 6 of 19 |
| False triggers on controls | 0 of 35 | 14 of 35 |
| Original target events within the prototype timing bound | 7 of 7 | 3 of 7 |
| Original control false triggers | 0 of 5 | 1 of 5 |
| Exact MAP positives within the prototype timing bound | At least 5 of 6 | 0 of 6 |
| Exact MENU positives within the prototype timing bound | At least 5 of 6 | 0 of 6 |
| Exact PLANNING positives within the prototype timing bound | At least 5 of 7 | 6 of 7 |

The output distribution was 29 `PLANNING`, 24 `OTHER` and one `MAP`, with no `MENU` output. Both unresolved original route maps were labeled `PLANNING`. The lone `MAP` output occurred on a QGIS control. False triggers included three game controls, four ordinary application controls and all seven graph-application controls. The complete row-level decisions remain in the independent audit. None of these errors is repaired or reclassified in this checkpoint.

All 54 outputs were below the isolated prototype's strict capture-plus-model limit of 2,400 ms. The measured median was 1,190.406 ms, with a range of 1,063.304 to 1,372.759 ms. Passing this timing check did not compensate for the failed recognition gate. [Native score](native/pilot/score.json), [raw timings](native/pilot/result.jsonl).

## Timing and memory scope

The per-observation model timer includes input reading, hashing, cache restoration, native preprocessing, image encoding, text prefill and generation. Fixture capture uses the preserved production geometry and Triangle resampling simulation before the model process. Its separately measured cost is included in the reported capture-plus-model total.

**Physical Windows, X11 or Wayland capture latency, preceding OCR, actual Reader delivery and production scheduling are excluded.** These numbers are isolated research measurements. They are not a live Reader freshness result or proof that a complete production observation fits the unchanged deadline. The source protocol and the raw metadata state this limitation explicitly.

The selected fresh process recorded 427.413 ms for model and context loading after checksum verification, 2,218.442 ms for checksum verification and 703.765 ms for constant-prefix preparation. Peak resident memory reported at initialization was 1,375,660 KiB. These setup costs are separate from warm per-frame timing, and the operating-system page cache was uncontrolled. The first independent audit used an absent optional load-time key and recorded `null`. The additive [review record](independent-audit-review.json) preserves the actual native field without rewriting that audit.

## Evidence preservation

The original archive contains 88 files and has SHA-256 `f0d00f6fae23aa66a79e44c24c0b3c0333070fb5e3f16517f92e9c299402515e`. Artifact ID is `16721543214`. Every retained metadata file here is copied byte-for-byte. [Archive index and checksums](artifact-verification.json), [retention policy](retention.json).

This metadata checkpoint includes all three calibration JSONL reports, configurations, process records and audits, the complete selected pilot JSONL and score, the immutable selection, provenance, build records, capture-input associations, independent audit and audit source. Full float32 logit arrays remain in the verified original archive and local preserved copy. Their exact hashes and dimensions remain in the comparison records and archive index. No screenshot, RGB input, model weight or private user diagnostic is included.

All earlier failed candidates remain unchanged in the parent history. The exposed development selection remains distinct from independent validation. The original 96-image set and replacement 128-slot selection were not accessed by this experiment or its evidence publication. No further experiment or production integration follows from this rejection.
