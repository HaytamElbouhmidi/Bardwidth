# Bardwidth v0.14.1

## Matchmaking queues and faster mood readings

- Added **Waiting for match** as a distinct game state. Supported searching, waiting-for-players and match-found cues select calm music instead of carrying over the previous match's combat mood.
- Added automatic recognition of the League client window before the separate game process opens. Selecting a scanned or manually added League game also includes its recognized matchmaking client. Windowed and borderless use remain supported.
- Added focused reads of small matchmaking labels from the original game pixels. A reduced full-screen image can otherwise make those labels too small to recognize.
- The **Current mood** panel now shows a useful first estimate promptly. **Estimate · checking fresh cues** distinguishes that reading from a confirmed cue. Calm, Steady or Intense remains visible when the energy is known before a particular music mood.
- Current mood stays visible during document work, text editing, browsing and idle or minimal screens. When screen information is unavailable, the panel keeps a labeled calm estimate. Manual music settings also remain visible when automatic sync is off.
- Known document and text apps keep their activity labels in fullscreen. Their calm estimate guides a new Play request and Follow screen selections, while existing Keep playing and Pause choices remain respected.
- Recognition models warm up while automatic detection is enabled. The reader keeps one snapshot in flight and adapts its capture interval between 0.75 and 2 seconds.
- Fixed the live reading disappearing between scheduled screen captures. Cached frames retain their original capture time, and unavailable sources stop displaying live cues.
- Confirmed waiting can start a calm transition after the current song has played for 5 seconds, using a short cue hold and a fade of up to 2 seconds. Ordinary gameplay keeps its existing transition safeguards.
- A prepared waiting track is cancelled if the queue ends before its audio is ready. Explicit song choices and restored playback retain their priority across online buffering.

## Fewer repeated songs

- Automatic picks exclude the current song, queued copies and up to 128 recordings played or skipped within four hours. This history survives restarts and song-cache rotation.
- Playback matching recognizes common upload variations such as Official Audio and artist Topic channels without changing saved rating keys. Distinct covers, remixes and unrelated generic soundtrack titles remain separate.
- Discovery excludes repeated recordings before its result limit, tries varied searches when a result batch has too few fresh songs, and keeps the existing category and permission filters.
- Explicit Play, queue requests and saved-session playback can still replay a recent song. Recent history expires, and finite libraries receive a clear explanation when all available choices were recently played.

## Update

On Windows, open **Settings → Check for updates → Update and restart**. For a new installation, download **Bardwidth-Windows-x64-full.zip**, extract it and open **Bardwidth.exe**. Keep the extracted files together. The full download includes the verified playback helpers and recognition models.

Existing v0.13 installations can use the same update controls through the compatibility ZIP. The Linux portable archive is also included. The source archive for this tag provides the corresponding GPLv3 source.

## Verification and limits

The regression checks cover queue-to-game transitions, actual OCR worker timing, source freshness, short false cues and cancellation of delayed music changes. Original player queue screenshots and ordinary gameplay controls are evaluated separately from constructed HUD fixtures. The reports and reproduction instructions are in [the gameplay evaluation guide](https://github.com/HaytamElbouhmidi/Bardwidth/blob/main/tools/gameplay/README.md).

Focused capture recognized all four Dota 2 queue examples in the development set and produced no false waiting labels across five ordinary gameplay controls. A real OCR worker replay took **3.263 seconds** to identify Waiting when starting with the normal full-frame scan and then checking the focused region. It took **1.377 seconds** when starting directly with that focused region.

The timing results measure specific images on the evaluation host. They do not guarantee that every game, HUD layout, language or computer will produce a recognized cue in the same time. Live League-client screenshot coverage remains incomplete. Online audio preparation can also take longer than mood recognition.

Windows publisher signing and Microsoft Store setup are still outstanding, so SmartScreen can still show a warning. Linux system update feeds remain blocked by the unavailable package-signing key. This release does not change either trust requirement.
