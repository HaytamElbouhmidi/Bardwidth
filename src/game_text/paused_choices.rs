//! Bardwidth 0.20.0 | Paused decision panels by Haytam Elbouhmidi.

use super::HudLine;

pub(super) fn menu(lines: &[HudLine]) -> bool {
    if super::planning::other_turn(lines) {
        return false;
    }
    let pause = lines.iter().find(|line| {
        matches!(line.text.as_str(), "paused" | "game paused")
            && (25..=100).contains(&line.line_height)
            && (250..=750).contains(&line.center_x())
            && (650..=920).contains(&line.center_y())
    });
    let Some(pause) = pause else { return false };
    // Separate health and action-bar labels establish the surrounding game HUD.
    let health = lines.iter().any(|line| {
        (12..=65).contains(&line.line_height)
            && line.center_y() <= 200
            && (line.center_x() <= 250 || line.center_x() >= 750)
            && matches!(line.text.as_str(), "health" | "hp" | "hull" | "shields")
    });
    let actions = lines.iter().any(|line| {
        (16..=65).contains(&line.line_height)
            && line.center_y() >= 820
            && (100..=900).contains(&line.center_x())
            && matches!(
                line.text.as_str(),
                "weapons" | "abilities" | "skills" | "autofire"
            )
    });
    if !health || !actions {
        return false;
    }
    for first in lines.iter().filter(|line| choice(line, 1)) {
        for second in lines.iter().filter(|line| choice(line, 2)) {
            if (first.left - second.left).abs() > 30
                || !(10..=120).contains(&(second.top - first.bottom))
                || second.bottom + 50 > pause.top
            {
                continue;
            }
            // A decision panel has a coherent narrative above its numbered options.
            let narrative: Vec<_> = lines
                .iter()
                .filter(|line| {
                    (14..=65).contains(&line.line_height)
                        && line.text.split_whitespace().count() >= 7
                        && line.text.chars().next().is_some_and(char::is_alphabetic)
                        && line.left >= 100
                        && line.right <= 900
                        && (line.left - first.left).abs() <= 40
                        && line.top >= 100
                        && line.bottom + 25 <= first.top
                })
                .collect();
            if narrative.iter().any(|top| {
                narrative.iter().any(|bottom| {
                    (15..=80).contains(&(bottom.top - top.top))
                        && top.text != bottom.text
                        && (top.bottom - bottom.top).max(0)
                            <= top.line_height.min(bottom.line_height) / 3
                        && (top.left - bottom.left).abs() <= 30
                        && top.right.min(bottom.right) - top.left.max(bottom.left) >= 150
                })
            }) {
                return true;
            }
        }
    }
    false
}

