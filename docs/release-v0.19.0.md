# Bardwidth v0.19.0

This release expands local screen reading, adds confirmed health-meter changes as a combat cue, and gives existing Linux package users an explicit path to portable updates.

**Recognition coverage remains partial.** A separate independent follow-up missed all seven positive scenes, despite the targeted improvements and successful native validation. The exact results and remaining misses are recorded below.

## Screen text and game context

- The on-device text reader now uses the pinned official PP-OCRv6 tiny recognition model. A separate English PP-OCRv5 model is embedded in the application for bounded retries of eligible queue text and sparse racing banners.
- Focused queue captures retain their original pixel geometry. Recognition keeps separate columns and controls apart, while joining overlapping fragments of the same line.
- Simulation and racing contexts can scan the left control panel at a suitable portrait resolution. The reader keeps the original screen positions when classifying those controls.
- Opposed choice controls and aligned inventory filters can establish a menu when their independent supporting rows are present. Explicit dialogue and cinematic controls keep their interruption response.
- Corroborated scorecards can produce **Results** when the visible text establishes a completed match without establishing who won. Bardwidth does not invent a victory or defeat from an obscured heading.
- Recognition remains bounded by capture age, image dimensions and the number of text regions. Expired or incomplete readings do not become fresh scene evidence.

