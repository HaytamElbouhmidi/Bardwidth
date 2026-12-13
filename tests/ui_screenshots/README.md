# Bardwidth v0.17.1 native UI screenshots

Author: Haytam Elbouhmidi

These screenshots render the production `App::paint` interface in an eframe window with the Glow renderer. The test requests each image through `ViewportCommand::Screenshot` and saves the returned `Event::Screenshot` pixels as a PNG at 1160 × 740 pixels.

The library, song metadata, matchmaking reading, launcher reports, output device and controller status are explicit sample data. The app displays a sample-data notice in every image. This test does not read a real library, start the playback engine, check for updates, fetch artwork or open a screen capture source. It does not establish recognition quality or verify physical audio and controller hardware.

The generated files show the native light and dark appearances, appearance controls and a custom accent alongside the player. Existing feature captures cover the automatic queue and current mood, expanded launcher scan reports, playback preferences, and music category filters. Settings and game reports use actual scroll input. Expandable sections use actual pointer input against text laid out by the app. No replacement interface is drawn for the screenshots.

## Generate on Linux

Install Xvfb and an OpenGL implementation such as Mesa, then run:

```bash
xvfb-run -a -s "-screen 0 1280x800x24" env \
  LIBGL_ALWAYS_SOFTWARE=1 \
  BARDWIDTH_SCREENSHOT_DIR="$PWD/artifacts/ui-0.17.1" \
  cargo test --locked ui::screenshots::native_ui_screenshots \
  -- --ignored --exact --test-threads=1
```

The output directory contains PNG images and a JSON manifest with the version, renderer, viewport size, sample descriptions and validation limits. The test fails if the renderer returns the wrong image dimensions, an expandable control is unavailable, a screenshot cannot be saved, or rendering exceeds its time limit.

The **Bardwidth-UI-0.17.1** artifact from the **Desktop builds** workflow contains the current generated images. The reviewed captures already in `docs` remain labeled v0.17.0. Their [v0.17.0 manifest](manifest-0.17.0.json) records the original hashes and workflow provenance. The patch changes the native window theme request without changing the interface body. A viewport screenshot does not verify an operating system's title-bar decoration. The historical [v0.16.0 manifest](manifest-0.16.0.json) retains the hashes and workflow provenance of the earlier screenshots.
