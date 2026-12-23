# Bardwidth v0.23.0 activity recordings

Author: Haytam Elbouhmidi

Bardwidth v0.23.0 follows the pace of any game from two things: how loud the game itself is, and whether its picture moves. These files hold those numbers from free games that I ran on an Ubuntu desktop. They contain no picture, no sound and no game files.

Each file has two rows of two-digit hexadecimal numbers.

| Row | Rate | Meaning |
| --- | --- | --- |
| 1 | 20 per second | Peak level of the game's own sound in half decibels above -80 dB |
| 2 | 4 per second | Share of the picture that changed since the last one, times 250 |

| File | Game | What happens |
| --- | --- | --- |
| `shooter-doom.txt` | Chocolate Doom with Freedoom Phase 1 | Fights, a walk through empty corridors, then more fights |
| `shooter-arena.txt` | OpenArena with four computer players | One fight without a break |
| `shooter-duel.txt` | OpenArena with two computer players | They meet, separate and meet again. The game wrote down the time of every hit |
| `ski-race.txt` | Extreme Tux Racer | Menu, a downhill race, then the results |
| `car-race.txt` | TORCS | A race, then the car stands still |
| `platformer.txt` | SuperTux | Running, jumping and falling into gaps |
| `space-shooter.txt` | Chromium B.S.U. | Half a minute of play, then the game is over |
| `puzzle.txt` | Frozen-Bubble | A slow game with steady music |
| `adventure.txt` | Flight of the Amazon Queen | A long conversation, an escape, an explosion and the credits |
| `soundtrack.txt` | Put together from the recordings above and the loudness of a song | Walking around under a soundtrack, with three fights |

The tests `recorded_games_are_read_the_way_they_were_played` and `a_recorded_fight_is_noticed_within_seconds` in `src/action.rs` replay them through the production code, at the recorded volume and turned down by 12 and 24 decibels. The stretches they check come from watching the recorded pictures second by second and from the hits the game wrote down.

| Stretch | v0.23.0 reads it as |
| --- | --- |
| Doom, fights at 0:15 to 1:00 and 2:06 to 2:27 | Action all the time |
| Doom, empty corridors at 1:44 to 1:51 | Quiet all the time |
| Arena fight, 0:20 to 2:45 | Action, 96 % |
| Duel, four fights from 1.5 seconds after the first hit | Action all the time |
| Ski race, 0:30 to 1:20 | Action all the time |
| Results after the ski race and the car that stands still | Quiet all the time |
| Puzzle with loud music | Quiet all the time |
| Conversation in the adventure, 0:45 to 1:20 | Quiet, 99 % |
| Walking under a soundtrack, 0:10 to 1:00 and 1:28 to 2:03 | Never action |
| Three fights under a soundtrack | Action all the time |

v0.22.0 only told quiet from busy in games it listed as shooters, survival games and MOBAs, and in role-playing, adventure and sandbox games. Every other game kept one steady level.

## How the numbers were chosen

I tried the settings on 21 recordings with 2 to 3 minutes each, on the same recordings at lower volume, on long sessions put together from them, and on eight soundtracks. One more Doom run stayed out of this and was only used to check the result.

| Runs | Fight time read as action | Calm time read as action | Time until a fight was noticed |
| --- | --- | --- | --- |
| Five Doom runs | 94 % | 8 % | 0.8 to 4.3 seconds. Two of ten short fights were missed |
| Three duels | 95 % | 10 % | 0.8 to 3.5 seconds. One of nine short fights was missed |
| Six games with a soundtrack and three fights each | 98 % | 10 % | 0.8 to 4 seconds |
| The Doom run that stayed out | 71 % | 13 % | 2 and 7.5 seconds. One of three was missed |
| Twelve minutes of calm after fights | | 0 % | |
| Eight soundtracks without any fight | | 34 % | |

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

- These recordings cannot represent every game. They were made with the games' own demos, computer players and simple keyboard scripts, not by a person.
- A soundtrack that swings between very quiet and very loud can still look like action while you only walk around. Three of the eight soundtracks did so for more than half of the time, four for less than a fifth.
- An exciting moment in a picture that stands still is not noticed. The escape in the adventure game is one.
- In a game that never pauses, the fight slowly becomes the usual state. Ten minutes of Doom fights in a row were read as action for 58 % of the time, ten minutes in the arena for 79 %.
- The numbers show how much is going on. They cannot tell a boss from an ordinary fight, or a won match from a lost one. Text, health bars and data from the game still do that.
- Windows uses the level meter of the operating system. It is compiled and tested in the build workflow, but these recordings come from Linux.
