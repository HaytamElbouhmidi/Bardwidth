# Bardwidth v0.18.0

## Portable Linux updates

Linux portable installations now have the same **Check for updates** and **Update and restart** controls as Windows. Open **Settings → App updates** to check when you are ready.

- A verified one-time Linux installer creates a separate application folder and an app-menu launcher under the current account. It refuses to overwrite existing installations or launchers.
- Automatic checking remains optional and is off by default. Enabling it checks once at startup. Downloading and installing still requires an explicit update action.
- The portable updater verifies the expected release archive, its SHA-256 checksum and its contents before changing application files.
- Updates run with the current account. Package-managed copies and managed system locations use the distribution's updater.
- The previous application files remain available until the replacement renders its window. Failed startup triggers recovery to the previous build.
- Music files, the saved library, ratings, profiles and appearance preferences remain separate from the application files.
- The update action waits for scans and imports to finish and for library warnings to be resolved before it can start.

The [Linux setup guide](https://github.com/HaytamElbouhmidi/Bardwidth#linux-setup) describes installation and update choices. Existing Linux versions through v0.17.1 require one download of the current portable archive to get the native updater.

## Playback recovery

- Automatic queue startup can try another eligible song when a local file is missing or unreadable. Retries are limited.
- If the saved local song cannot open, Play returns to normal selection for the current context.
- A failed direct song selection keeps the file's playback error visible.
- Switching to a local song cancels an earlier online start that is still being prepared.

## Screen text and queue reading

- Ordinary landscape text captures now retain more detail. The on-device detector uses an input shape matched to the capture budget, with prepacked weights.
- Shooter games have a focused top-center scan for a searching status and its elapsed clock.
- Corroborated queue statuses remain readable when a nearby close-button icon is included in the OCR text. Explicit wording, timer evidence and screen placement are still required.
- Release checks now include the original Dota 2, legacy League and VALORANT queue fixtures through the asynchronous Reader, with capture timestamps and the existing freshness limits.

The [recognition report](https://github.com/HaytamElbouhmidi/Bardwidth/blob/main/tests/gameplay/REPORT-0.18.0.md) records original-image results, timing variation and remaining misses. These focused regressions do not establish complete scene recognition across the game catalog.

## Install or update

On Windows, open **Settings → App updates → Check for updates → Update and restart**. New installations should extract **Bardwidth-Windows-x64-full.zip** and open **Bardwidth.exe**. Keep the extracted files together.

On Linux, follow the [portable installer instructions](https://github.com/HaytamElbouhmidi/Bardwidth#linux-setup), or extract **Bardwidth-Linux-x64.tar.gz** into a folder you own and run **Bardwidth** there. Portable installations from this release can use **Settings → App updates** for subsequent releases. If an interrupted update prevents the app from reopening, run `./bardwidth-recovery` from that folder when the recovery file is present.

For a manual Linux update, close the old copy, extract the current archive into a new empty folder, and open **Bardwidth** from the new folder. Your saved library and preferences are reused. Update any desktop launcher that still points to the old folder.

The release includes native v0.18.0 appearance screenshots with labeled sample data. Light, Dark, Follow system, preset themes and custom accents remain available under **Settings → Appearance**.

## Publishing requirements

Production Linux package feeds still require recovery of the original signing key or a reviewed replacement identity and trust migration. The system installer rejects stale feeds before package configuration changes. This release provides a portable update path without changing package-manager trust settings.

Windows publisher signing and Microsoft Store publication still require the existing identity setup. Windows may continue to show an unknown-publisher or SmartScreen warning for the direct download.
