# Bardwidth v0.23.0 activity recordings

Author: Haytam Elbouhmidi

Bardwidth v0.23.0 follows the pace of any game from two things: how loud the game itself is, and how much its picture changes. These files hold those numbers from seven free games that I ran on an Ubuntu desktop. They contain no picture, no sound and no game files.

Each file has two rows of two-digit hexadecimal numbers.

| Row | Rate | Meaning |
| --- | --- | --- |
| 1 | 20 per second | Peak level of the game's own sound in half decibels above -80 dB |
| 2 | 4 per second | Share of the picture that changed since the last one, times 250 |

| File | Game | What happens |
| --- | --- | --- |
| `shooter-doom.txt` | Chocolate Doom with Freedoom Phase 1 | Fights, a walk through empty corridors, then more fights |
| `shooter-arena.txt` | OpenArena with four computer players | One fight without a break |
| `ski-race.txt` | Extreme Tux Racer | Menu, a downhill race, then the results |
| `platformer.txt` | SuperTux | Running, jumping and falling into gaps |
| `space-shooter.txt` | Chromium B.S.U. | Half a minute of play, then the game is over |
| `puzzle.txt` | Frozen-Bubble | A slow game with steady music |
| `adventure.txt` | Flight of the Amazon Queen | A long conversation, an escape, an explosion and the credits |

The test `recorded_games_are_read_the_way_they_were_played` in `src/action.rs` replays them through the production code. The stretches it checks come from watching the recorded pictures.

| Stretch | v0.23.0 reads it as | v0.22.0 read it as |
| --- | --- | --- |
| Doom, fights at 0:15 to 1:00 | Action, over 90 % of the time | One steady level. As a listed shooter, action for 53 % of the time |
| Doom, corridors at 1:52 to 1:57 | Not action | One steady level. As a listed shooter, action for 100 % of the time |
| Arena fight, 0:20 to 2:45 | Action, over 95 % | One steady level. As a listed shooter, action for 67 % of the time |
| Ski race, 0:20 to 1:20 | Action, over 95 % | One steady level |
| Results after the race | Quiet, over 95 % | One steady level |
| Conversation in the adventure | Never action | One steady level |
| Escape in the adventure | Action, over 70 % | One steady level |
| Puzzle | Never action | One steady level |

v0.22.0 only told quiet from busy in games it listed as shooters, survival games and MOBAs, and in role-playing, adventure and sandbox games. Every other game kept one steady level.

Show how your own numbers are read, one character for each second:

```sh
BARDWIDTH_ACTION_DIR=/absolute/folder/with/files \
  cargo test --locked action::tests::show_recorded_games -- --ignored --exact --nocapture
```

Run the complete app logic beside a real game and print what it notices and plays:

```sh
BARDWIDTH_WATCH_SECONDS=60 \
  cargo test --locked watch_a_real_game -- --ignored --nocapture
```

## Limits

- Seven recordings of two to three minutes cannot represent every game. They were made with the games' own demos and simple keyboard scripts, not by a person.
- The numbers show how much is going on. They cannot tell a boss from an ordinary fight, or a won match from a lost one. Text, health bars and data from the game still do that.
- Loud music in a menu can look like action. A new game therefore needs a clearer signal during its first 45 seconds.
- Windows uses the level meter of the operating system. It is compiled and tested in the build workflow, but these recordings come from Linux.
