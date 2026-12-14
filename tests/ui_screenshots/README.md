# Bardwidth v0.21.0 native UI captures

Author: Haytam Elbouhmidi

These images render the production `App::paint` interface in an eframe window using Glow. The screenshots come directly from `ViewportCommand::Screenshot` and `Event::Screenshot`. They include the normal 1160 × 740 pixel window and the supported 960 × 600 pixel minimum size.

The sample library, playlists, folder paths, game reading and device status are labeled as sample data in the interface. The capture fixture does not start the playback engine, load a personal library, request online artwork or open a real screen source.

## Screenshot coverage

| Area | Captures |
| --- | --- |
| Now playing | Light, Dark and the minimum window size |
| Library | Songs, folders, filters, excluded music and song actions |
| Imports | Local music, a YouTube song and a YouTube playlist |
| Playlists and queue | Individual selections, actual Select all, manual requests and suggestions |
| Game sync | Detection, expanded launcher reports and game rules |
| Settings | Appearance, custom accent, audio, backups, diagnostics and updates |
| Motion | The actual animation setting turned off |

The tests use actual pointer input to expand sections, select playlist tracks, enable verbose logging, copy diagnostics and turn off interface animations. Separate interaction tests check that the grouped navigation works at the minimum window size and that a color reset keeps the saved motion setting. The native motion tour rejects unexpected playback commands.

## Generate screenshots

On Linux, install Xvfb, Xauth and an OpenGL implementation such as Mesa, then run from the repository root:

```bash
xvfb-run -a -s "-screen 0 1280x800x24" env \
  LIBGL_ALWAYS_SOFTWARE=1 \
  BARDWIDTH_SCREENSHOT_DIR="$PWD/artifacts/ui-0.21.0" \
  cargo test --locked ui::screenshots::native_ui_screenshots \
  -- --ignored --exact --test-threads=1
```

The output includes PNGs and `manifest.json`, which records the source, version, sample descriptions and viewport size of every capture. The test fails when a required control is unavailable, an actual interaction fails, the renderer returns unexpected dimensions or an image cannot be saved.

## Record animations

The motion test records native frames while clicking through navigation and opening the color preview. A third recording turns off **Interface animations** using the real checkbox, then opens and closes the same panel without a transition. Frame images are encoded after the native recording so PNG compression does not interrupt the transitions.

```bash
xvfb-run -a -s "-screen 0 1280x800x24" env \
  LIBGL_ALWAYS_SOFTWARE=1 \
  BARDWIDTH_MOTION_DIR="$PWD/artifacts/ui-motion-0.21.0" \
  cargo test --locked ui::screenshots::native_motion_recordings \
  -- --ignored --exact --test-threads=1

python3 -m pip install Pillow==13.0.0
python3 tools/ui/make_gifs.py \
  artifacts/ui-motion-0.21.0 \
  artifacts/ui-0.21.0
```

The encoder preserves the observed frame timing, uses one GIF palette to avoid color flicker and adds an 800 ms hold before each loop. `motion-manifest.json` records the frame counts and final file hashes. GIFs demonstrate interface behavior, not application resource use or gameplay performance.

## Published images

The current README uses the reviewed [v0.21.0 screenshots](../../docs/now-playing-dark-v0.21.0.png) and native GIF recordings in `docs`. Old UI PNGs are removed from the current tree. Historical JSON manifests retain the provenance of screenshots in earlier commits.

The captures show the native Linux interface. Shared navigation, music controls, themes and motion settings use the same production UI on Windows. Platform-specific device and update text follows the system running the capture. These fixtures do not verify operating system title bars, live recognition, physical audio devices or controllers.
