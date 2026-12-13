# Bardwidth v0.17.1

## Dark mode, themes and custom colors

Open **Settings → Appearance** to choose the look of Bardwidth. This patch includes the appearance controls introduced in [v0.17.0](https://github.com/HaytamElbouhmidi/Bardwidth/releases/tag/v0.17.0) and adds a matching theme request for the native window frame.

- Choose **Light**, **Dark** or **Follow system**. Existing libraries retain the original light appearance until another mode is selected.
- Choose **Green**, **Navy**, **Teal**, **Slate** or **Amber** as a preset theme in either light or dark mode. Selecting a preset turns off the custom accent override.
- Enable **Custom accent color** to use the color picker or enter an exact hex color. Select **Apply color** or press **Enter** to use a typed value.
- Apply appearance changes immediately and save them for the next launch.
- Keep primary controls, selected items and highlights readable with light or dark accents. Warning and error indicators retain their status colors.
- Use the selected appearance throughout the player, queue, library, filters, settings and dialogs.
- Select **Reset appearance** to restore Light mode and the original Green theme.

Appearance changes keep playback, library contents and music preferences in place. The [appearance guide](https://github.com/HaytamElbouhmidi/Bardwidth#appearance) includes reviewed native screenshots labeled v0.17.0.

## Native window frame

The app now sends the selected light or dark theme to the native window alongside the interface colors. **Follow system** releases that explicit override so the window can follow the desktop preference. Native title-bar styling depends on the operating system and window manager accepting the request.

The interface body remains the same as v0.17.0. Existing screenshot files and their [review manifest](https://github.com/HaytamElbouhmidi/Bardwidth/blob/main/tests/ui_screenshots/manifest-0.17.0.json) retain their original version and provenance.

## Install or update

On Windows, open **Settings → Check for updates → Update and restart**. Automatic checks remain optional and are off by default.

For a new installation, download **Bardwidth-Windows-x64-full.zip**, extract all files and open **Bardwidth.exe**. Keep the files together. The full download includes verified playback helpers and recognition models. The compatibility ZIP remains available for existing v0.13 installations.

The Linux portable archive is also available. Production Linux package feeds still require recovery of the package-signing key or a reviewed trust migration. This patch preserves that publishing requirement.

## Verification scope

The appearance regression tests cover saved preferences, older-library compatibility, hex input, foreground contrast and native window theme commands. The [native screenshot fixture](https://github.com/HaytamElbouhmidi/Bardwidth/blob/main/tests/ui_screenshots/README.md) renders the production interface with sample data. Viewport screenshots do not verify operating-system title-bar decoration, live game recognition or physical audio hardware.

**Follow system** uses the desktop preference exposed to the native window. Availability depends on the desktop session, with Light used for the interface when no preference is reported. Explicit Light and Dark modes remain available.

Windows publisher signing and Microsoft Store publication still require the existing identity setup. Windows may continue to show a SmartScreen warning for the direct download.
