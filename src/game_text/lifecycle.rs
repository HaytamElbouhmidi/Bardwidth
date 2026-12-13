//! Bardwidth 0.19.0 | Explicit lifecycle cues with local layout corroboration.

use super::{GameGenre, HudLine, Situation};

pub(super) fn phase(genre: GameGenre, lines: &[HudLine]) -> Option<Situation> {
    let mut selected = versus_roster(genre, lines).then_some((90, Some(Situation::Loading)));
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

/// A statistics panel can establish Results when the outcome headline is unreadable.
/// Resolve explicit Victory or Defeat text before using this fallback.
pub(super) fn scorecard(genre: GameGenre, lines: &[HudLine]) -> bool {
    if !matches!(genre, GameGenre::Shooter | GameGenre::Moba) {
        return false;
    }
    lines.iter().any(|award| {
        matches!(
            award.text.as_str(),
            "mvp" | "match mvp" | "most valuable player"
        ) && (22..=90).contains(&award.line_height)
            && (350..=650).contains(&award.center_x())
            && (200..=550).contains(&award.center_y())
            && (lines.iter().any(|statistics| {
                statistic_row(statistics)
                    && statistic_triplets(&statistics.text)
                    && statistics.top >= award.bottom
                    && statistics.top - award.bottom <= 220
                    && lines.iter().any(|labels| {
                        statistic_row(labels)
                            && repeated_score_labels(&labels.text)
                            && labels.top >= statistics.bottom
                            && labels.top - statistics.bottom <= 150
                            && aligned_statistics_rows(statistics, labels)
                            && scorecard_exit(labels.bottom, lines)
                    })
            }) || statistic_columns(award, lines))
    })
}

fn scorecard_exit(labels_bottom: i32, lines: &[HudLine]) -> bool {
    lines.iter().any(|action| {
        status(action)
            && (350..=650).contains(&action.center_x())
            && (700..=960).contains(&action.center_y())
            && (16..=70).contains(&action.line_height)
            && matches!(
                action.text.as_str(),
                "continue" | "play again" | "return to lobby" | "back to lobby"
            )
            && action.top >= labels_bottom
            && action.top - labels_bottom <= 250
    })
}

fn statistic_columns(award: &HudLine, lines: &[HudLine]) -> bool {
    let cell = |line: &HudLine| {
        (450..=800).contains(&line.center_y())
            && (100..=900).contains(&line.center_x())
            && (16..=70).contains(&line.line_height)
            && (20..=240).contains(&(line.right - line.left))
    };
    let columns: Vec<_> = lines
        .iter()
        .filter(|line| {
            cell(line)
                && (statistic_triplet(&line.text.replace(' ', "")) || scalar_score(&line.text))
                && line.top >= award.bottom
                && line.top - award.bottom <= 220
        })
        .filter_map(|statistics| {
            lines
                .iter()
                .find(|label| {
                    cell(label)
                        && matches!(
                            label.text.as_str(),
                            "combat score" | "final score" | "total score" | "objective score"
                        )
                        && (label.center_x() - statistics.center_x()).abs() <= 50
                        && if scalar_score(&statistics.text) {
                            // Padded boxes can slightly overlap. A scalar must
                            // sit immediately above its own explicit score label.
                            label.center_y() > statistics.center_y()
                                && label.top >= statistics.bottom - 10
                                && label.top - statistics.bottom <= 35
                                && scorecard_exit(label.bottom, lines)
                        } else {
                            label.top >= statistics.bottom
                                && label.top - statistics.bottom <= 150
                                && scorecard_exit(label.bottom, lines)
                        }
                })
                .map(|label| (statistics, label))
        })
        .collect();
    columns.iter().any(|(anchor, anchor_label)| {
        let mut aligned: Vec<_> = columns
            .iter()
            .filter(|(statistics, label)| {
                (statistics.center_y() - anchor.center_y()).abs() <= 35
                    && (label.center_y() - anchor_label.center_y()).abs() <= 35
            })
            .map(|(statistics, label)| (statistics.center_x(), label.center_x()))
            .collect();
        aligned.sort_unstable();
        let mut previous = None;
        let mut first = None;
        let mut count = 0;
        for (x, label_x) in aligned {
            if previous
                .is_none_or(|(old_x, old_label_x)| x - old_x >= 100 && label_x - old_label_x >= 100)
            {
                count += 1;
                first.get_or_insert(x);
                previous = Some((x, label_x));
            }
        }
        count >= 3
            && first
                .zip(previous)
                .is_some_and(|(first, (last, _))| last - first >= 250)
    })
}

fn scalar_score(text: &str) -> bool {
    (1..=6).contains(&text.len()) && text.bytes().all(|byte| byte.is_ascii_digit())
}

fn statistic_row(line: &HudLine) -> bool {
    (450..=800).contains(&line.center_y())
        && (16..=70).contains(&line.line_height)
        && (50..=250).contains(&line.left)
        && (700..=950).contains(&line.right)
}

fn aligned_statistics_rows(statistics: &HudLine, labels: &HudLine) -> bool {
    let overlap = statistics.right.min(labels.right) - statistics.left.max(labels.left);
    let shorter = (statistics.right - statistics.left).min(labels.right - labels.left);
    // A missing outer player cell can shorten one row. The remaining rows
    // still need substantial shared horizontal coverage and a nearby center.
    overlap * 4 >= shorter * 3 && (statistics.center_x() - labels.center_x()).abs() * 4 <= shorter
}

fn statistic_triplets(text: &str) -> bool {
    let words: Vec<_> = text.split_whitespace().collect();
    (2..=8).contains(&words.len())
        && words.iter().all(|word| {
            word.bytes()
                .all(|byte| byte.is_ascii_digit() || byte == b'/')
        })
        && words.iter().filter(|word| statistic_triplet(word)).count() >= 2
}

fn statistic_triplet(text: &str) -> bool {
    let parts: Vec<_> = text.split('/').collect();
    parts.len() == 3
        && parts.iter().all(|part| {
            (1..=3).contains(&part.len()) && part.bytes().all(|byte| byte.is_ascii_digit())
        })
}

fn repeated_score_labels(text: &str) -> bool {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .windows(2)
        .filter(|words| {
            words[1] == "score" && matches!(words[0], "combat" | "final" | "total" | "objective")
        })
        .count()
        >= 3
}

fn versus_roster(genre: GameGenre, lines: &[HudLine]) -> bool {
    if genre != GameGenre::Shooter
        || lines.iter().any(|line| {
            status(line)
                && matches!(
                    line.text.as_str(),
                    "ready"
                        | "ready up"
                        | "start match"
                        | "start game"
                        | "lock in"
                        | "choose your agent"
                        | "select your agent"
                        | "find match"
                        | "continue"
                        | "play again"
                )
        })
    {
        return false;
    }
    let role = |line: &HudLine, left: bool| {
        (12..=50).contains(&line.line_height)
            && (50..=220).contains(&line.center_y())
            && if left {
                (80..=350).contains(&line.center_x())
            } else {
                (650..=920).contains(&line.center_x())
            }
    };
    let opposing_roles = lines.iter().any(|left| {
        role(left, true)
            && matches!(
                left.text.as_str(),
                "attacking" | "defending" | "attackers" | "defenders"
            )
            && lines.iter().any(|right| {
                role(right, false)
                    && (right.center_y() - left.center_y()).abs() <= 30
                    && matches!(
                        (left.text.as_str(), right.text.as_str()),
                        ("attacking", "defending")
                            | ("defending", "attacking")
                            | ("attackers", "defenders")
                            | ("defenders", "attackers")
                    )
            })
    });
    let versus = lines.iter().any(|line| {
        matches!(line.text.as_str(), "vs" | "versus")
            && (440..=560).contains(&line.center_x())
            && (300..=650).contains(&line.center_y())
            && (40..=110).contains(&line.line_height)
    });
    if !opposing_roles || !versus {
        return false;
    }
    let roster = |line: &HudLine, left: bool| {
        (220..=930).contains(&line.center_y())
            && (12..=55).contains(&line.line_height)
            && (1..=5).contains(&line.text.split_whitespace().count())
            && line.text.len() <= 50
            && if left {
                line.left >= 20 && line.right <= 350
            } else {
                line.left >= 650 && line.right <= 980
            }
    };
    let mut rows: Vec<_> = lines
        .iter()
        .filter(|left| {
            roster(left, true)
                && lines.iter().any(|right| {
                    roster(right, false) && (right.center_y() - left.center_y()).abs() <= 35
                })
        })
        .map(HudLine::center_y)
        .collect();
    rows.sort_unstable();
    let mut previous = None;
    let mut count = 0;
    for row in rows {
        if previous.is_none_or(|old| row - old >= 80) {
            count += 1;
            previous = Some(row);
        }
    }
    count >= 3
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

    fn recorded_scorecard() -> Vec<HudLine> {
        [
            ("mvp", [482, 425, 517, 458]),
            ("12/10 2/12/10 18/6/8 10/6/18", [157, 566, 707, 605]),
            (
                "combat score combat score combat score ombat score combat score",
                [128, 655, 870, 683],
            ),
            ("continue", [468, 802, 529, 825]),
        ]
        .into_iter()
        .map(|(text, bounds)| HudLine::new(text, bounds).unwrap())
        .collect()
    }

    #[test]
    fn recorded_statistics_panel_can_establish_results_without_guessing_an_outcome() {
        use crate::game_text::HudText;

        assert!(scorecard(GameGenre::Shooter, &recorded_scorecard()));
        assert_eq!(
            super::super::classify(GameGenre::Shooter, recorded_scorecard()),
            HudText::Scene(Situation::Results),
        );
        for (label, expected) in [
            ("Victory", Situation::Victory),
            ("Defeat", Situation::Defeat),
        ] {
            let mut lines = recorded_scorecard();
            lines.push(HudLine::new(label, [300, 100, 700, 160]).unwrap());
            assert_eq!(
                super::super::classify(GameGenre::Shooter, lines),
                HudText::Scene(expected),
            );
        }
        let mut conflicting = recorded_scorecard();
        conflicting.push(HudLine::new("Victory", [300, 100, 700, 160]).unwrap());
        conflicting.push(HudLine::new("Defeat", [300, 200, 700, 260]).unwrap());
        assert_eq!(
            super::super::classify(GameGenre::Shooter, conflicting),
            HudText::Unknown,
        );
    }

    #[test]
    fn scorecard_requires_independent_statistics_labels_and_exit_action() {
        for removed in 0..4 {
            let mut lines = recorded_scorecard();
            lines.remove(removed);
            assert!(!scorecard(GameGenre::Shooter, &lines), "{removed}");
        }
        for genre in [GameGenre::Auto, GameGenre::Racing, GameGenre::Simulation] {
            assert!(!scorecard(genre, &recorded_scorecard()));
        }
        for (index, text) in [
            (0, "MVP PlayerOne"),
            (1, "13/11 20/30"),
            (1, "2/12/10 player 18/6/8"),
            (1, "12:10 18:08 30:21"),
            (
                2,
                "your score affects the score because every score matters",
            ),
            (2, "combat score accuracy remaining time"),
            (3, "continue playing to improve your score"),
            (3, "con inue"),
        ] {
            let mut lines = recorded_scorecard();
            let old = &lines[index];
            lines[index] = HudLine::new(text, [old.left, old.top, old.right, old.bottom]).unwrap();
            assert!(!scorecard(GameGenre::Shooter, &lines), "{text}");
        }
        for (index, bounds) in [
            (0, [12, 710, 150, 745]),
            (1, [157, 250, 707, 289]),
            (1, [12, 566, 280, 605]),
            (2, [128, 350, 870, 378]),
            (2, [250, 655, 950, 683]),
            (3, [468, 400, 529, 423]),
            (3, [50, 802, 200, 825]),
        ] {
            let mut lines = recorded_scorecard();
            lines[index] = HudLine::new(&lines[index].text, bounds).unwrap();
            assert!(!scorecard(GameGenre::Shooter, &lines), "{bounds:?}");
        }
    }

    fn separated_scorecard(centers: &[i32]) -> Vec<HudLine> {
        let mut lines = vec![
            HudLine::new("MVP", [482, 425, 517, 458]).unwrap(),
            HudLine::new("Continue", [468, 802, 529, 825]).unwrap(),
        ];
        for &center in centers {
            lines.push(HudLine::new("2 / 12 / 10", [center - 45, 566, center + 45, 605]).unwrap());
            lines.push(HudLine::new("Combat score", [center - 65, 655, center + 65, 683]).unwrap());
        }
        lines
    }

    #[test]
    fn scorecard_accepts_separate_player_cells_without_rejoining_columns() {
        use crate::game_text::HudText;

        for centers in [
            vec![170, 335, 500, 665, 830],
            vec![335, 500, 665, 830],
            vec![170, 500, 830],
        ] {
            let lines = separated_scorecard(&centers);
            assert!(scorecard(GameGenre::Shooter, &lines), "{centers:?}");
            assert_eq!(
                super::super::classify(GameGenre::Shooter, lines),
                HudText::Scene(Situation::Results),
            );
        }
    }

    #[test]
    fn scalar_scores_need_three_aligned_values_their_labels_award_and_exit() {
        let make = || {
            let mut lines = vec![
                HudLine::new("MVP", [482, 425, 517, 458]).unwrap(),
                HudLine::new("Continue", [468, 802, 529, 825]).unwrap(),
            ];
            for (center, value) in [(170, "266"), (335, "266"), (500, "364")] {
                lines.push(HudLine::new(value, [center - 20, 630, center + 20, 661]).unwrap());
                lines.push(
                    HudLine::new("Combat score", [center - 48, 658, center + 48, 683]).unwrap(),
                );
            }
            lines
        };
        assert!(scorecard(GameGenre::Shooter, &make()));
        assert!(scorecard(GameGenre::Moba, &make()));
        for removed in 0..8 {
            let mut lines = make();
            lines.remove(removed);
            assert!(!scorecard(GameGenre::Shooter, &lines), "{removed}");
        }
        for text in ["2:66", "266%", "2/66", "score266", "9999999"] {
            let mut lines = make();
            lines[2] = HudLine::new(text, [150, 630, 190, 661]).unwrap();
            assert!(!scorecard(GameGenre::Shooter, &lines), "{text}");
        }
        for bounds in [
            [150, 500, 190, 531],
            [150, 690, 190, 721],
            [280, 630, 320, 661],
        ] {
            let mut lines = make();
            lines[2] = HudLine::new("266", bounds).unwrap();
            assert!(!scorecard(GameGenre::Shooter, &lines), "{bounds:?}");
        }
    }

    #[test]
    fn separate_score_cells_need_three_distinct_aligned_columns_and_their_own_labels() {
        for centers in [vec![335, 665], vec![500, 500, 500], vec![450, 500, 550]] {
            assert!(
                !scorecard(GameGenre::Shooter, &separated_scorecard(&centers)),
                "{centers:?}"
            );
        }
        for index in 0..8 {
            let mut lines = separated_scorecard(&[170, 500, 830]);
            lines.remove(index);
            assert!(!scorecard(GameGenre::Shooter, &lines), "{index}");
        }
        for (index, text) in [
            (2, "100/200"),
            (3, "combat accuracy"),
            (3, "combat score tips"),
        ] {
            let mut lines = separated_scorecard(&[170, 500, 830]);
            let old = &lines[index];
            lines[index] = HudLine::new(text, [old.left, old.top, old.right, old.bottom]).unwrap();
            assert!(!scorecard(GameGenre::Shooter, &lines), "{text}");
        }
        for (index, bounds) in [
            (2, [125, 466, 215, 505]),
            (3, [435, 655, 565, 683]),
            (3, [105, 455, 235, 483]),
            (3, [105, 755, 235, 783]),
        ] {
            let mut lines = separated_scorecard(&[170, 500, 830]);
            lines[index] = HudLine::new(&lines[index].text, bounds).unwrap();
            assert!(!scorecard(GameGenre::Shooter, &lines), "{bounds:?}");
        }
    }

    fn loading_roster() -> Vec<HudLine> {
        let mut lines = vec![
            HudLine::new("Defending", [140, 108, 212, 124]).unwrap(),
            HudLine::new("Attacking", [813, 108, 867, 124]).unwrap(),
            HudLine::new("VS", [475, 465, 520, 535]).unwrap(),
        ];
        for (index, y) in [280, 430, 580].into_iter().enumerate() {
            lines.push(HudLine::new(&format!("Alpha {index}"), [45, y, 150, y + 28]).unwrap());
            lines.push(HudLine::new(&format!("Bravo {index}"), [850, y, 955, y + 28]).unwrap());
        }
        lines
    }

    #[test]
    fn pre_match_rosters_require_opposing_roles_versus_and_three_aligned_rows() {
        assert_eq!(
            phase(GameGenre::Shooter, &loading_roster()),
            Some(Situation::Loading),
        );
        for genre in [GameGenre::Auto, GameGenre::Moba, GameGenre::Racing] {
            assert_eq!(phase(genre, &loading_roster()), None);
        }
        for removed in 0..9 {
            let mut lines = loading_roster();
            lines.remove(removed);
            assert_eq!(phase(GameGenre::Shooter, &lines), None, "{removed}");
        }
        for (index, text) in [
            (0, "oefending"),
            (0, "defending ascent attacking"),
            (0, "attacking"),
            (2, "fulwark vseulwark"),
            (2, "versus the enemy"),
        ] {
            let mut lines = loading_roster();
            let old = &lines[index];
            lines[index] = HudLine::new(text, [old.left, old.top, old.right, old.bottom]).unwrap();
            assert_eq!(phase(GameGenre::Shooter, &lines), None, "{text}");
        }
        for action in ["Ready", "Start match", "Lock in", "Continue", "Play again"] {
            let mut lines = loading_roster();
            lines.push(HudLine::new(action, [350, 800, 650, 840]).unwrap());
            assert_eq!(phase(GameGenre::Shooter, &lines), None, "{action}");
        }
        let mut clustered = loading_roster();
        for line in &mut clustered[3..] {
            line.top = 280;
            line.bottom = 308;
        }
        assert_eq!(phase(GameGenre::Shooter, &clustered), None);
    }

    #[test]
    fn damaged_original_loading_labels_do_not_become_guessed_team_roles() {
        let lines: Vec<_> = [
            ("oefending ascent attacking", [139, 47, 867, 136]),
            ("competitive", [453, 144, 545, 169]),
            ("fulwark vseulwark", [146, 455, 765, 536]),
            ("pulvername", [42, 566, 98, 594]),
            ("pliyername", [896, 563, 953, 594]),
            ("plavername", [42, 719, 98, 752]),
            ("pliyeenane", [898, 719, 953, 744]),
        ]
        .into_iter()
        .map(|(text, bounds)| HudLine::new(text, bounds).unwrap())
        .collect();
        assert_eq!(phase(GameGenre::Shooter, &lines), None);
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
