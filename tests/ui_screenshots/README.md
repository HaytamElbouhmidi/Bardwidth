# Bardwidth v1.0.0 native UI captures

Author: Haytam Elbouhmidi

These images render the production `App::paint` interface in an eframe window using Glow. The screenshots come directly from `ViewportCommand::Screenshot` and `Event::Screenshot`. They include the normal 1160 × 740 pixel window and the supported 960 × 600 pixel minimum size.

The header shows **Sample data** in every capture. The library, playlists, folder paths, search results, sound levels, game reading and device status are invented for these images. The capture fixture does not start the playback engine, load a personal library, contact YouTube, request online artwork or open a real screen source. Sample YouTube artwork is a generated pattern. Tracks without artwork display the same [CC0 mood covers](../../assets/moods/README.md) as a real library. The sample songs have different mood tags so the queue shows how those covers change.

## Screenshot coverage

| Area | Captures |
| --- | --- |
| Now playing | First launch, an empty local library, light and dark themes, the minimum window size and the Not right? menu |
| Search | Library and YouTube results with their source, language and version |
| Library | Songs, folders, categories, languages, skipped versions, excluded music, song actions and Undo |
| Imports | Local music and a YouTube song |
| Playlists and queue | A loaded playlist with its check marks, a playlist in its own order, one that plays alone, manual requests, suggestions and recently played songs |
| Game sync | The activity of a sample game, an explanation opened by the pointer, expanded launcher reports and rules for one game |
| Settings | Appearance, custom accent, audio, backups, diagnostics, updates, keyboard shortcuts and [cover credits](../../docs/settings-credits-v1.0.0.png) in both window sizes |
| Motion | The actual animation setting turned off |

The tests use actual pointer input to expand sections, rest on a choice until its explanation opens, enable verbose logging, copy diagnostics and turn off interface animations. Separate interaction tests check that the grouped navigation works at the minimum window size and that a color reset keeps the saved motion setting. The native motion tours use the pointer and the clipboard like a person, check the result of every step and reject unexpected playback commands.

## Generate screenshots

On Linux, install Xvfb, Xauth and an OpenGL implementation such as Mesa, then run from the repository root:

```bash
xvfb-run -a -s "-screen 0 1280x800x24" env \
  LIBGL_ALWAYS_SOFTWARE=1 \
  BARDWIDTH_SCREENSHOT_DIR="$PWD/artifacts/ui-1.0.0" \
  cargo test --locked ui::screenshots::native_ui_screenshots \
  -- --ignored --exact --test-threads=1
```

The output includes PNGs and `manifest.json`, which records the source, version, sample descriptions and viewport size of every capture. The test fails when a required control is unavailable, an actual interaction fails, the renderer returns unexpected dimensions or an image cannot be saved.

## Record animations

The motion test records native frames in six tours. The first clicks through navigation. The second shows the player while a sample song plays. The third replays the recorded [Doom run](../action/README.md) through the production activity reading at five times its speed, then rests on a choice until its explanation opens. The fourth pastes the link of a sample playlist, loads it, removes one check mark, drags a song to the top and plays nothing else. The saved playlist changes through the same code as in the app, while the songs and the loading time are invented. The fifth leaves one song language out with two clicks. The last turns off **Interface animations** with the real switch and opens **Now playing** as a still page. Frame images are encoded after the native recording so PNG compression does not interrupt the transitions.

```bash
xvfb-run -a -s "-screen 0 1280x800x24" env \
  LIBGL_ALWAYS_SOFTWARE=1 \
  BARDWIDTH_MOTION_DIR="$PWD/artifacts/ui-motion-1.0.0" \
  cargo test --locked ui::screenshots::native_motion_recordings \
  -- --ignored --exact --test-threads=1

python3 -m pip install Pillow==13.0.0
python3 tools/ui/make_gifs.py \
  artifacts/ui-motion-1.0.0 \
  artifacts/ui-1.0.0
```

The encoder preserves the observed frame timing, uses one GIF palette from the whole recording to avoid color flicker and adds an 800 ms hold before each loop. `motion-manifest.json` records the frame counts and final file hashes. GIFs demonstrate interface behavior, not application resource use or gameplay performance.

## Published images

The current README uses the reviewed [v1.0.0 screenshots](../../docs/now-playing-dark-v1.0.0.png) and native GIF recordings in `docs`. Old UI PNGs are removed from the current tree. Historical JSON manifests retain the provenance of screenshots in earlier commits.

The captures show the native Linux interface. Shared navigation, music controls, themes and motion settings use the same production UI on Windows. Platform-specific device and update text follows the system running the capture. These fixtures do not verify operating system title bars, live recognition, physical audio devices or controllers.
