# Third-party notices

Version 0.18.0

Bardwidth is distributed under the GNU General Public License, version 3 only.

## ytm-rs

Bardwidth incorporates portions of the ytm-rs AAC playback preparation code by grapedjuice and the ytm-rs contributors. The original code is available at [ytm-rs commit 6c0f1b9](https://github.com/grapedjuice/ytm-rs/tree/6c0f1b92950f9a7ebca778ce435466bacc1f583e) under GPL-3.0-only. Bardwidth adapts this code for the in-memory decoder, limits parsing and retains the upstream attribution.

## Playback components

For v0.18.0, the full Windows download includes unmodified official yt-dlp and Node.js releases with their upstream license notices. Bardwidth validates the executable hashes before use. Linux, compatibility downloads and source builds can obtain the same pinned components from their upstream sites on first use. The exact release versions and hashes appear in `src/youtube_runtime.rs`.

- [yt-dlp release source and licenses](https://github.com/yt-dlp/yt-dlp/releases/tag/2026.12.12)
- [Node.js release source and notices](https://github.com/nodejs/node/tree/v24.24.0)


## On-device text recognition

The Windows and Linux packages include the original OCR model files from [ocrs by Robert Knight](https://huggingface.co/robertknight/ocrs), separately licensed under [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/). These files remain unmodified on disk. Bardwidth verifies their exact sizes and SHA-256 values before loading them.

| Original model file | SHA-256 |
| --- | --- |
| `text-detection.onnx` | `a917b23dbd9524b465df7e922641b3ff2981623df4ded5a0234004ef2fee7cfe` |
| `text-recognition.onnx` | `86c145c2edb96c8caed5b1ebb8f44d706408922211451c309c625157dd6061c5` |

Bardwidth v0.18.0 adapts the verified detector in memory to a spatial shape of 384 rows by 640 columns, from the original 800 rows by 600 columns. The adaptation changes the input and output spatial dimensions and twelve integer crop endpoints. Learned weights, biases, operator attributes and classification thresholds remain unchanged. The recognizer is unchanged. The source for this Bardwidth adaptation by Haytam Elbouhmidi is `src/game_text/detector_model.rs`.

This notice identifies the model adaptation and retains Robert Knight's attribution. The original and adapted model content remains available under CC BY-SA 4.0. The [ocrs engine](https://github.com/robertknight/ocrs), [RTen runtime and rten-onnx parser](https://github.com/robertknight/rten) use the MIT or Apache-2.0 license. Their original licenses and notices remain applicable.


## Local audio fingerprints

Bardwidth v0.16.0 uses [rusty-chromaprint 0.3.0](https://github.com/darksv/rusty-chromaprint), a pure Rust port of the [Chromaprint algorithm](https://acoustid.org/chromaprint). The published Rust crate declares the MIT license. Its pinned dependency and checksum are in Cargo.lock. The fingerprint is calculated locally for recording comparison, without an AcoustID service request. The decoder is the existing Rodio/Symphonia path. A single bounded analysis pass also measures static track levels.

The Rust crate does not include a separate copyright notice. Its declared MIT permission terms follow. The original C++ Chromaprint implementation has its own [LGPL 2.1 license](https://acoustid.org/license) and is not linked by this build.

```text
Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## Steam metadata

The fallback game index is derived from the [Steam Games Dataset](https://huggingface.co/datasets/FronkonGames/steam-games-dataset/tree/3466fde01ee75553ad9cfa3f67a84f3969ae7694) by FronkonGames, which is distributed under the MIT License. The app uses game names, App IDs and tags from the [Steam Store](https://store.steampowered.com/). Some games use Bardwidth’s own music defaults.

```text
Copyright (c) 2022 Martin Bustos

Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated documentation files (the "Software"), to deal in the Software without restriction, including without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.
```

## PipeWire and libspa compatibility

Bardwidth 0.14.0 includes a modified copy of libspa 0.10.1 from [pipewire-rs](https://gitlab.freedesktop.org/pipewire/pipewire-rs), upstream commit `70b20f096ba1a9758101e254da605795a02a28c7`. The original crate archive SHA-256 is `882f7427e7989dcc9d388b7f05c4630390a1d7696f9ffa469cd4a7a48f0b4c40`. The compatibility patch preserves Ubuntu 22.04 native SPA layouts and implements two existing metadata helper expressions. Its source and detailed change notes are included in `vendor/libspa` in the release source archive. The upstream MIT license remains unchanged.

```text
Copyright The pipewire-rs Contributors.

Permission is hereby granted, free of charge, to any person obtaining a
copy of this software and associated documentation files (the "Software"),
to deal in the Software without restriction, including without limitation
the rights to use, copy, modify, merge, publish, distribute, sublicense,
and/or sell copies of the Software, and to permit persons to whom the
Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice (including the next
paragraph) shall be included in all copies or substantial portions of the
Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT.  IN NO EVENT SHALL
THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING
FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.
```

## Other dependencies

### PulseAudio Rust bindings

The Linux audio-activity observer uses `libpulse-binding` 2.30.1 and `libpulse-sys` 1.23.0 from [pulse-binding-rust](https://github.com/jnqnfe/pulse-binding-rust) by Lyndon Brown. These crates are available under MIT or Apache-2.0. The MIT notice follows. The PulseAudio client library is supplied by the Linux distribution and linked dynamically.

```text
Copyright (c) 2019 Lyndon Brown

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

### Dependency inventory

The Cargo manifest and lockfile identify the Rust dependencies. Each dependency retains its original license and notices. The Riot Games root certificate in `windows/riotgames.pem` comes from [Riot Games' developer documentation](https://developer.riotgames.com/docs/lol#root-certificatessl-errors) and is used only for the optional local health connection.
