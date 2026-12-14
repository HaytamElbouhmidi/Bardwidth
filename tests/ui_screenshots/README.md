# Bardwidth v0.20.0 native UI screenshots

Author: Haytam Elbouhmidi, Mechanical Engineer

These screenshots render the production `App::paint` interface in an eframe window with the Glow renderer. The test requests each image through `ViewportCommand::Screenshot` and saves the returned `Event::Screenshot` pixels as a PNG at 1160 × 740 pixels. The profile panel is the production `ProfileEditor`.

The library, song metadata, matchmaking reading, adaptive playback decision, launcher reports, monitors, local League connection status, output device and controller status are explicit sample data. The app displays a sample-data notice in every image. The test does not read a real library, start the playback worker, check for updates, fetch artwork, connect to League or open a screen capture source. It does not establish recognition quality, monitor handoff behavior, physical audio or controller support.

## Captured views

The test retains the eleven existing scenario names and adds three views for the current controls. All fourteen images are generated from the current production UI in a new versioned output directory.

| Views | What is visible |
|---|---|
| Queue and mood, Light queue, Dark queue | The provisional **Possible next songs** list, selection reasons and the current adaptive playback decision |
| Resume last song | An idle sample session with the explanation that Play starts a fresh contextual selection and the separate **Resume last song** button |
| Monitor follow | The **Follow the game's display (automatic)** selector opened with real pointer input, including two sample display choices |
| League game data | The expanded production preference for local match events and player state, enabled by default, with a sample unavailable status while matchmaking |
| Existing appearance, filter, profile, dialog, scan and playback views | Light and Dark modes, five theme presets, a custom accent, song editing, game scan reports, music filters and playback preferences |

Settings and profile views use actual scroll input. Expandable sections and the monitor selector use actual pointer input against text laid out by the app. Required labels must be visible before the screenshot request. The monitor view also requires an open popup and both display choices in its foreground text. No replacement interface is drawn for the captures.

## Retained v0.20.0 development capture

[Workflow run 49205037630](https://github.com/HaytamElbouhmidi/Bardwidth/actions/runs/49205037630) captured the complete fourteen-image set from source `c24cda8cea3c299fc6b1befa10b1892171dd001a`. The exact PNG bytes are retained in [docs/screenshots/v0.20.0](../../docs/screenshots/v0.20.0), with the original [artifact manifest](manifest-0.20.0.json), [integrity verification](verification-0.20.0.json) and [visual review](review-0.20.0.json).

The manifest SHA-256 is `d2c15f4c14db0b51ce7383e35470a464239fe205650c7fb05895aee1b848925e`. All fourteen byte counts, PNG hashes, 1160 × 740 dimensions and four compiled-source hashes were verified. The Dark queue, Resume last song, automatic monitor popup, League game-data preference and custom accent views were inspected. Their controls and sample-data banners are visible, with no concrete defect requiring another render.

This is a development checkpoint. It is not a production release, a physical multi-monitor demonstration or a measured live League of Legends ARAM: Mayhem session. Native runtime outcomes and the retained local Reader timing failure are recorded in the [runtime report](../gameplay/RUNTIME-REPORT-0.20.0.md).

## Generate on Linux

Install Xvfb and an OpenGL implementation such as Mesa, then run:

```bash
xvfb-run -a -s "-screen 0 1280x800x24" env \
  LIBGL_ALWAYS_SOFTWARE=1 \
  BARDWIDTH_SCREENSHOT_DIR="$PWD/artifacts/ui-0.20.0" \
  cargo test --locked ui::screenshots::native_ui_screenshots \
  -- --ignored --exact --test-threads=1
```

The output directory contains fourteen PNG images and `manifest.json`. The manifest records the package version, renderer, viewport dimensions, sample descriptions, required labels, requested pointer and scroll actions, PNG byte counts and SHA256 hashes. It also records hashes of the UI, profile, appearance and fixture sources embedded at compilation. GitHub repository, workflow, commit, run and attempt fields are included when that environment is available and are `null` for an ordinary local run.

The test fails if the renderer returns the wrong dimensions, a required control is not visible, an image cannot be saved or rendering exceeds its time limit. The **Bardwidth-UI-0.20.0** artifact from the **Desktop builds** workflow contains the generated output. A release screenshot set must retain the exact artifact bytes and its workflow provenance. Rendering a fixture is separate from passing the playback, capture and recognition runtime gates.

## Historical captures

Existing images and manifests remain unchanged. The [v0.18.0 manifest](manifest-0.18.0.json), [v0.17.0 manifest](manifest-0.17.0.json) and [v0.16.0 manifest](manifest-0.16.0.json) preserve their original image hashes and workflow provenance. A new screenshot set uses a new versioned directory and repository filenames rather than replacing historical evidence.

These viewport screenshots do not verify an operating system's title-bar decoration.
