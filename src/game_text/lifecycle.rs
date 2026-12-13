//! Bardwidth 0.15.0 | Explicit lifecycle cues with local layout corroboration.

use super::{GameGenre, HudLine, Situation};

pub(super) fn phase(genre: GameGenre, lines: &[HudLine]) -> Option<Situation> {
    let mut selected = None;
    for line in lines.iter().filter(|line| status(line)) {
        let reading = read(genre, line, lines).or_else(|| {
            matches!(
                line.text.as_str(),
                "respawning in"
                    | "respawn in"
                    | "you will respawn in"
                    | "attempting to"
                    | "reconnecting to"
                    | "connecting to"
                    | "connection"
                    | "you are"
                    | "match"
                    | "mission"
                    | "battle"
                    | "planning"
                    | "preparation"
            )
            .then(|| {
                lines
                    .iter()
                    .filter_map(|other| line.joined(other))
                    .find_map(|joined| read(genre, &joined, lines))
            })
            .flatten()
        });
        if let Some((priority, scene)) = reading {
            match selected {
                Some((old_priority, old_scene))
                    if priority == old_priority && old_scene != Some(scene) =>
                {
                    selected = Some((priority, None));
                }
                Some((old_priority, _)) if priority <= old_priority => {}
                _ => selected = Some((priority, Some(scene))),
            }
        }
    }
    selected.and_then(|(_, scene)| scene)
}

fn status(line: &HudLine) -> bool {
    !line.in_chat()
        && (14..=160).contains(&line.line_height)
        && (30..=960).contains(&line.center_y())
        && line.text.split_whitespace().count() <= 12
}

fn near(line: &HudLine, other: &HudLine) -> bool {
    !std::ptr::eq(line, other) && status(other) && line.near(other, 350, 600)
}

fn controls(line: &HudLine, lines: &[HudLine], groups: &[&[&str]]) -> usize {
    groups
        .iter()
        .filter(|labels| {
            lines
                .iter()
                .any(|other| near(line, other) && labels.contains(&other.text.as_str()))
        })
        .count()
}

fn countdown(line: &HudLine, lines: &[HudLine]) -> bool {
    lines.iter().any(|other| {
        near(line, other)
            && line.near(other, 180, 200)
            && (other.queue_clock || seconds(&other.text))
    })
}

fn seconds(text: &str) -> bool {
    let text = text
        .strip_suffix(" seconds")
        .or_else(|| text.strip_suffix(" sec"))
        .unwrap_or(text);
    if let Some((minutes, seconds)) = text.split_once(' ') {
        return (1..=2).contains(&minutes.len())
            && minutes.bytes().all(|byte| byte.is_ascii_digit())
            && seconds.len() == 2
            && seconds.bytes().all(|byte| byte.is_ascii_digit())
            && seconds.parse::<u8>().is_ok_and(|value| value < 60);
    }
    (1..=3).contains(&text.len())
        && text.bytes().all(|byte| byte.is_ascii_digit())
        && text
            .parse::<u16>()
            .is_ok_and(|number| (1..=999).contains(&number))
}

fn timed(phrase: &str, prefixes: &[&str]) -> bool {
    prefixes
        .iter()
        .any(|prefix| phrase.strip_prefix(prefix).is_some_and(seconds))
}

fn skip_instruction(phrase: &str, subject: &str) -> bool {
    let Some(prefix) = phrase.strip_suffix(subject) else {
        return false;
    };
    let prefix = prefix.trim_end();
    if matches!(prefix, "skip" | "hold to skip" | "press to skip") {
        return true;
    }
    let Some(key) = prefix
        .strip_prefix("press ")
        .or_else(|| prefix.strip_prefix("hold "))
        .and_then(|prefix| prefix.strip_suffix(" to skip"))
    else {
        return false;
    };
    !key.is_empty() && key.len() <= 12 && key.split_whitespace().count() <= 2
}

