//! Bardwidth 0.20.0 | Turn controls corroborated by a hand or tactical actions.

use super::{GameGenre, HudLine, Situation};

#[derive(Clone, Copy)]
struct TurnButton {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

impl TurnButton {
    fn from_line(line: &HudLine) -> Self {
        Self {
            left: line.left,
            top: line.top,
            right: line.right,
            bottom: line.bottom,
        }
    }

    fn center_x(self) -> i32 {
        (self.left + self.right) / 2
    }

    fn center_y(self) -> i32 {
        (self.top + self.bottom) / 2
    }

    fn compact(self) -> bool {
        (24..=240).contains(&(self.right - self.left))
            && (20..=140).contains(&(self.bottom - self.top))
            && (80..=950).contains(&self.center_x())
            && (30..=940).contains(&self.center_y())
    }
}

// The caller resolves explicit outcomes and lifecycle interruptions first.
// This rule only adds planning evidence when those stronger phases are absent.
pub(super) fn phase(genre: GameGenre, lines: &[HudLine]) -> Option<Situation> {
    if !matches!(
        genre,
        GameGenre::TurnBased | GameGenre::Strategy | GameGenre::Auto
    ) || other_turn(lines)
    {
        return None;
    }
    let established = |button: TurnButton| {
        button.compact() && (card_hand(lines, button) || tactical_actions(lines, button))
    };
    if lines.iter().any(|line| {
        line.text == "end turn"
            && (20..=80).contains(&line.line_height)
            && !line.in_chat()
            && established(TurnButton::from_line(line))
    }) {
        return Some(Situation::Planning);
    }
    for end in lines.iter().filter(|line| line.text == "end") {
        for turn in lines.iter().filter(|line| line.text == "turn") {
            let small_height = end.line_height.min(turn.line_height);
            let large_height = end.line_height.max(turn.line_height);
            if !(16..=80).contains(&small_height)
                || small_height * 3 < large_height * 2
                || end.in_chat()
                || turn.in_chat()
            {
                continue;
            }
            let horizontal = (end.center_y() - turn.center_y()).abs() <= small_height / 3
                && (0..=35).contains(&(turn.left - end.right));
            let vertical = (-6..=25).contains(&(turn.top - end.bottom))
                && (end.center_x() - turn.center_x()).abs() <= 25
                && (end.right - end.left).min(turn.right - turn.left) * 2
                    >= (end.right - end.left).max(turn.right - turn.left);
            if (horizontal || vertical)
                && established(TurnButton {
                    left: end.left.min(turn.left),
                    top: end.top.min(turn.top),
                    right: end.right.max(turn.right),
                    bottom: end.bottom.max(turn.bottom),
                })
            {
                return Some(Situation::Planning);
            }
        }
    }
    None
}

pub(super) fn other_turn(lines: &[HudLine]) -> bool {
    let blocked = |text: &str| {
        matches!(
            text,
            "enemy turn"
                | "opponent turn"
                | "opponents turn"
                | "waiting for opponent"
                | "waiting for opponents"
                | "waiting for other players"
                | "resolving turn"
                | "executing orders"
        )
    };
    let status = |line: &HudLine| !line.in_chat() && (18..=100).contains(&line.line_height);
    lines.iter().filter(|line| status(line)).any(|line| {
        blocked(&line.text)
            || matches!(
                line.text.as_str(),
                "enemy" | "opponent" | "opponents" | "resolving" | "executing"
            ) && lines.iter().filter(|other| status(other)).any(|other| {
                line.joined(other)
                    .is_some_and(|joined| blocked(&joined.text))
            })
    })
}

fn numeric_counter(line: &HudLine) -> bool {
    (1..=3).contains(&line.text.len())
        && line.text.bytes().all(|byte| byte.is_ascii_digit())
        && (20..=100).contains(&line.line_height)
        && (12..=100).contains(&(line.right - line.left))
        && (730..=980).contains(&line.center_y())
}

fn card_hand(lines: &[HudLine], button: TurnButton) -> bool {
    if (220..=780).contains(&button.center_x()) {
        return false;
    }
    let left_counter = lines
        .iter()
        .any(|line| numeric_counter(line) && (30..=200).contains(&line.center_x()));
    let right_counter = lines
        .iter()
        .any(|line| numeric_counter(line) && (800..=970).contains(&line.center_x()));
    if !left_counter || !right_counter {
        return false;
    }
    let labels: Vec<_> = lines
        .iter()
        .filter(|line| {
            (16..=80).contains(&line.line_height)
                && (720..=1000).contains(&line.center_y())
                && (220..=780).contains(&line.center_x())
                && (15..=220).contains(&(line.right - line.left))
                && line.text.len() <= 60
                && line.text.split_whitespace().count() <= 7
                && line.text.chars().filter(|c| c.is_alphabetic()).count() >= 3
                && !matches!(line.text.as_str(), "end" | "turn" | "end turn")
        })
        .collect();
    for first in &labels {
        for second in &labels {
            if first.right + 15 > second.left
                || second.center_x() - first.center_x() < 60
                || first.text == second.text
            {
                continue;
            }
            if labels.iter().any(|third| {
                let top = first
                    .center_y()
                    .min(second.center_y())
                    .min(third.center_y());
                let bottom = first
                    .center_y()
                    .max(second.center_y())
                    .max(third.center_y());
                second.right + 15 <= third.left
                    && third.center_x() - second.center_x() >= 60
                    && third.right - first.left >= 180
                    && bottom - top <= 100
                    && third.text != first.text
                    && third.text != second.text
            }) {
                return true;
            }
        }
    }
    false
}

fn tactical_actions(lines: &[HudLine], button: TurnButton) -> bool {
    let actions: Vec<_> = lines
        .iter()
        .filter(|line| {
            !line.in_chat()
                && (18..=70).contains(&line.line_height)
                && (35..=260).contains(&(line.right - line.left))
                && line.center_y() >= 20
                && (line.center_x() - button.center_x()).abs() <= 600
                && (line.center_y() - button.center_y()).abs() <= 300
                && (line.right + 8 <= button.left
                    || button.right + 8 <= line.left
                    || line.bottom + 8 <= button.top
                    || button.bottom + 8 <= line.top)
        })
        .filter_map(|line| {
            let group = match line.text.as_str() {
                "undo" | "undo move" => 1,
                "next unit" | "previous unit" | "select unit" => 2,
                "action points" | "remaining actions" | "moves remaining" => 4,
                "confirm orders" | "submit orders" | "execute orders" | "cancel orders" => 8,
                _ => return None,
            };
            Some((line, group))
        })
        .collect();
    actions.iter().any(|(first, group)| {
        actions.iter().any(|(second, other_group)| {
            group != other_group
                && (first.right + 8 <= second.left
                    || second.right + 8 <= first.left
                    || first.bottom + 8 <= second.top
                    || second.bottom + 8 <= first.top)
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game_text::{HudText, classify};

    fn line(text: &str, bounds: [i32; 4]) -> HudLine {
        HudLine::new(text, bounds).unwrap()
    }

    fn recorded_hand(which: usize) -> Vec<HudLine> {
        let mut lines = vec![
            line("end", [894, 811, 923, 843]),
            line("turn", [889, 846, 927, 882]),
        ];
        lines.extend(match which {
            0 => vec![
                line("1", [75, 802, 103, 880]),
                line("0", [818, 897, 842, 938]),
                line("sumon", [392, 941, 435, 972]),
                line("deal 2", [539, 961, 570, 997]),
                line("quick", [626, 975, 656, 1000]),
            ],
            1 => vec![
                line("0", [67, 802, 114, 888]),
                line("9", [815, 894, 839, 944]),
                line("conum", [334, 947, 370, 977]),
                line("quic", [485, 963, 509, 986]),
                line("healing", [603, 947, 639, 977]),
            ],
            _ => vec![
                line("0", [67, 802, 115, 888]),
                line("0", [818, 900, 842, 941]),
                line("dead", [348, 883, 381, 916]),
                line("inf", [475, 858, 500, 894]),
                line("molti", [578, 875, 617, 911]),
            ],
        });
        lines
    }

    #[test]
    fn exact_turn_control_uses_recorded_hand_layout_without_correcting_card_names() {
        for sample in 0..3 {
            for genre in [GameGenre::TurnBased, GameGenre::Strategy, GameGenre::Auto] {
                assert_eq!(
                    phase(genre, &recorded_hand(sample)),
                    Some(Situation::Planning)
                );
            }
        }
        let mut hand = recorded_hand(0);
        hand.drain(..2);
        hand.push(line("End Turn", [850, 780, 960, 820]));
        assert_eq!(
            phase(GameGenre::TurnBased, &hand),
            Some(Situation::Planning)
        );
        assert_eq!(phase(GameGenre::Shooter, &hand), None);
    }

    #[test]
    fn a_turn_label_needs_the_complete_independent_hand_structure() {
        for missing in 0..7 {
            let mut hand = recorded_hand(0);
            hand.remove(missing);
            assert_eq!(
                phase(GameGenre::TurnBased, &hand),
                None,
                "missing {missing}"
            );
        }
        assert_eq!(
            phase(
                GameGenre::TurnBased,
                &[line("End Turn", [850, 780, 960, 820])]
            ),
            None,
        );
        let mut hand = recorded_hand(0);
        hand[1] = line("urn", [889, 846, 927, 882]);
        assert_eq!(phase(GameGenre::TurnBased, &hand), None);
        let mut hand = recorded_hand(0);
        hand.drain(..2);
        hand.push(line("Press End Turn to continue", [650, 780, 960, 820]));
        assert_eq!(phase(GameGenre::TurnBased, &hand), None);
    }

    #[test]
    fn turn_words_counters_and_hand_columns_cannot_be_scattered_or_reused() {
        for bounds in [
            [700, 846, 738, 882],
            [889, 925, 927, 961],
            [889, 805, 927, 841],
            [889, 846, 927, 858],
        ] {
            let mut hand = recorded_hand(0);
            hand[1] = line("turn", bounds);
            assert_eq!(phase(GameGenre::TurnBased, &hand), None, "{bounds:?}");
        }
        let mut hand = recorded_hand(0);
        hand[3] = line("0", [300, 897, 324, 938]);
        assert_eq!(phase(GameGenre::TurnBased, &hand), None);
        let mut hand = recorded_hand(0);
        hand[5] = line("deal 2", [410, 941, 450, 977]);
        assert_eq!(phase(GameGenre::TurnBased, &hand), None);
        let mut hand = recorded_hand(0);
        hand[6] = line("quick", [626, 750, 656, 775]);
        assert_eq!(phase(GameGenre::TurnBased, &hand), None);
        let mut hand = recorded_hand(0);
        hand[5] = line("sumon", [539, 961, 570, 997]);
        assert_eq!(phase(GameGenre::TurnBased, &hand), None);
    }

    #[test]
    fn opponent_turn_and_resolution_status_block_a_visible_end_turn_control() {
        for text in [
            "Enemy Turn",
            "Opponent Turn",
            "Waiting for opponent",
            "Waiting for other players",
            "Resolving turn",
            "Executing orders",
        ] {
            let mut hand = recorded_hand(0);
            hand.push(line(text, [350, 180, 650, 225]));
            assert_eq!(phase(GameGenre::TurnBased, &hand), None, "{text}");
        }
        let mut hand = recorded_hand(0);
        hand.push(line("Opponent", [400, 180, 540, 215]));
        hand.push(line("Turn", [430, 222, 510, 257]));
        assert_eq!(phase(GameGenre::TurnBased, &hand), None);
        let mut hand = recorded_hand(0);
        hand.push(line("Enemy Turn", [15, 700, 180, 730]));
        assert_eq!(
            phase(GameGenre::TurnBased, &hand),
            Some(Situation::Planning)
        );
    }

    #[test]
    fn tactical_turn_controls_need_two_different_action_families() {
        let make = || {
            vec![
                line("End Turn", [800, 820, 920, 860]),
                line("Next Unit", [610, 820, 740, 860]),
                line("Undo Move", [420, 820, 550, 860]),
            ]
        };
        assert_eq!(
            phase(GameGenre::Strategy, &make()),
            Some(Situation::Planning)
        );
        let mut incomplete = make();
        incomplete.remove(1);
        assert_eq!(phase(GameGenre::Strategy, &incomplete), None);
        let mut repeated = make();
        repeated[2] = line("Previous Unit", [420, 820, 550, 860]);
        assert_eq!(phase(GameGenre::Strategy, &repeated), None);
        let mut text = make();
        text[2] = line("Undo Move is unavailable", [420, 820, 650, 860]);
        assert_eq!(phase(GameGenre::Strategy, &text), None);
        let mut distant = make();
        distant[2] = line("Undo Move", [420, 200, 550, 240]);
        assert_eq!(phase(GameGenre::Strategy, &distant), None);
        let mut overlapping = make();
        overlapping[2] = line("Undo Move", [620, 820, 750, 860]);
        assert_eq!(phase(GameGenre::Strategy, &overlapping), None);
        let mut overlapping = make();
        overlapping[2] = line("Undo Move", [810, 820, 940, 860]);
        assert_eq!(phase(GameGenre::Strategy, &overlapping), None);
    }

    #[test]
    fn turn_controls_can_live_above_the_board_with_the_same_independent_support() {
        let mut hand = recorded_hand(0);
        hand.drain(..2);
        hand.push(line("End Turn", [80, 50, 200, 90]));
        assert_eq!(
            phase(GameGenre::TurnBased, &hand),
            Some(Situation::Planning)
        );
        let tactical = [
            line("End Turn", [80, 50, 200, 90]),
            line("Next Unit", [250, 50, 380, 90]),
            line("Undo Move", [420, 50, 550, 90]),
        ];
        assert_eq!(
            phase(GameGenre::Strategy, &tactical),
            Some(Situation::Planning)
        );
        assert_eq!(phase(GameGenre::Strategy, &tactical[..2]), None);
    }

    #[test]
    fn established_lifecycle_and_outcome_evidence_keeps_priority_over_turn_controls() {
        for (text, scene, bounds) in [
            ("Skip dialogue", Situation::Dialogue, [400, 750, 650, 790]),
            ("Skip cinematic", Situation::Cinematic, [400, 750, 650, 790]),
            (
                "Reconnecting to server",
                Situation::Reconnecting,
                [350, 350, 650, 400],
            ),
            ("Victory", Situation::Victory, [350, 350, 650, 430]),
        ] {
            let mut hand = recorded_hand(0);
            hand.push(line(text, bounds));
            assert_eq!(
                classify(GameGenre::TurnBased, hand),
                HudText::Scene(scene),
                "{text}"
            );
        }
    }
}
