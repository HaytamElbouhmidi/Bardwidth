# Bardwidth v0.16.0 controlled resource results

Author: Haytam Elbouhmidi

The isolated release workload passed on Linux x86_64. It used 5,000 local metadata fixtures and 1,000 simulated selections, including 500 simulated skips. The production catalog selector, recording exclusions, queue operations, persistent history and audio analyzer were exercised. No screen capture, network request or playback device was started.

The compiled binary's test listing included both final legacy League timer regressions and the real-pixel legacy League Reader case before this run. The measurement therefore used the final v0.16.0 parser revision. The [raw JSON](results-0.16.0.json) records the observed values, and the [workload description](README.md) gives the reproduction command and limits.

## Queue and selection decisions

Each row contains 1,000 measurements. Percentiles use the nearest-rank method.

| Operation | Median, ms | 95th percentile, ms | Maximum observed, ms |
|---|---:|---:|---:|
| Refill five automatic candidates | 1.812 | 4.697 | 8.834 |
| Select one song | 0.061 | 0.156 | 2.266 |
| Record playback and update history | 0.045 | 0.101 | 3.178 |

The selection simulation took 2.464 s. The complete workload, including fixture setup, snapshot validation and audio analysis, took 2.795 s. Fixture setup and its sanity checks took 82.225 ms. These are observations from one controlled run, not timing guarantees for another computer.

All five-song queues contained distinct recording identities. Every selected song was outside the retained recent-history window at selection time. The simulation selected 767 distinct recordings across 1,000 decisions. Older choices can return after leaving the bounded 128-recording history, so this does not establish a ban on every recording played during an unlimited session.

The saved snapshot retained 128 recent entries and the short ranking history retained 12 entries. There were 40 explicit Next requests, all removed when their selected song was recorded as played. The serialized snapshot was 2,099,202 bytes.

## Audio analysis

The production analyzer processed the complete 40 s synthesized mono PCM fixture at 11,025 Hz in 19.328 ms. It analyzed 441,000 frames and produced a valid recording signature. This checks the analyzer's work path on the synthesized fixture, not file-decoder speed or identification accuracy for every recording.

The canceled pass took 0.312 ms in total. Its source requested cancellation after 4,096 frames. The analyzer consumed one 8,192-frame chunk, then returned zero analyzed frames and no recording signature. The reported duration includes the work performed before cancellation was requested.

## Memory and practical limits

Linux process peak resident memory was 37,680 KiB, or 36.80 MiB. The process lifetime peak before fixture setup was 8,660 KiB. The final peak includes the test harness, metadata fixtures, cached selection data, JSON snapshot validation and synthesized audio. It is not incremental app memory or a measurement of the full desktop application with OCR models, audio output and the UI running.

This bounded simulation does not measure multi-hour memory growth, gameplay frame rates, capture overhead, crossfade latency, device recovery or YouTube delivery. The timings have no invented pass threshold. The test's assertions check functional bounds and cancellation, while the report preserves the measured costs for later comparison.
