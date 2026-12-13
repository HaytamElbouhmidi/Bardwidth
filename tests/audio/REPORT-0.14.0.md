# YouTube playback investigation

Version 0.14.0

Haytam Elbouhmidi, Mechanical Engineer

## Scope and evidence

I investigated the startup failure reported for an automatically selected hour-long focus track. The screenshot did not include its downloaded audio payload. Public YouTube access from this test host returned HTTP 403, so I did not reproduce the exact user's media response or bypass the access refusal. The selected Elgato device cannot explain a failure that occurs while decoding, before the output device is opened.

The changes below fix defects that can be reproduced from the implementation and offline fixtures. They do not establish which defect caused that one report.

## Confirmed defects and corrections

| Defect | Evidence | Correction |
| --- | --- | --- |
| The audio format fallback admitted every `mp4a` codec profile | The old prefix filter admits HE-AAC metadata. The bundled Symphonia AAC decoder supports AAC-LC and rejects unsupported object types and more than two channels | Request exactly `mp4a.40.2`, keep direct HTTPS, and reject known channel counts above two |
| Automatic search accepted hour-long mixes despite complete buffering with a 24 MiB cap | The previous search parser had no duration or long-mix check | Automatic candidates use a 15-minute limit when duration is known. Clear long-loop or continuous-mix title cues apply when duration is absent. Ordinary song names with words such as hours remain eligible |
| Only six search rows were inspected, including unusable rows | A small front section could supply repeated or rejected candidates | Inspect at most 72 flat metadata rows and return up to 24 eligible unique video IDs. Keep the 512 KiB metadata and 20 s search budgets |
| Download failure details were discarded | The helper used a null stderr pipe. yt-dlp can report a maximum-size rejection while returning zero and no audio | Drain stderr concurrently using a fixed 4 KiB read buffer and a maximum 2 KiB line. Return static categories for size, access refusal, throttling, script challenge, interrupted network, and unavailable formats |
| Incomplete containers were reported only as generic decoder failures | Truncated flat and fragmented fixtures fail the new explicit container check. The current seekable decoder also rejects these cases | Validate top-level MP4 box boundaries before playback to return a specific incomplete-audio message, then require actual finite decoded samples |
| The fragment parser rejected extended box sizes and size-to-end media | The old parser assumed every box used an eight-byte header | Account for both header sizes and derive exact media ranges. Real AAC tests verify remuxed samples and offsets |

A known-size filter now rejects audio above 25,165,824 bytes before transfer. The downloader and application retain their independent 24 MiB checks. If yt-dlp reports only that the combined live-status and size filter failed, the UI accurately reports those two possible causes rather than guessing which one failed. HTTP 403 and 429 remain explicit failures.

The automatic eligibility helper also applies to online tracks stored by an earlier session. Local audio is unrestricted by this online buffer policy. Explicit queue requests and saved-session attempts remain under the engine's existing priority rules.

At 128 kbit/s, one hour of encoded audio is approximately 57.6 MB, or 54.9 MiB, before container overhead. That calculation explains why hour-long candidates are unsuitable for this buffering design. It is not a measurement of the user's track. This release does not implement streaming of long YouTube mixes.

## Validation

The committed tone fixtures total 52,983 bytes. They exercise real AAC-LC decoding, complete sample output and seek position without an output device. Additional tests cover valid silence, unsupported packet types, truncated containers, extended headers, media bounds, oversized reads, helper stderr larger than a pipe buffer, and a zero-status size rejection. Automatic-search cases cover long mixes, known short songs, unknown durations, ordinary titles, candidate limits and persistent online tracks.

`selector-results-0.14.0.json` records ten passing cases using yt-dlp 2026.12.12's actual parser. The format check uses generated metadata and performs no network requests.

| Check | Observed result |
| --- | --- |
| `cargo test --locked youtube` | 22 passed, 0 failed, 2 ignored integration tests |
| `cargo test --locked ytm_mp4` | 5 passed, 0 failed |
| `cargo clippy --locked --all-targets -- -D warnings` | Passed |
| `tools/audio/check_selector.py` | 10 passed, 0 failed |

The YouTube test filter includes the engine regression for previously discovered long tracks and the runtime integrity checks. The runtime validates container boundaries and the first decoded frame. The fixture tests decode each complete tone file. Bardwidth does not pre-decode an entire song before playback.

The source and fixtures are the reproducible evidence. These tests cannot establish Windows device routing, a particular public video's availability, or general compatibility with every AAC stream. The public search and runtime download checks remain separate ignored integration tests.

## Primary references

- [yt-dlp format selection and filtering](https://github.com/yt-dlp/yt-dlp/blob/master/README.md#format-selection)
- [yt-dlp native HTTP maximum-size handling](https://github.com/yt-dlp/yt-dlp/blob/2026.12.12/yt_dlp/downloader/http.py)
- [Symphonia supported codecs](https://github.com/pdeljanov/Symphonia#codecs-decoders)
- [Symphonia 0.5.5 AAC decoder source](https://docs.rs/crate/symphonia-codec-aac/0.5.5/source/src/aac/mod.rs)
- [Rodio 0.21.1 decoder source](https://docs.rs/rodio/0.21.1/src/rodio/decoder/symphonia.rs.html)
