# Third-party notices

Bardwidth is distributed under the GNU General Public License, version 3 only.

## ytm-rs

Bardwidth incorporates portions of the ytm-rs AAC playback preparation code by grapedjuice and the ytm-rs contributors. The original code is available at [ytm-rs commit 6c0f1b9](https://github.com/grapedjuice/ytm-rs/tree/6c0f1b92950f9a7ebca778ce435466bacc1f583e) under GPL-3.0-only. Bardwidth adapts this code for the in-memory decoder, limits parsing and retains the upstream attribution.

## Playback components

On first YouTube playback, Bardwidth obtains unmodified official yt-dlp and Node.js releases and validates the executable hashes before use. These executables come from their upstream sites. The exact release versions and hashes appear in `src/youtube_runtime.rs`.

- [yt-dlp release source and licenses](https://github.com/yt-dlp/yt-dlp/releases/tag/2026.12.06)
- [Node.js release source and notices](https://github.com/nodejs/node/tree/v24.24.0)


## On-device text recognition

The Windows and Linux packages include unmodified OCR model weights from [ocrs by Robert Knight](https://huggingface.co/robertknight/ocrs), separately licensed under [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/). The workflow records the upstream files and their SHA-256 checksums. The [ocrs engine](https://github.com/robertknight/ocrs) uses the MIT or Apache-2.0 license.

## Other dependencies

The Cargo manifest and lockfile identify the Rust dependencies. Each dependency retains its original license and notices. The Riot Games root certificate in `windows/riotgames.pem` comes from [Riot Games' developer documentation](https://developer.riotgames.com/docs/lol#root-certificatessl-errors) and is used only for the optional local health connection.
