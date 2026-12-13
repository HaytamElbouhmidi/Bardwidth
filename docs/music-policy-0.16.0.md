# Bardwidth v0.16.0 music-source review

Haytam Elbouhmidi, Mechanical Engineer

Review date: 13 December 2026

## Scope and result

I expanded the source catalog from 27 to 42 exact official releases. The current catalog contains 27 game-derived tracks, seven anime-derived tracks and eight general-music NCS tracks. Of these, 36 have reviewed creator-streaming permission at the recording level. Enabling both Streaming-safe music and YouTube game music only permits the 27 game-derived tracks. Anime with Streaming-safe music has one reviewed starting track, so it remains a small intersection.

The new selection adds Metroid, Kirby, Destiny, Dark Souls, Cobalt Core, Outer Wilds, Minecraft and Hollow Knight material alongside dance, jazz and quieter NCS music. Mood and energy values are my matching tags, informed by the publisher descriptions. They are independent from source identity and permission.

The [v0.16.0 catalog](../data/music-sources-0.16.0.json) stores each release URL, exact video ID, source category, creator-use decision and credit. I retained individual review dates for the 27 identities checked on 12 December. I reviewed the 15 additions and both provider policies on 13 December. The [v0.14.0 review](music-policy-0.14.0.md) remains the record for the original selection.

## Creator permissions and limits

[GameChops](https://gamechops.com/about/) permits credited uses of its recordings in creator videos, livestreams and VODs. It excludes specified uses, including advertisements, branded content and music-first compilations. Its recording permission does not grant rights to the underlying compositions. Composition owners may make claims.

[NCS terms](https://ncs.io/usage-policy/terms), dated 4 December 2026, permit independent creators to use eligible NCS music in their own platform videos and streams with credits. They prohibit standalone redistribution and music-player content. Other uses can require separate licensing. Permission can change and platform claims remain possible.

Bardwidth does not grant a licence or promise claim-free use. It checks exact reviewed uploads and provides the attribution needed to assess the linked creator policy. A title, channel label, editable genre, cover version or saved proof field does not authorize an unknown upload.

## Anime intersection

[Coffee Date's Gotta Catch 'Em All!](https://gamechops.com/gotta-catch-em-all-pokemon-lofi/) is a specific GameChops cover of the Pokémon Indigo League anime theme. The publisher page supplies the exact YouTube video and credits John Siegler and John Loeffer. The provider's current creator-use policy applies to the GameChops recording with the same composition-rights limitations described above.

I classify this exact release as anime. The Pokémon franchise name does not turn it into a video game composition. The YouTube game-only filter rejects this release even if a user changes its title or genre to mention games. The six existing original anime releases still supply category evidence only and remain excluded from Streaming-safe mode.

## Added exact releases

| Release | Performer | Origin | Official release | Video ID |
| --- | --- | --- | --- | --- |
| Ridley | Tune in With Chewie | Super Metroid | [GameChops](https://gamechops.com/ridley/) | `0M5lTNGc8FU` |
| Dedede's Theme | Tudd and General Offensive | Kirby's Dream Land | [GameChops](https://gamechops.com/dededes-theme/) | `DQoiq2Qr120` |
| Metroid Prime Frigate | GLASYS | Metroid Prime | [GameChops](https://gamechops.com/metroid-prime-frigate-darkwave-glasys-cover/) | `D6kj4hA4flU` |
| Deep Stone Lullaby | Tune in With Chewie | Destiny 2: Beyond Light | [GameChops](https://gamechops.com/deep-stone-lullaby-destiny-lofi/) | `YZLSXNyohME` |
| Majula | Tune in With Chewie | Dark Souls 2 | [GameChops](https://gamechops.com/majula-dark-souls-lofi/) | `h63VfwWwRMY` |
| Gravity Well | The Icarus Kid | Cobalt Core | [GameChops](https://gamechops.com/gravity-well-cobalt-core-remix/) | `nQ4XudES8is` |
| Outer Wilds | Helynt | Outer Wilds | [GameChops](https://gamechops.com/outer-wilds/) | `RIj8_d1qJWI` |
| Pigstep | Curly | Minecraft | [GameChops](https://gamechops.com/pigstep-minecraft-lofi-cover/) | `IuqOrEKqTdE` |
| City of Tears | The Icarus Kid | Hollow Knight | [GameChops](https://gamechops.com/city-of-tears-hollow-knight-remix/) | `6ukhvnyr_34` |
| Gusty Garden Galaxy | The Icarus Kid and 88bit | Super Mario Galaxy | [GameChops](https://gamechops.com/gusty-garden-galaxy/) | `QAbnPth3V50` |
| Gotta Catch 'Em All! | Coffee Date | Pokémon Indigo League | [GameChops](https://gamechops.com/gotta-catch-em-all-pokemon-lofi/) | `9bZjRfk6hVA` |
| On & On (feat. Daniel Levi) | Cartoon, Jéja, Daniel Levi | General music | [NCS](https://ncs.io/onandon) | `K4DyBUG242c` |
| Shine | Spektrem | General music | [NCS](https://ncs.io/shine) | `n4tK7LYFxI0` |
| Symbolism | Electro-Light | General music | [NCS](https://ncs.io/symbolism) | `__CRWE-L45k` |
| Cruising | Dosi and Aisake | General music | [NCS](https://ncs.io/cruising) | `qjElWBGZou4` |

## Maintenance and verification

I review additions against the primary release page and current provider policy before adding an exact video ID. I record category evidence separately from permission, preserve canonical credits and keep the individual review date. Album mixes are not treated as evidence for every similarly named individual upload.

A withdrawn permission is removed or set to false in a subsequent catalog revision. Runtime approval always comes from the bundled current catalog, so an older saved proof cannot override a changed decision. This file is a versioned review, not a live legal-status service.

Policy tests check unique source identities, required source and credit fields, the expected filter intersections, edited metadata, copied proof, local files, bounded discovery queries and the Pokémon anime/game boundary. Playback availability and regional restrictions are handled by the normal online preparation and retry path. This review establishes source identity and policy evidence, not successful playback from every network or region.
