# Bardwidth v0.17.0

## Dark mode, themes and custom colors

Open **Settings → Appearance** to choose the look of the player.

- Added **Light**, **Dark** and **Follow system** modes. Existing libraries retain the original light appearance until another mode is selected.
- Added **Green**, **Navy**, **Teal**, **Slate** and **Amber** preset themes, each available in light and dark mode. Selecting a preset turns off the custom accent override.
- Added an optional **Custom accent color** with a color picker and hex entry. Select **Apply color** or press **Enter** to use a typed hex value.
- Apply appearance changes immediately and save them for the next launch.
- Adapt text, hover and selection colors for readable controls with light or dark accents. Warning and error indicators retain their status colors.
- Apply the selected appearance across the player, queue, library, filters, settings and dialogs.
- Added **Reset appearance** to restore light mode and the original green accent.
- Updated the appearance screenshots using the native interface with clearly labeled sample data.

Appearance is a separate update following v0.16.0. Changing it keeps playback, library contents and music preferences in place.

## Install or update

On Windows, open **Settings → Check for updates → Update and restart**. Automatic update checks remain optional and are off by default.

For a new installation, download **Bardwidth-Windows-x64-full.zip**, extract all files and open **Bardwidth.exe**. Keep the files together. The full download includes verified playback helpers and recognition models. The compatibility ZIP remains available for existing v0.13 installations.

The Linux portable archive is also available. Production Linux package feeds still require recovery of the package-signing key or a reviewed trust migration. The appearance update does not change that publishing requirement.

## Verification scope

The [validated appearance build](https://github.com/HaytamElbouhmidi/Bardwidth/actions/runs/49130014937) passed formatting, Clippy with warnings treated as errors, and both desktop builds.

- Windows unit suite: 495 passed, 0 failed.
- Linux unit suite: 528 passed, 0 failed.
- Native interface capture: 11 screens rendered and reviewed, including Light, Dark, custom accents, presets, profiles and a dialog.
- Additional native capture, audio activity, package and recognition-model checks passed in the workflow.

The appearance checks cover saved preferences, older-library compatibility, valid and invalid hex input, and foreground contrast across presets and custom accent extremes. The [native screenshot fixture](https://github.com/HaytamElbouhmidi/Bardwidth/blob/main/tests/ui_screenshots/README.md) renders the actual interface with sample data. These screenshots do not establish live game-recognition or audio-hardware results.

**Follow system** uses the desktop preference exposed to the native window. Availability depends on the desktop session, with Light used when no preference is reported. Explicit Light and Dark modes are available on both platforms.

Windows publisher signing and Microsoft Store publication still require the existing identity setup. Windows may continue to show a SmartScreen warning for the direct download.
