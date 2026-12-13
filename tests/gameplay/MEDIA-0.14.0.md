# Media source evidence

Version 0.14.0  
Haytam Elbouhmidi, Mechanical Engineer

`game_media::classify(executable, title)` identifies a foreground source hint. `MediaContext` includes `genre`, `source`, `game_title`, and `evidence`.

| Evidence | Meaning | Integration behavior |
| --- | --- | --- |
| `GameplayTitle` | The title has structured gameplay evidence or identifies a playable browser game | Existing title-based genre behavior may apply |
| `HudRequired` | The application and provider title suggest a video or shared surface, but no game is identified | Keep genre `Auto`, keep `game_title` empty, and suppress motion fallback until a real gameplay cue is confirmed |

Generic Twitch channel names, YouTube video titles, dedicated Discord pop-outs, shared-content surfaces, and unknown Remote Play feeds use `HudRequired`. A broadcaster, participant, or console name is not converted into a game name. Explicit chat, meeting, participant-gallery, planning, settings, music, promotional, and offline titles are excluded.

The source label is a title heuristic. It does not authenticate the website, prove that a stream is playing, identify every shared layout, or inspect private service APIs. The test cases are constructed title regressions rather than a claim that every client version emits the same window title. Ambiguous source-only contexts need the production HUD classifier and temporal confirmation. They must not regain a game genre through the raw window title elsewhere in the pipeline.

This distinction follows the actual source capabilities. [Discord can share an application or entire screen and offers a separate stream pop-out](https://support.discord.com/hc/en-us/articles/360040816151-Go-Live-and-Screen-Share). [Teams can open shared content in a new window](https://support.microsoft.com/en-us/teams/meetings/present-content-in-microsoft-teams-meetings), while its other pop-outs may contain chat, captions, or meeting participants. [Twitch treats the broadcaster's title and game category as separate fields](https://help.twitch.tv/s/article/stream-from-browser?language=en_US). A generic source title therefore supplies no reliable game identity by itself.