Models, dictionaries and upstream revisions are recorded in [THIRD-PARTY-NOTICES.md](https://github.com/HaytamElbouhmidi/Bardwidth/blob/main/THIRD-PARTY-NOTICES.md). The portable archives still use the same two external model filenames as previous releases. The additional English model is inside the executable.

## Visible health and combat cues

- Low-health reading now checks supported visible health-meter geometry as well as the existing screen-edge effect.
- Boss-meter reading supports additional framed bars and aligned paired meters, with checks for surrounding borders, placement and nearby player-resource meters.
- A new temporal combat cue follows the same visible meter across captures and requires confirmed loss of health. Static bars, an isolated fill flicker and unrelated screen motion do not satisfy that cue.
- Temporal evidence resets when capture is lost, the source or game context changes, or a fresh lifecycle reading interrupts the scene. Saved screenshot cues keep their existing priority.

These are guarded visual cues for supported HUD patterns. Screen recognition still depends on the visible game layout, capture permissions and readable evidence. It does not provide a game-state API or complete coverage of every game.

## Linux package migration

The portable installer now provides an explicit migration for the original APT, RPM and pacman package layout. After closing Bardwidth and downloading the current installer from the [Linux setup guide](https://github.com/HaytamElbouhmidi/Bardwidth#linux-setup), run:

```bash
python3 bardwidth-install-portable.py --migrate-package
```

This selects a verified portable copy through your account's **Bardwidth** application-menu entry. The original system package, repository configuration and trusted key remain in place. Music files, the saved library, profiles and preferences stay in their existing locations. Running `/usr/bin/bardwidth` still opens the system package.

A supported portable copy already installed in `~/.local/opt/Bardwidth` can be reused after its directory permissions, application resources, model hashes and generated launcher are checked. The installer accepts the reviewed model pins for both v0.18 and v0.19. Customized or colliding launchers require the manual installation path.

To restore the system package's menu entry, run:

```bash
python3 bardwidth-install-portable.py --restore-package-launcher
```

The portable launcher is retained as an inactive backup. Restoring the menu entry does not remove the portable application or roll back saved data.

## Install or update

On Windows, open **Settings → App updates → Check for updates → Update and restart**. For a new installation, extract **Bardwidth-Windows-x64-full.zip** and open **Bardwidth.exe**. Keep the extracted files together. The smaller compatibility ZIP remains available to existing v0.13 updaters.

On Linux, portable installations from v0.18 can use the same controls. For a new installation, follow the [portable setup instructions](https://github.com/HaytamElbouhmidi/Bardwidth#linux-setup). For a manual update, close Bardwidth, extract **Bardwidth-Linux-x64.tar.gz** into a new empty folder you own and open **Bardwidth** there. Update any desktop launcher that points to the previous folder.

Automatic update checks remain optional and are off by default. Downloading and installing requires an explicit update action. The updater runs under the current account and verifies the selected release. Updates started from Windows v0.16 or later and Linux v0.18 or later keep recovery files until the replacement has rendered its window. An earlier updater cannot gain that recovery protection retroactively during its first update.

Light, Dark, Follow system, preset themes and custom accents remain available under **Settings → Appearance**. Existing appearance, playback-device and music preferences are retained.

## Recognition verification

The final v0.19 release-profile replay retains the existing **54 images, 19 positive labels and 35 controls**. A single Full pass matches **11 of 19** positive labels exactly. Production-region discovery on the same still images matches **12 of 19**. Both produce **zero false scenes across the 35 controls**. The earlier pre-card snapshots are preserved separately under their original source hashes.

Both modes report only **Results** for the VALORANT images labeled Victory and Defeat. Those two observations remain exact-label mismatches. Discovery still abstains on the Hollow Knight boss and menu and all three combat-labeled stills. The original labels have not been relaxed. The [recognition report](https://github.com/HaytamElbouhmidi/Bardwidth/blob/main/tests/gameplay/REPORT-0.19.0.md) records the source hashes, individual readings and remaining misses.

These retained images were inspected during development. Sequential discovery reads regions of unchanged still images and does not measure live capture latency, asynchronous Reader acceptance or temporal combat. The separate [visual evidence report](https://github.com/HaytamElbouhmidi/Bardwidth/blob/main/tests/gameplay/VISUAL-REPORT-0.19.0.md) records static component checks and genuine successive-frame investigations.

The first evaluation of a separately frozen 24-image unseen selection recognized **0 of 3 Menu examples** and produced **zero false scenes across 21 controls**. That first result is preserved. After inspection and targeted repair, the final development replay recognizes **2 of 3 menus**, still with no false control scenes. The shop remains missed. These later results are explicitly development-exposed. This selection contains no positive boss, low-health, combat or match-outcome labels.

A new independent 12-image follow-up recognizes **0 of 7 positives**, comprising **0 of 4 Menu** and **0 of 3 Planning** examples. All seven abstain, with **zero false scenes across five controls**. The parser was not retuned after this result. Broad recognition remains an unresolved coverage limitation.

Both native jobs passed in [run 49165187599](https://github.com/HaytamElbouhmidi/Bardwidth/actions/runs/49165187599) at production source `44930e04329e558799cfe9e4f0df75f8f1654cbe`, with **585 Windows** and **628 Linux** unit tests passing and zero failures. Both platforms passed all **nine required Reader cases**, packaged-model checks and their applicable package and integration gates.

Maximum capture-to-observation age in those supplied-pixel Reader cases was **628.094 ms on Windows** and **500.542 ms on Linux**, within the unchanged 2.5-second lifecycle freshness limit. Those ages do not measure physical screen capture. The supplementary League queue and lobby observations remain low-resolution frames from one clip and do not establish coverage of a current native League client. The [final Reader record](https://github.com/HaytamElbouhmidi/Bardwidth/blob/main/tests/gameplay/reader-final-0.19.0.json) retains all observations and native source hashes.

## Publishing requirements

The original Linux package-signing private key is still unavailable. Production APT, RPM and pacman feeds cannot advance under that identity until the key is recovered or a replacement identity receives a separate, explicit trust migration. The portable migration above does not change package-manager trust. The system installer continues to reject a stale feed before changing package configuration.

Trusted Windows publisher signing still requires the maintainer's configured Azure signing account, validated certificate profile and publisher identity. Microsoft Store publication still requires a reserved Partner Center product, its exact identity values, certification and Store flight testing. The packaging scripts prepare and verify the requested payload, but they do not create those accounts or publish an approved Store listing. Direct downloads may still show an unknown-publisher or SmartScreen warning.

The remaining external setup is documented in [Windows publishing](https://github.com/HaytamElbouhmidi/Bardwidth/blob/main/docs/windows-publishing.md) and [release maintenance](https://github.com/HaytamElbouhmidi/Bardwidth/blob/main/docs/release-maintenance.md).