fn read(genre: GameGenre, line: &HudLine, lines: &[HudLine]) -> Option<(u8, Situation)> {
    let phrase = line.text.as_str();
    let banner = line.banner();
    let center = line.centered() && line.line_height >= 22;

    if banner
        && matches!(
            phrase,
            "attempting to reconnect" | "reconnecting to server" | "connecting to server"
        )
        || banner
            && matches!(
                phrase,
                "connection lost"
                    | "disconnected"
                    | "network connection lost"
                    | "connection interrupted"
            )
            && controls(
                line,
                lines,
                &[
                    &["reconnect", "retry connection", "retry", "reconnecting"],
                    &[
                        "leave match",
                        "return to menu",
                        "return to main menu",
                        "cancel",
                    ],
                ],
            ) >= 1
    {
        return Some((120, Situation::Reconnecting));
    }

    if banner
        && matches!(
            phrase,
            "match results"
                | "post match results"
                | "mission results"
                | "battle results"
                | "race results"
                | "results"
                | "scoreboard"
        )
        && controls(
            line,
            lines,
            &[
                &[
                    "play again",
                    "rematch",
                    "return to lobby",
                    "back to lobby",
                    "next match",
                    "continue",
                ],
                &[
                    "score",
                    "final score",
                    "kills",
                    "deaths",
                    "assists",
                    "rewards",
                    "experience",
                    "match duration",
                ],
            ],
        ) == 2
    {
        return Some((115, Situation::Results));
    }

    if center
        && timed(
            phrase,
            &[
                "respawning in ",
                "respawn in ",
                "you will respawn in ",
                "returning to battle in ",
            ],
        )
        || banner
            && matches!(phrase, "waiting to respawn" | "respawning")
            && (countdown(line, lines)
                || controls(
                    line,
                    lines,
                    &[&[
                        "respawn",
                        "respawn now",
                        "change loadout",
                        "spectate teammate",
                    ]],
                ) != 0)
    {
        return Some((100, Situation::Respawning));
    }

    if center
        && (phrase == "spectating"
            || phrase.strip_prefix("spectating ").is_some_and(|name| {
                !name.is_empty() && name.len() <= 45 && name.split_whitespace().count() <= 4
            }))
        && controls(
            line,
            lines,
            &[
                &[
                    "next player",
                    "previous player",
                    "next teammate",
                    "previous teammate",
                ],
                &[
                    "exit spectator mode",
                    "stop spectating",
                    "spectator camera",
                    "free camera",
                    "return to lobby",
                ],
            ],
        ) != 0
    {
        return Some((99, Situation::Spectating));
    }

    if banner
        && matches!(
            phrase,
            "you are downed" | "you are bleeding out" | "downed" | "waiting for revival"
        )
        && (controls(
            line,
            lines,
            &[
                &[
                    "revive",
                    "waiting for revive",
                    "hold to give up",
                    "give up",
                    "bleed out",
                    "call for help",
                ],
                &[
                    "hold e to give up",
                    "hold f to give up",
                    "hold x to give up",
                    "hold b to give up",
                ],
            ],
        ) != 0
            || countdown(line, lines))
    {
        return Some((98, Situation::Downed));
    }

    if status(line)
        && (line.lower() || banner)
        && (skip_instruction(phrase, "cutscene") || skip_instruction(phrase, "cinematic"))
        || banner
            && matches!(phrase, "cutscene" | "cinematic")
            && controls(
                line,
                lines,
                &[&[
                    "skip cutscene",
                    "skip cinematic",
                    "hold to skip",
                    "press to skip",
                ]],
            ) != 0
    {
        return Some((95, Situation::Cinematic));
    }

    if status(line) && (line.lower() || banner) && skip_instruction(phrase, "dialogue")
        || banner
            && matches!(
                phrase,
                "dialogue" | "conversation" | "choose a response" | "dialogue choices"
            )
            && controls(
                line,
                lines,
                &[
                    &[
                        "dialogue history",
                        "conversation log",
                        "skip dialogue",
                        "end conversation",
                    ],
                    &[
                        "auto advance",
                        "next dialogue",
                        "select response",
                        "confirm response",
                    ],
                ],
            ) != 0
        || line.lower()
            && phrase == "dialogue history"
            && controls(
                line,
                lines,
                &[
                    &["auto advance", "auto play", "auto"],
                    &["skip dialogue", "skip", "end conversation"],
                ],
            ) == 2
    {
        return Some((94, Situation::Dialogue));
    }

    if banner
        && matches!(
            phrase,
            "you are afk"
                | "you are idle"
                | "inactivity detected"
                | "you will be removed for inactivity"
        )
        && (countdown(line, lines)
            || controls(
                line,
                lines,
                &[&[
                    "continue playing",
                    "return to game",
                    "resume game",
                    "i am here",
                    "cancel removal",
                ]],
            ) != 0)
    {
        return Some((92, Situation::Idle));
    }

    if matches!(
        genre,
        GameGenre::Shooter | GameGenre::Strategy | GameGenre::Moba
    ) && (line.shooter_round_hud() || banner)
        && matches!(
            phrase,
            "preparation phase" | "prepare your defenses" | "deployment phase" | "setup phase"
        )
        && (countdown(line, lines)
            || controls(
                line,
                lines,
                &[&[
                    "ready",
                    "deploy",
                    "confirm deployment",
                    "end preparation",
                    "start round",
                ]],
            ) != 0)
    {
        return Some((85, Situation::Preparation));
    }

    if matches!(genre, GameGenre::Strategy | GameGenre::TurnBased)
        && banner
        && matches!(
            phrase,
            "planning phase" | "planning your turn" | "issue orders" | "your turn"
        )
        && controls(
            line,
            lines,
            &[
                &[
                    "end turn",
                    "confirm orders",
                    "execute orders",
                    "submit orders",
                ],
                &[
                    "action points",
                    "remaining actions",
                    "next unit",
                    "undo move",
                    "cancel orders",
                ],
            ],
        ) == 2
    {
        return Some((84, Situation::Planning));
    }

    if matches!(
        genre,
        GameGenre::ActionRpg
            | GameGenre::ActionAdventure
            | GameGenre::Shooter
            | GameGenre::Survival
    ) && center
        && matches!(phrase, "hidden" | "undetected" | "stealth mode")
        && controls(
            line,
            lines,
            &[&[
                "sneaking",
                "remain unseen",
                "visibility",
                "concealment",
                "crouched",
            ]],
        ) != 0
    {
        return Some((80, Situation::Stealth));
    }

    if banner
        && matches!(
            phrase,
            "crafting" | "crafting table" | "workbench" | "inventory" | "equipment"
        )
        && controls(
            line,
            lines,
            &[
                &["craft", "craft all", "craft item", "equip", "unequip"],
                &[
                    "recipes",
                    "recipe",
                    "ingredients",
                    "required materials",
                    "materials",
                    "carry weight",
                    "capacity",
                ],
                &[
                    "dismantle",
                    "sort inventory",
                    "crafting queue",
                    "item details",
                    "compare items",
                ],
            ],
        ) >= 2
    {
        return Some((83, Situation::Crafting));
    }

    if banner
        && matches!(
            phrase,
            "loadout selection" | "select loadout" | "character selection" | "agent selection"
        )
        && controls(
            line,
            lines,
            &[
                &["confirm loadout", "confirm selection", "lock in", "confirm"],
                &[
                    "primary weapon",
                    "secondary weapon",
                    "abilities",
                    "select character",
                    "available characters",
                ],
            ],
        ) == 2
    {
        return Some((82, Situation::Selection));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str, y: i32) -> HudLine {
        HudLine::new(text, [300, y, 700, y + 45]).unwrap()
    }

    fn read(genre: GameGenre, labels: &[&str]) -> Option<Situation> {
        phase(
            genre,
            &labels
                .iter()
                .enumerate()
                .map(|(index, text)| line(text, 160 + index as i32 * 110))
                .collect::<Vec<_>>(),
        )
    }

    #[test]
    fn lifecycle_labels_require_their_own_controls_or_explicit_status() {
        for (genre, labels, expected) in [
            (
                GameGenre::Moba,
                vec!["Attempting to reconnect"],
                Situation::Reconnecting,
            ),
            (
                GameGenre::Shooter,
                vec!["Connection lost", "Reconnect"],
                Situation::Reconnecting,
            ),
            (
                GameGenre::Shooter,
                vec!["Match results", "Play again", "Final score"],
                Situation::Results,
            ),
            (
                GameGenre::Shooter,
                vec!["Respawning in 12"],
                Situation::Respawning,
            ),
            (
                GameGenre::Shooter,
                vec!["Respawning in 0:12"],
                Situation::Respawning,
            ),
            (
                GameGenre::Shooter,
                vec!["Spectating PlayerOne", "Next player"],
                Situation::Spectating,
            ),
            (
                GameGenre::Shooter,
                vec!["You are downed", "Call for help"],
                Situation::Downed,
            ),
            (
                GameGenre::ActionRpg,
                vec!["Dialogue", "Skip dialogue"],
                Situation::Dialogue,
            ),
            (
                GameGenre::ActionAdventure,
                vec!["Press space to skip cutscene"],
                Situation::Cinematic,
            ),
            (
                GameGenre::Moba,
                vec!["You are AFK", "Continue playing"],
                Situation::Idle,
            ),
            (
                GameGenre::Shooter,
                vec!["Preparation phase", "30"],
                Situation::Preparation,
            ),
            (
                GameGenre::TurnBased,
                vec!["Your turn", "End turn", "Action points"],
                Situation::Planning,
            ),
            (
                GameGenre::Sandbox,
                vec!["Crafting", "Craft item", "Ingredients"],
                Situation::Crafting,
            ),
            (
                GameGenre::Shooter,
                vec!["Loadout selection", "Confirm loadout", "Primary weapon"],
                Situation::Selection,
            ),
            (
                GameGenre::ActionRpg,
                vec!["Hidden", "Sneaking"],
                Situation::Stealth,
            ),
        ] {
            assert_eq!(read(genre, &labels), Some(expected), "{labels:?}");
        }
        for label in [
            "Spectating",
            "Downed",
            "Dialogue",
            "Cutscene",
            "AFK",
            "You are AFK",
            "Planning phase",
            "Your turn",
            "Inventory",
            "Crafting",
            "Loadout selection",
            "Disconnected",
            "Scoreboard",
        ] {
            assert_eq!(read(GameGenre::Auto, &[label]), None, "{label}");
        }
    }

    #[test]
    fn chat_prose_subtitles_and_ordinary_buttons_do_not_establish_lifecycle_phases() {
        for labels in [
            vec!["This is a dialogue about crafting", "Skip", "Continue"],
            vec!["I am spectating my friend", "Next player"],
            vec!["PlayerOne is AFK", "Continue playing"],
            vec!["You should respawn in the village", "Respawn"],
            vec!["Skip", "Continue", "Settings"],
            vec!["How to reconnect", "Reconnect"],
        ] {
            assert_eq!(read(GameGenre::Shooter, &labels), None, "{labels:?}");
        }
        let chat = [
            HudLine::new("You are AFK", [10, 710, 200, 750]).unwrap(),
            HudLine::new("Continue playing", [10, 760, 250, 800]).unwrap(),
        ];
        assert_eq!(phase(GameGenre::Moba, &chat), None);
        assert_eq!(
            read(
                GameGenre::Shooter,
                &["Your turn", "End turn", "Action points"]
            ),
            None
        );
    }

    #[test]
    fn complete_match_lifecycle_keeps_current_phase_ahead_of_old_combat_and_zero_health() {
        use crate::{
            game_text::HudText,
            scenes::{CaptureState, Detection, Evidence, Tracker},
        };
        use std::time::{Duration, Instant};
        let mut tracker = Tracker::default();
        let start = Instant::now();
        let mut tick = 0_u64;
        let mut observe = |labels: &[&str], expected: Situation, health: Option<f32>| {
            let readings = if expected.is_lifecycle() { 1 } else { 2 };
            for reading in 0..readings {
                tick += 1;
                let now = start + Duration::from_millis(tick * 500);
                let lines = labels
                    .iter()
                    .enumerate()
                    .map(|(index, text)| line(text, 160 + index as i32 * 110));
                let text = super::super::classify(GameGenre::Moba, lines);
                assert_eq!(text, HudText::Scene(expected), "{labels:?}");
                tracker.observe_text_at(now, now, text);
                let old_artwork = expected.is_lifecycle().then_some(Detection {
                    situation: Situation::Boss,
                    evidence: Evidence::Hud,
                });
                let decision = tracker
                    .update_after_capture(
                        now,
                        health,
                        Some(old_artwork),
                        Some(Situation::Combat),
                        CaptureState::Fresh,
                    )
                    .unwrap();
                if reading + 1 == readings {
                    assert_eq!(decision.situation, expected, "{labels:?}");
                    assert_eq!(
                        tracker.live_observation(now).unwrap().detection.situation,
                        expected
                    );
                }
            }
        };
        observe(
            &["Finding match", "0:34", "Cancel"],
            Situation::Waiting,
            Some(0.0),
        );
        observe(
            &["Match found", "Accept", "Decline"],
            Situation::ReadyCheck,
            Some(0.0),
        );
        observe(
            &["Choose your champion", "20", "Lock in"],
            Situation::Selection,
            Some(0.0),
        );
        observe(&["Loading match"], Situation::Loading, Some(0.0));
        observe(&["Battle begins"], Situation::Combat, None);
        observe(&["You died"], Situation::Death, Some(0.0));
        observe(
            &["Spectating PlayerOne", "Next player"],
            Situation::Spectating,
            Some(0.0),
        );
        observe(&["Respawning in 12"], Situation::Respawning, Some(0.0));
        observe(&["Battle begins"], Situation::Combat, Some(0.9));
        observe(&["Victory"], Situation::Victory, Some(0.0));
        observe(
            &["Match results", "Play again", "Final score"],
            Situation::Results,
            Some(0.0),
        );
        observe(
            &["Finding match", "0:01", "Cancel"],
            Situation::Waiting,
            Some(0.0),
        );
    }

    #[test]
    fn expired_victory_does_not_revive_old_zero_health_or_damage_artwork() {
        use crate::{
            game_text::HudText,
            scenes::{CaptureState, Detection, Evidence, Tracker},
        };
        use std::time::{Duration, Instant};
        let start = Instant::now();
        let mut tracker = Tracker::default();
        tracker.observe_text_at(start, start, HudText::Scene(Situation::Victory));
        tracker.update_after_capture(
            start,
            Some(0.0),
            Some(None),
            Some(Situation::Traversal),
            CaptureState::Fresh,
        );
        for step in 1..=12 {
            let now = start + Duration::from_millis(step * 500);
            tracker.observe_text_at(now, now, HudText::Unknown);
            let scene = tracker
                .update_after_capture(
                    now,
                    Some(0.0),
                    Some(Some(Detection {
                        situation: Situation::LowHealth,
                        evidence: Evidence::Hud,
                    })),
                    Some(Situation::Traversal),
                    CaptureState::Fresh,
                )
                .map(|reading| reading.situation);
            assert!(!matches!(
                scene,
                Some(Situation::Death | Situation::LowHealth)
            ));
            assert!(
                tracker
                    .live_observation(now)
                    .is_none_or(|reading| reading.detection.situation != Situation::Victory)
            );
        }
        let alive = start + Duration::from_millis(6_500);
        tracker.update_after_capture(
            alive,
            Some(0.8),
            Some(None),
            Some(Situation::Traversal),
            CaptureState::Fresh,
        );
        let danger = alive + Duration::from_millis(500);
        assert_eq!(
            tracker
                .update_after_capture(
                    danger,
                    Some(0.1),
                    Some(None),
                    Some(Situation::Traversal),
                    CaptureState::Fresh
                )
                .unwrap()
                .situation,
            Situation::LowHealth
        );
    }

    #[test]
    fn dialogue_reconnect_and_defeat_replace_old_damage_while_fresh_health_can_end_respawn() {
        use crate::{
            game_text::HudText,
            scenes::{CaptureState, Detection, Evidence, Tracker},
        };
        use std::time::{Duration, Instant};
        let start = Instant::now();
        let mut tracker = Tracker::default();
        for (index, scene) in [
            Situation::Dialogue,
            Situation::Reconnecting,
            Situation::Defeat,
            Situation::Results,
        ]
        .into_iter()
        .enumerate()
        {
            let now = start + Duration::from_millis(index as u64 * 500);
            tracker.observe_text_at(now, now, HudText::Scene(scene));
            let decision = tracker
                .update_after_capture(
                    now,
                    Some(0.0),
                    Some(Some(Detection {
                        situation: Situation::LowHealth,
                        evidence: Evidence::Hud,
                    })),
                    Some(Situation::Combat),
                    CaptureState::Fresh,
                )
                .unwrap();
            assert_eq!(decision.situation, scene);
            assert_eq!(decision.evidence, Evidence::Text);
        }
        let respawn = start + Duration::from_secs(2);
        tracker.observe_text_at(respawn, respawn, HudText::Scene(Situation::Respawning));
        assert_eq!(
            tracker
                .update_after_capture(
                    respawn,
                    Some(0.0),
                    Some(None),
                    Some(Situation::Traversal),
                    CaptureState::Fresh
                )
                .unwrap()
                .situation,
            Situation::Respawning
        );
        let alive = respawn + Duration::from_millis(500);
        assert_eq!(
            tracker
                .update_after_capture(
                    alive,
                    Some(0.9),
                    Some(None),
                    Some(Situation::Traversal),
                    CaptureState::Fresh
                )
                .unwrap()
                .situation,
            Situation::Traversal
        );
        assert_eq!(
            tracker.live_observation(alive).unwrap().detection.situation,
            Situation::Traversal
        );
        let death = alive + Duration::from_millis(500);
        tracker.observe_text_at(death, death, HudText::Scene(Situation::Death));
        // A cached positive value predating the death banner cannot imply a respawn.
        assert_eq!(
            tracker
                .update_after_capture(
                    death,
                    Some(0.9),
                    Some(None),
                    Some(Situation::Traversal),
                    CaptureState::Fresh
                )
                .unwrap()
                .situation,
            Situation::Death
        );
    }
}
