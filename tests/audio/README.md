# AAC playback regression fixtures

Version 0.14.0

Haytam Elbouhmidi, Mechanical Engineer

I generated these files from tones and digital silence. They contain no downloaded music. The small binary fixtures are committed so ordinary Rust tests exercise real AAC without downloading playback tools or requiring an audio output device.

| Fixture | Content | Container |
| --- | --- | --- |
| `aac-lc-flat.m4a` | 440 Hz for 1 s, then 880 Hz for 1 s, mono at 44.1 kHz | Ordinary M4A with its sample table first |
| `aac-lc-fragmented.m4a` | The same tones in stereo at 44.1 kHz | Multiple fragments with a 250 ms target fragment duration |
| `aac-lc-silence.m4a` | 250 ms of digital silence, mono at 44.1 kHz | Ordinary M4A |

The tone tests check decoded sample count, finite samples, approximate tone frequency and forward and backward seek position. Separate tests transform the fragment headers into extended 64-bit box sizes and a final size-to-end media box, then decode the resulting audio. Incomplete headers, a missing final byte, audio initialization without media, and unsupported AAC coupling-channel packets are rejected. Silence remains valid audio.

The generated files and their SHA-256 values are recorded in `manifest.json`. Rebuild them from the repository root with:

```sh
python3 tools/audio/generate_fixtures.py
```

FFmpeg is required only to regenerate fixtures. Its exact version and generation arguments are included in the manifest. Different FFmpeg versions may produce different valid AAC bytes.

Run the regular tests with:

```sh
cargo test --locked youtube
cargo test --locked ytm_mp4
```

The ignored public search and runtime download tests remain separate from these offline checks. No live YouTube response or output-device validation is implied by the fixture results.

## Upstream format selector check

`tools/audio/check_selector.py` reads the production format expression and exercises yt-dlp's own parser with generated metadata. It checks ordinary AAC-LC, fallback AAC-LC, HE-AAC exclusion, unsupported surround audio, HTTPS restriction and file-size limits. The check performs no network requests.

With the matching yt-dlp Python package available:

```sh
python3 tools/audio/check_selector.py > tests/audio/selector-results-0.14.0.json
```

The committed result records yt-dlp 2026.12.12 and the source file hash used for that check.
