# Bardwidth v0.16.0

## More reliable playback

- Temporary online failures now retry with a bounded delay. Service rate limits hold new online requests while already prepared tracks remain usable.
- Stop cancels pending playback, including a playlist import that finishes later. Pause keeps a prepared selection without replacing it with an older saved song.
- Local preparation, device recovery, calls and session locking share playback ownership, so an automatic recovery does not undo a manual pause.
- Added optional **Keep track volumes more consistent**. Static measured gain preserves the normal volume control and does not rewrite music files.
- Added bounded local audio fingerprints to help recognize a recently played recording under misleading upload titles. Automatic starts recheck the prepared song against recent history.

## Better control of the followed activity

- Added a native window picker on Windows and X11. A selected window stays pinned until it closes, becomes unavailable or the user selects another source. Covered and minimized windows do not provide fresh pixel evidence.
- Added an output scope for other-app audio. The default follows Bardwidth's playback output, with **All audio outputs** available for virtual routing and streaming setups.
- Calls and unrelated media now retain their independent preferences when both are active. Verified game helper processes remain part of the game, while browsers and launchers stay separate.
- Added supported controller input to optional idle handling through XInput on Windows and readable joystick devices on Linux. Settings shows availability.
- Improved corroborated menu reading and retained useful bounded text from dense screens. Original-image recognition results remain separately measured.
- Adjusted queue timer handling for a small icon beside a corroborated League client timer. The rule still requires the expected status, clock, genre and screen position.

## Music discovery and library recovery

- Added per-filter exclusion counts and explanations for incompatible choices.
- Expanded the reviewed source catalog to 42 releases, including 36 with reviewed creator-streaming permission. Of those, 27 are game-derived. Anime with streaming permission remains a limited selection.
- Added per-launcher scan details and saved-game availability status. Games on disconnected drives remain listed.
- Added library export, import and last-good backup recovery. Recovery preserves a damaged original, and a second instance cannot overwrite the active writer's library.
- Added an explicit diagnostic report with bounded state history. It excludes screen contents, personal paths, document titles, music identities and device names.
- Updated the primary screenshots using the actual native interface and clearly labeled sample data.

## Windows update recovery

Updates initiated from this version keep a durable recovery record and retain the previous files until the replacement has rendered its window. Startup failure triggers rollback. The retained **Bardwidth-recovery.exe** can complete an interrupted replacement. The older updater that installs v0.16 cannot gain this protection retroactively.

Open **Settings → Check for updates → Update and restart**. Automatic checking remains optional and is off by default. New installations should use **Bardwidth-Windows-x64-full.zip**, extract all files and open **Bardwidth.exe**. The smaller ZIP remains compatible with the existing v0.13 updater.

## Verification and remaining limits

The [scenario verification matrix](https://github.com/HaytamElbouhmidi/Bardwidth/blob/main/docs/scenarios-v0.16.0.md) records the relevant regressions and platform limits. The [gameplay evaluation guide](https://github.com/HaytamElbouhmidi/Bardwidth/blob/main/tools/gameplay/README.md) separates original images from constructed tests. The [controlled resource workload](https://github.com/HaytamElbouhmidi/Bardwidth/blob/main/tests/resources/README.md) measures selection and analysis without claiming actual game frame rates.

Recognition still depends on available capture, readable evidence and supported layouts. The exact current top 50 most-played games in every Steam tag remain unaudited. Physical Windows call, lock, controller, audio-device and multi-monitor interactions still require desktop validation. Native Wayland uses the explicit desktop sharing picker.

The [v0.16 original-image report](https://github.com/HaytamElbouhmidi/Bardwidth/blob/main/tests/gameplay/REPORT-0.16.0.md) records the remaining scene misses and queue readings that did not arrive within the local freshness limits. Constructed controls and single-frame results do not establish a timing guarantee for every real game.

Windows publisher signing and Microsoft Store publication still require an identity-verified account, so SmartScreen may continue to show a warning. Linux production package feeds remain blocked by the missing signing key and need a reviewed trust migration. The Linux portable archive remains available. These external requirements have not been bypassed.
