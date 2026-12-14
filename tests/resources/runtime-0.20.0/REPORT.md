# Bardwidth v0.20.0 controlled selection workload

Author: Haytam Elbouhmidi, Mechanical Engineer

This development measurement checks selection and provisional-queue cost after durable recording history and guarded eligibility caching. It is a controlled local workload, not a gameplay frame-rate or full application-memory measurement.

## Workload and source

Both runs used the same resource harness, SHA-256 `fd2fc28f66f090273ea397fe54e551bbd50a8b7c6806e390c2ab17fee2c90efd`. It constructs **5,000 song records**, performs **1,000 selections**, includes **500 simulated skips** and **40 explicit Play next requests**, and maintains a five-song provisional queue.

The [build3 record](build3.json) preserves the slower implementation. The [build4 record](build4.json) follows the guarded automatic-eligibility cache and batched provisional ranking. Build4 belongs to source `c24cda8cea3c299fc6b1befa10b1892171dd001a`, with its [local execution record](../../gameplay/runtime-validation-0.20.0/local-build4/execution.json).

The tie-breaking seed differs between runs. These are the same workload shape on the shared local host, not a paired deterministic performance experiment. Separate cache-equivalence regressions use the same catalog and check the selected results and guard behavior. The cache does not authorize a song after a source, filter or metadata change.

## Recorded costs

| Operation | Build3 median | Build3 p95 | Build4 median | Build4 p95 |
| --- | ---: | ---: | ---: | ---: |
| Select a song | 26.965 ms | 73.153 ms | 1.017 ms | 4.460 ms |
| Refill the provisional queue | 29.089 ms | 72.912 ms | 2.779 ms | 10.432 ms |
| Update playback history | 0.720 ms | 3.518 ms | 0.601 ms | 3.423 ms |

Total recorded workload time fell from **101.105 s to 7.769 s** in these two runs. Maximum song-selection cost was **260.117 ms before** and **18.238 ms after**. These measurements support the specific cache and repeated-ranking repair. They do not predict performance on every library or CPU.

Both runs retained **794 distinct selected recordings** and 794 persistent history entries, below the 1,024-entry limit. The workload validates the saved snapshot and simulates logical completion and Skip. It does not time audio-device playback, network discovery, decoding of remote music or screen capture.

The process lifetime peak was **39,512 KiB for build3** and **39,676 KiB for build4**. Those values include fixture construction and serialized-snapshot validation. They are neither incremental cache memory nor a bound on the complete application.

## Audio-analysis component

The same harness analyzes 40 seconds of local mono input at 11,025 Hz, totaling 441,000 frames. It completed in **21.903 ms before** and **22.429 ms after**. Both runs produced a recording signature. A separate cancellation case requested cancellation after 4,096 frames, consumed 8,192 source frames, and returned no analysis result.

The original machine-readable values remain in both JSON records. No prior result was replaced, and no timing threshold or playback-history policy was relaxed.
