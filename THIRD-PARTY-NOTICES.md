# Third-party notices

Version 1.0.0

Bardwidth is distributed under the GNU General Public License, version 3 only.

## Pixel-art covers

The following artists dedicated their work to the public domain under [CC0 1.0 Universal](https://creativecommons.org/publicdomain/zero/1.0/). Bardwidth uses square crops of their scenes for tracks without usable artwork. The six PNGs are embedded in the executable. Open **Settings → Credits** to see the covers and follow the links to the original packs.

- **KARSIORI STUDIO** made the cabin for **Any mood** and the peaks for **Epic** in [Mountains](https://karsiori.itch.io/free-pixel-art-mountains-tileset-and-backgrounds), the trees for **Tense** in [Woods](https://karsiori.itch.io/woods-tileset-and-background), and the skyline for **Somber** in [City Landscape Version 2](https://karsiori.itch.io/free-pixel-art-city-landscape-version-2-parralax).
- **Vladimir Hovakimyan (Val_DeMar)** made the glowing tree for **Ambient** in [Ambient Forest](https://val-demar.itch.io/ambient-forest).
- **Gianqui** made the sunset for **Energetic** in [Pixel Skies](https://gianqui.itch.io/pixel-skies).

## ytm-rs

Bardwidth incorporates portions of the ytm-rs AAC playback preparation code by grapedjuice and the ytm-rs contributors. The original code is available at [ytm-rs commit 6c0f1b9](https://github.com/grapedjuice/ytm-rs/tree/6c0f1b92950f9a7ebca778ce435466bacc1f583e) under GPL-3.0-only. Bardwidth adapts this code for the in-memory decoder, limits parsing and retains the upstream attribution.

## Playback components

For v0.19.0, the full Windows download includes unmodified official yt-dlp and Node.js releases with their upstream license notices. Bardwidth validates the executable hashes before use. Linux, compatibility downloads and source builds can obtain the same pinned components from their upstream sites on first use. The exact release versions and hashes appear in `src/youtube_runtime.rs`.

- [yt-dlp release source and licenses](https://github.com/yt-dlp/yt-dlp/releases/tag/2026.12.12)
- [Node.js release source and notices](https://github.com/nodejs/node/tree/v24.24.0)


## On-device text recognition

Bardwidth v0.19.0 combines the original [ocrs detector by Robert Knight](https://huggingface.co/robertknight/ocrs) with the official PaddlePaddle recognition models below. All distributed ONNX graphs and learned weights remain unchanged on disk. Bardwidth verifies exact sizes and SHA-256 values before loading them.

| Distributed model | Original source | Bytes | SHA-256 |
| --- | --- | ---: | --- |
| `vision/text-detection.onnx` | Robert Knight, ocrs text detector | 2,499,479 | `a917b23dbd9524b465df7e922641b3ff2981623df4ded5a0234004ef2fee7cfe` |
| `vision/text-recognition.onnx` | PaddlePaddle, PP-OCRv6 tiny | 4,462,639 | `9ef676d6ed3c88256a2d92c640c44f25b0c40947e111b14b8be8f594091563e6` |
| `assets/models/en-ppocrv5-rec.onnx`, embedded in the executable | PaddlePaddle, English PP-OCRv5 mobile | 7,848,423 | `b5f833dfc5d0eb71da397b4efa06ebeee9b431b690a47d6af40d77d8eabc557f` |

### Robert Knight detector

The original detector and its in-memory adaptation are separately licensed under [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/). Bardwidth retains Robert Knight's attribution. From v0.18.0, `src/game_text/detector_model.rs` adapts the verified detector in memory to a spatial shape of 384 rows by 640 columns, from the original 800 rows by 600 columns. The adaptation changes the input and output spatial dimensions and twelve integer crop endpoints. Learned weights, biases, operator attributes and classification thresholds remain unchanged. This adaptation by Haytam Elbouhmidi remains available under CC BY-SA 4.0. The original detector file is never rewritten.

### PaddleOCR recognizers and dictionaries

The recognition models and dictionaries are by PaddlePaddle and the PaddleOCR contributors. Their official model cards declare Apache-2.0. Bardwidth preserves the original model bytes and uses its own bounded Rust preprocessing and CTC decoding. The v6 model is the external primary recognizer. The English v5 model is embedded for bounded retries of queue text and sparse racing banners, so the archive retains the two existing external model filenames.

| Component | Pinned source | SHA-256 |
| --- | --- | --- |
| PP-OCRv6 tiny ONNX | [Model revision 2612ab3](https://huggingface.co/PaddlePaddle/PP-OCRv6_tiny_rec_onnx/resolve/2612ab37152ae0a677521bae4e1e3d4fb4cf7c30/inference.onnx) | `9ef676d6ed3c88256a2d92c640c44f25b0c40947e111b14b8be8f594091563e6` |
| PP-OCRv6 configuration and dictionary source | [inference.yml at the same revision](https://huggingface.co/PaddlePaddle/PP-OCRv6_tiny_rec_onnx/resolve/2612ab37152ae0a677521bae4e1e3d4fb4cf7c30/inference.yml) | `66170210bad538e83fff3c4a3867e547d6bf20b50d64b20347c4b913f3034ea1` |
| English PP-OCRv5 mobile ONNX | [Model revision 3fafbc3](https://huggingface.co/PaddlePaddle/en_PP-OCRv5_mobile_rec_onnx/resolve/3fafbc3b5dcf93dd72add9f48368be8a3a2cd33b/inference.onnx) | `b5f833dfc5d0eb71da397b4efa06ebeee9b431b690a47d6af40d77d8eabc557f` |
| English PP-OCRv5 configuration | [inference.yml at the same revision](https://huggingface.co/PaddlePaddle/en_PP-OCRv5_mobile_rec_onnx/resolve/3fafbc3b5dcf93dd72add9f48368be8a3a2cd33b/inference.yml) | `27e91d0582f40168aa218303c76e184bc78fa7a5d105aad0cfbad8458b441067` |
| English PP-OCRv5 dictionary | [PaddleOCR commit 71e87f7](https://raw.githubusercontent.com/PaddlePaddle/PaddleOCR/71e87f7bc45b115aa7f47252d604c0a2b78c817b/ppocr/utils/dict/ppocrv5_en_dict.txt) | `e025a66d31f327ba0c232e03f407ae8d105e1e709e7ccb3f408aa778c24e70d6` |

The v6 dictionary in `src/game_text/ppocrv6_dictionary.txt` preserves the 6,904 entries from the official configuration as UTF-8, one entry per line. Its SHA-256 is `c5cbe34ef40c29c4df07ed012bf96569cb69a2d2a01a07027e9f13cb832bd9cd`. The 436-entry v5 dictionary in `src/game_text/en_ppocrv5_dictionary.txt` matches the official dictionary and configuration.

License declarations are retained in the official [v6 model card](https://huggingface.co/PaddlePaddle/PP-OCRv6_tiny_rec_onnx/blob/2612ab37152ae0a677521bae4e1e3d4fb4cf7c30/README.md) and [v5 model card](https://huggingface.co/PaddlePaddle/en_PP-OCRv5_mobile_rec_onnx/blob/3fafbc3b5dcf93dd72add9f48368be8a3a2cd33b/README.md). The upstream PaddleOCR Apache 2.0 license text and copyright notice follow unchanged.

```text
                                 Apache License
                           Version 2.0, January 2004
                        http://www.apache.org/licenses/

   TERMS AND CONDITIONS FOR USE, REPRODUCTION, AND DISTRIBUTION

   1. Definitions.

      "License" shall mean the terms and conditions for use, reproduction,
      and distribution as defined by Sections 1 through 9 of this document.

      "Licensor" shall mean the copyright owner or entity authorized by
      the copyright owner that is granting the License.

      "Legal Entity" shall mean the union of the acting entity and all
      other entities that control, are controlled by, or are under common
      control with that entity. For the purposes of this definition,
      "control" means (i) the power, direct or indirect, to cause the
      direction or management of such entity, whether by contract or
      otherwise, or (ii) ownership of fifty percent (50%) or more of the
      outstanding shares, or (iii) beneficial ownership of such entity.

      "You" (or "Your") shall mean an individual or Legal Entity
      exercising permissions granted by this License.

      "Source" form shall mean the preferred form for making modifications,
      including but not limited to software source code, documentation
      source, and configuration files.

      "Object" form shall mean any form resulting from mechanical
      transformation or translation of a Source form, including but
      not limited to compiled object code, generated documentation,
      and conversions to other media types.

      "Work" shall mean the work of authorship, whether in Source or
      Object form, made available under the License, as indicated by a
      copyright notice that is included in or attached to the work
      (an example is provided in the Appendix below).

      "Derivative Works" shall mean any work, whether in Source or Object
      form, that is based on (or derived from) the Work and for which the
      editorial revisions, annotations, elaborations, or other modifications
      represent, as a whole, an original work of authorship. For the purposes
      of this License, Derivative Works shall not include works that remain
      separable from, or merely link (or bind by name) to the interfaces of,
      the Work and Derivative Works thereof.

      "Contribution" shall mean any work of authorship, including
      the original version of the Work and any modifications or additions
      to that Work or Derivative Works thereof, that is intentionally
      submitted to Licensor for inclusion in the Work by the copyright owner
      or by an individual or Legal Entity authorized to submit on behalf of
      the copyright owner. For the purposes of this definition, "submitted"
      means any form of electronic, verbal, or written communication sent
      to the Licensor or its representatives, including but not limited to
      communication on electronic mailing lists, source code control systems,
      and issue tracking systems that are managed by, or on behalf of, the
      Licensor for the purpose of discussing and improving the Work, but
      excluding communication that is conspicuously marked or otherwise
      designated in writing by the copyright owner as "Not a Contribution."

      "Contributor" shall mean Licensor and any individual or Legal Entity
      on behalf of whom a Contribution has been received by Licensor and
      subsequently incorporated within the Work.

   2. Grant of Copyright License. Subject to the terms and conditions of
      this License, each Contributor hereby grants to You a perpetual,
      worldwide, non-exclusive, no-charge, royalty-free, irrevocable
      copyright license to reproduce, prepare Derivative Works of,
      publicly display, publicly perform, sublicense, and distribute the
      Work and such Derivative Works in Source or Object form.

   3. Grant of Patent License. Subject to the terms and conditions of
      this License, each Contributor hereby grants to You a perpetual,
      worldwide, non-exclusive, no-charge, royalty-free, irrevocable
      (except as stated in this section) patent license to make, have made,
      use, offer to sell, sell, import, and otherwise transfer the Work,
      where such license applies only to those patent claims licensable
      by such Contributor that are necessarily infringed by their
      Contribution(s) alone or by combination of their Contribution(s)
      with the Work to which such Contribution(s) was submitted. If You
      institute patent litigation against any entity (including a
      cross-claim or counterclaim in a lawsuit) alleging that the Work
      or a Contribution incorporated within the Work constitutes direct
      or contributory patent infringement, then any patent licenses
      granted to You under this License for that Work shall terminate
      as of the date such litigation is filed.

   4. Redistribution. You may reproduce and distribute copies of the
      Work or Derivative Works thereof in any medium, with or without
      modifications, and in Source or Object form, provided that You
      meet the following conditions:

      (a) You must give any other recipients of the Work or
          Derivative Works a copy of this License; and

      (b) You must cause any modified files to carry prominent notices
          stating that You changed the files; and

      (c) You must retain, in the Source form of any Derivative Works
          that You distribute, all copyright, patent, trademark, and
          attribution notices from the Source form of the Work,
          excluding those notices that do not pertain to any part of
          the Derivative Works; and

      (d) If the Work includes a "NOTICE" text file as part of its
          distribution, then any Derivative Works that You distribute must
          include a readable copy of the attribution notices contained
          within such NOTICE file, excluding those notices that do not
          pertain to any part of the Derivative Works, in at least one
          of the following places: within a NOTICE text file distributed
          as part of the Derivative Works; within the Source form or
          documentation, if provided along with the Derivative Works; or,
          within a display generated by the Derivative Works, if and
          wherever such third-party notices normally appear. The contents
          of the NOTICE file are for informational purposes only and
          do not modify the License. You may add Your own attribution
          notices within Derivative Works that You distribute, alongside
          or as an addendum to the NOTICE text from the Work, provided
          that such additional attribution notices cannot be construed
          as modifying the License.

      You may add Your own copyright statement to Your modifications and
      may provide additional or different license terms and conditions
      for use, reproduction, or distribution of Your modifications, or
      for any such Derivative Works as a whole, provided Your use,
      reproduction, and distribution of the Work otherwise complies with
      the conditions stated in this License.

   5. Submission of Contributions. Unless You explicitly state otherwise,
      any Contribution intentionally submitted for inclusion in the Work
      by You to the Licensor shall be under the terms and conditions of
      this License, without any additional terms or conditions.
      Notwithstanding the above, nothing herein shall supersede or modify
      the terms of any separate license agreement you may have executed
      with Licensor regarding such Contributions.

   6. Trademarks. This License does not grant permission to use the trade
      names, trademarks, service marks, or product names of the Licensor,
      except as required for reasonable and customary use in describing the
      origin of the Work and reproducing the content of the NOTICE file.

   7. Disclaimer of Warranty. Unless required by applicable law or
      agreed to in writing, Licensor provides the Work (and each
      Contributor provides its Contributions) on an "AS IS" BASIS,
      WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or
      implied, including, without limitation, any warranties or conditions
      of TITLE, NON-INFRINGEMENT, MERCHANTABILITY, or FITNESS FOR A
      PARTICULAR PURPOSE. You are solely responsible for determining the
      appropriateness of using or redistributing the Work and assume any
      risks associated with Your exercise of permissions under this License.

   8. Limitation of Liability. In no event and under no legal theory,
      whether in tort (including negligence), contract, or otherwise,
      unless required by applicable law (such as deliberate and grossly
      negligent acts) or agreed to in writing, shall any Contributor be
      liable to You for damages, including any direct, indirect, special,
      incidental, or consequential damages of any character arising as a
      result of this License or out of the use or inability to use the
      Work (including but not limited to damages for loss of goodwill,
      work stoppage, computer failure or malfunction, or any and all
      other commercial damages or losses), even if such Contributor
      has been advised of the possibility of such damages.

   9. Accepting Warranty or Additional Liability. While redistributing
      the Work or Derivative Works thereof, You may choose to offer,
      and charge a fee for, acceptance of support, warranty, indemnity,
      or other liability obligations and/or rights consistent with this
      License. However, in accepting such obligations, You may act only
      on Your own behalf and on Your sole responsibility, not on behalf
      of any other Contributor, and only if You agree to indemnify,
      defend, and hold each Contributor harmless for any liability
      incurred by, or claims asserted against, such Contributor by reason
      of your accepting any such warranty or additional liability.

   END OF TERMS AND CONDITIONS

   APPENDIX: How to apply the Apache License to your work.

      To apply the Apache License to your work, attach the following
      boilerplate notice, with the fields enclosed by brackets "[]"
      replaced with your own identifying information. (Don't include
      the brackets!)  The text should be enclosed in the appropriate
      comment syntax for the file format. We also recommend that a
      file or class name and description of purpose be included on the
      same "printed page" as the copyright notice for easier
      identification within third-party archives.

   Copyright (c) 2016 PaddlePaddle Authors. All Rights Reserved.

   Licensed under the Apache License, Version 2.0 (the "License");
   you may not use this file except in compliance with the License.
   You may obtain a copy of the License at

       http://www.apache.org/licenses/LICENSE-2.0

   Unless required by applicable law or agreed to in writing, software
   distributed under the License is distributed on an "AS IS" BASIS,
   WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
   See the License for the specific language governing permissions and
   limitations under the License.
```

### OCR runtime libraries

The [ocrs engine](https://github.com/robertknight/ocrs), [RTen runtime and rten-onnx parser](https://github.com/robertknight/rten) use the MIT or Apache-2.0 license. Their original licenses and notices remain applicable.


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

## Music reference tables

The offline tables in `data/reference` combine the sources below with curated lists by Haytam Elbouhmidi. Bardwidth keeps names, spellings, categories and simple popularity grades. It includes no descriptions, artwork, lyrics or audio. Exact versions and limits are recorded in the [reference record](https://github.com/HaytamElbouhmidi/Bardwidth/blob/main/data/reference/SOURCES.md).

- `anime.tsv` is derived from the [Anime Offline Database](https://github.com/manami-project/anime-offline-database) by manami-project, made available under the [Open Database License 1.0](https://opendatacommons.org/licenses/odbl/1-0/) with contents under the [Database Contents License 1.0](https://opendatacommons.org/licenses/dbcl/1-0/). The derived table remains available under the Open Database License.
- `games.tsv` includes names from the [SteamDB dataset](https://github.com/leinstay/steamdb) by leinstay under GPL-3.0, and from the [libretro database](https://github.com/libretro/libretro-database) by the libretro contributors under [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/). Names were folded, merged and graded.
- `artists.tsv` includes names and genres from English Wikipedia articles through the [Wikipedia biography dataset](https://github.com/DavidGrangier/wikipedia-biography-dataset) by Rémi Lebret, David Grangier and Michael Auli, under [CC BY-SA 3.0](https://creativecommons.org/licenses/by-sa/3.0/). Genres were reduced to Bardwidth's categories. The table is available under CC BY-SA 4.0.
- `films.tsv` includes names from [Filming Locations of the World](https://github.com/Flightmussy/filmmap-dataset), dedicated to the public domain under [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/).

The following sources use the MIT license:

- [AMQ Artists DB](https://github.com/xSardine/AMQ-Artists-DB), Copyright (c) 2021 xSardine, in `anime-songs.tsv` and `artists.tsv`
- [titledb](https://github.com/blawar/titledb), Copyright (c) 2019 Blake Warner, in `games.tsv`
- [Wikipedia movie data](https://github.com/prust/wikipedia-movie-data), Copyright (c) 2016 Peter Rust, in `films.tsv`

Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated documentation files (the "Software"), to deal in the Software without restriction, including without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.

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