fn choice(line: &HudLine, number: u8) -> bool {
    if !(16..=65).contains(&line.line_height)
        || !(100..=650).contains(&line.left)
        || line.right > 900
        || !(200..=780).contains(&line.center_y())
        || line.text.split_whitespace().count() < 5
    {
        return false;
    }
    let mut words = line.text.split_whitespace();
    let expected = if number == 1 { "1" } else { "2" };
    words.next() == Some(expected)
        && words.next().is_some_and(|word| {
            matches!(
                word,
                "accept"
                    | "decline"
                    | "send"
                    | "ignore"
                    | "leave"
                    | "take"
                    | "help"
                    | "attack"
                    | "trade"
                    | "buy"
                    | "sell"
                    | "pay"
                    | "wait"
                    | "investigate"
                    | "search"
                    | "negotiate"
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str, bounds: [i32; 4]) -> HudLine {
        HudLine::new(text, bounds).unwrap()
    }

    fn panel() -> Vec<HudLine> {
        vec![
            line("Paused", [430, 740, 570, 790]),
            line("Health", [10, 20, 100, 50]),
            line("Abilities", [300, 920, 440, 950]),
            line(
                "A distress signal arrives from a damaged transport nearby",
                [250, 220, 750, 250],
            ),
            line(
                "The captain requests help repairing the ship before departure",
                [250, 260, 750, 290],
            ),
            line("1 Help the crew repair their ship", [250, 370, 700, 400]),
            line(
                "2 Leave the transport and continue onward",
                [250, 440, 720, 470],
            ),
        ]
    }

    #[test]
    fn paused_decisions_require_multiple_choices_and_surrounding_game_context() {
        let sample = panel();
        assert!(menu(&sample));
        for missing in 0..sample.len() {
            let mut reduced = sample.clone();
            reduced.remove(missing);
            assert!(!menu(&reduced), "missing evidence {missing}");
        }
        let mut sample = sample;
        sample[6] = line("1 Continue", [250, 440, 420, 470]);
        assert!(!menu(&sample));
    }

    #[test]
    fn lists_and_pause_words_without_decision_structure_remain_ineligible() {
        for replacement in [
            line(
                "2 Leave the transport and continue onward",
                [760, 440, 990, 470],
            ),
            line(
                "2 Leave the transport and continue onward",
                [250, 375, 720, 405],
            ),
            line(
                "2 Leave the transport and continue onward",
                [250, 760, 720, 790],
            ),
            line(
                "2 Tasks completed after a successful departure",
                [250, 440, 720, 470],
            ),
            line("Press 2 to leave the transport", [250, 440, 720, 470]),
        ] {
            let mut sample = panel();
            sample[6] = replacement;
            assert!(!menu(&sample));
        }
        let mut sample = panel();
        sample.push(line("Opponent turn", [350, 500, 650, 540]));
        assert!(!menu(&sample));
    }

    #[test]
    fn duplicate_ocr_does_not_supply_two_narrative_rows() {
        let mut sample = panel();
        sample[4] = line(
            "A distress signal arrives from a damaged transport nearby",
            [250, 235, 750, 265],
        );
        assert!(!menu(&sample));
        sample[4] = line(
            "The captain requests help repairing the ship before departure",
            [250, 235, 750, 265],
        );
        assert!(!menu(&sample));
        sample[4] = line(
            "A distress signal arrives from a damaged transport nearby",
            [250, 260, 750, 290],
        );
        assert!(!menu(&sample));
    }

    #[test]
    fn preserved_event_choices_do_not_admit_the_single_continue_combat_notice() {
        let fixture: serde_json::Value = serde_json::from_str(include_str!(
            "../../tests/gameplay/paused-choice-fixtures-0.20.0.json"
        ))
        .unwrap();
        let cases = fixture["cases"].as_array().unwrap();
        assert_eq!(cases.len(), 2);
        for case in cases {
            let lines: Vec<_> = case["lines"]
                .as_array()
                .unwrap()
                .iter()
                .map(|input| {
                    line(
                        input["text"].as_str().unwrap(),
                        serde_json::from_value(input["bounds"].clone()).unwrap(),
                    )
                })
                .collect();
            assert_eq!(menu(&lines), case["expected"] == "Menu", "{}", case["id"]);
        }
    }

    #[test]
    fn every_saved_non_target_pass_remains_ineligible() {
        let fixture: serde_json::Value = serde_json::from_str(include_str!(
            "../../tests/gameplay/menu-panel-fixtures-0.20.0.json"
        ))
        .unwrap();
        let cases = fixture["negative_cases"].as_array().unwrap();
        assert_eq!(cases.len(), 121);
        let mut count = 0;
        for case in cases {
            for pass in case["passes"].as_array().unwrap() {
                count += 1;
                let lines: Vec<_> = pass["lines"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|input| {
                        line(
                            input["text"].as_str().unwrap(),
                            serde_json::from_value(input["bounds"].clone()).unwrap(),
                        )
                    })
                    .collect();
                assert!(!menu(&lines), "{} {}", case["id"], pass["kind"]);
            }
        }
        assert_eq!(count, 573);
    }
}
