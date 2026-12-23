# Bardwidth v0.22.0 resource workload

Author: Haytam Elbouhmidi

This isolated release test measures the production catalog selector, recording exclusions, queue operations, persistent playback history and audio analyzer using controlled local fixtures. It never opens an audio device, captures a display or starts a network request.

The historical v0.16.0 run is recorded in the [results interpretation](REPORT-0.16.0.md) and [raw JSON](results-0.16.0.json). The current workload uses the same 5,000-song fixture with the production flexible-preview selector and persistent 1,024-recording history. The [v0.22.0 raw report](results-0.22.0.json) comes from source `8bb486227b024961e0d18b39d776c0c00ed57265` in [native workflow run 51227386949](https://github.com/HaytamElbouhmidi/Bardwidth/actions/runs/51227386949), artifact **Bardwidth-Resources-0.22.0**. Its archive SHA-256 is `18f4973bce2126a71fd5908b1b442cf37e51fb2d1199607cc84fc785435094b2`. The [v0.20.1](results-0.20.1.json) and [v0.20.0](results-0.20.0.json) reports remain available as historical evidence. Each run used the shared GitHub machine of that day, so small differences between versions prove nothing.

```sh
BARDWIDTH_RESOURCE_REPORT=tests/resources/results-0.22.0.json \
  cargo test --release controlled_queue_history_and_audio_resources \
  -- --ignored --nocapture --test-threads=1
```

Run it by itself after other measured workloads finish. The test refuses a debug profile. The JSON report records the platform and architecture. Timings describe the current machine and run, with no fixed performance threshold.

## Workload bounds

| Component | Bound |
|---|---|
| Library | 5,000 distinct local song metadata records |
| Selection simulation | 1,000 selections, with every second selection modeled as a played song followed by Skip |
| Automatic queue | Five candidates rebuilt for each selection |
| Explicit Next requests | One request every 25 selections |
| Situation changes | One change every 20 selections across the available situation rules |
| Short selection history | 12 entries |
| Persistent recent history | At most 1,024 entries |
| Analysis input | One 40 s mono fixture at 11,025 Hz |
| Canceled analysis | A second fixture requests cancellation after 4,096 frames |

Logical completion and Skip both use the production `Catalog::played` operation. This exercises repeat suppression and queue removal without decoding or playing the 5,000 library fixtures. The audio-analysis fixture separately runs through the production analyzer, including its existing work budget and cancellation checks.

The report contains median, 95th percentile and maximum times for the five-song queue refill, single-song selection and history update. The queue refill uses the production catalog selection and exclusion methods through an isolated driver. It does not include the engine thread, UI updates, screen capture, operating-system audio routing or network delivery.

On Linux, memory readings come from process lifetime `VmHWM` in `/proc/self/status`. They include fixture construction, test harness overhead and JSON snapshot validation. They do not represent incremental app memory. Other platforms report `null` for this measurement.

This is a bounded simulation of repeated decisions, not a multi-hour gameplay session. It cannot establish game frame rates, crossfade latency, capture cost, network reliability or memory use on another computer.
