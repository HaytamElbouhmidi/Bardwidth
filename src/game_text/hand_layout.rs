//! Bardwidth 0.20.0 | Relational action cells beside an exact turn control.

use super::HudLine;

const MAX_CELLS: usize = 64;

fn same_box(a: &HudLine, b: &HudLine) -> bool {
    [a.left, a.top, a.right, a.bottom] == [b.left, b.top, b.right, b.bottom]
}

fn integer(text: &str) -> bool {
    (1..=3).contains(&text.len()) && text.bytes().all(|byte| byte.is_ascii_digit())
}

fn quantity(text: &str) -> bool {
    integer(text)
        || text.split_once('/').is_some_and(|(current, maximum)| {
            integer(current.trim())
                && integer(maximum.trim())
                && maximum.trim().bytes().any(|byte| byte != b'0')
        })
}

fn number(line: &HudLine) -> bool {
    quantity(&line.text)
        && (12..=100).contains(&line.line_height)
        && (8..=120).contains(&(line.right - line.left))
}

fn label(line: &HudLine) -> bool {
    (12..=80).contains(&line.line_height)
        && (15..=220).contains(&(line.right - line.left))
        && line.text.len() <= 60
        && line.text.split_whitespace().count() <= 7
        && line
            .text
            .chars()
            .filter(|character| character.is_alphabetic())
            .count()
            >= 3
        && !matches!(line.text.as_str(), "end" | "turn" | "end turn")
}

fn separate_boxes(a: &HudLine, b: &HudLine) -> bool {
    a.right <= b.left || b.right <= a.left || a.bottom <= b.top || b.bottom <= a.top
}

fn two_distinct_markers(
    links: [&[usize]; 3],
    numbers: &[&HudLine],
    resource: Option<usize>,
) -> bool {
    for (index, first) in links.iter().enumerate() {
        for second in links.iter().skip(index + 1) {
            if first.iter().any(|left| {
                resource.is_none_or(|value| separate_boxes(numbers[*left], numbers[value]))
                    && second.iter().any(|right| {
                        separate_boxes(numbers[*left], numbers[*right])
                            && resource
                                .is_none_or(|value| separate_boxes(numbers[*right], numbers[value]))
                    })
            }) {
                return true;
            }
        }
    }
    false
}

fn row_hand(labels: &[&HudLine], numbers: &[&HudLine], button: [i32; 4]) -> bool {
    let [left, top, right, bottom] = button;
    if (top + bottom) / 2 < 500 || (220..=780).contains(&((left + right) / 2)) {
        return false;
    }
    let labels: Vec<_> = labels
        .iter()
        .copied()
        .filter(|line| {
            (720..=985).contains(&line.center_y()) && (150..=850).contains(&line.center_x())
        })
        .collect();
    let links: Vec<Vec<usize>> = labels
        .iter()
        .map(|name| {
            numbers
                .iter()
                .enumerate()
                .filter_map(|(index, value)| {
                    (integer(&value.text)
                        && value.text.len() <= 2
                        && value.top >= 650
                        && (0..=200).contains(&(name.top - value.bottom))
                        && (name.left - 90..=name.right).contains(&value.center_x()))
                    .then_some(index)
                })
                .collect()
        })
        .collect();
    for (i, first) in labels.iter().enumerate() {
        for (j, second) in labels.iter().enumerate().skip(i + 1) {
            if first.right + 12 > second.left || second.center_x() - first.center_x() < 60 {
                continue;
            }
            for (k, third) in labels.iter().enumerate().skip(j + 1) {
                let small = first
                    .line_height
                    .min(second.line_height)
                    .min(third.line_height);
                let large = first
                    .line_height
                    .max(second.line_height)
                    .max(third.line_height);
                let y_min = first
                    .center_y()
                    .min(second.center_y())
                    .min(third.center_y());
                let y_max = first
                    .center_y()
                    .max(second.center_y())
                    .max(third.center_y());
                if second.right + 12 > third.left
                    || third.center_x() - second.center_x() < 60
                    || third.right - first.left < 180
                    || large > small * 2
                    || y_max - y_min > large
                {
                    continue;
                }
                if numbers.iter().enumerate().any(|(resource, value)| {
                    (700..=980).contains(&value.center_y())
                        && (value.right + 30 <= first.left || third.right + 30 <= value.left)
                        && !links.iter().any(|linked| linked.contains(&resource))
                        && two_distinct_markers(
                            [&links[i], &links[j], &links[k]],
                            numbers,
                            Some(resource),
                        )
                }) {
                    return true;
                }
            }
        }
    }
    false
}

fn resource_label(text: &str) -> bool {
    matches!(
        text,
        "mana" | "energy" | "action points" | "actions remaining"
    )
}

fn resources<'a>(lines: &[&'a HudLine], numbers: &[&HudLine]) -> Vec<(&'a HudLine, Option<usize>)> {
    let mut resources = Vec::new();
    for line in lines
        .iter()
        .copied()
        .filter(|line| (12..=80).contains(&line.line_height) && line.right - line.left <= 260)
    {
        if resource_label(&line.text) {
            resources.extend(numbers.iter().enumerate().filter_map(|(index, value)| {
                (value.left >= line.right - 4
                    && value.left <= line.right + 100
                    && (value.center_y() - line.center_y()).abs()
                        <= value.line_height.max(line.line_height) / 2 + 8)
                    .then_some((line, Some(index)))
            }));
        } else if line
            .text
            .rsplit_once(' ')
            .is_some_and(|(name, value)| resource_label(name) && quantity(value))
        {
            resources.push((line, None));
        }
    }
    resources
}

fn skill_rail(
    lines: &[&HudLine],
    labels: &[&HudLine],
    numbers: &[&HudLine],
    button: [i32; 4],
) -> bool {
    let [left, top, right, bottom] = button;
    if (top + bottom) / 2 >= 600 {
        return false;
    }
    let resources = resources(lines, numbers);
    if resources.is_empty() {
        return false;
    }
    let mut labels: Vec<_> = labels
        .iter()
        .copied()
        .filter(|line| {
            (line.center_x() <= 320 || line.center_x() >= 680)
                && line.top >= bottom + 20
                && line.bottom <= 850
        })
        .collect();
    labels.sort_by_key(|line| (line.top, line.left));
    let links: Vec<Vec<usize>> = labels
        .iter()
        .map(|name| {
            numbers
                .iter()
                .enumerate()
                .filter_map(|(index, value)| {
                    (integer(&value.text)
                        && value.text.len() <= 2
                        && (value.right + 8 <= name.left || name.right + 8 <= value.left)
                        && (value.center_x() - name.center_x()).abs() <= 160
                        && (value.center_y() - name.center_y()).abs()
                            <= value.line_height.min(name.line_height) / 2)
                        .then_some(index)
                })
                .collect()
        })
        .collect();
    for (i, first) in labels.iter().enumerate() {
        for (j, second) in labels.iter().enumerate().skip(i + 1) {
            if second.top < first.bottom + 10 {
                continue;
            }
            for (k, third) in labels.iter().enumerate().skip(j + 1) {
                let small = first
                    .line_height
                    .min(second.line_height)
                    .min(third.line_height);
                let large = first
                    .line_height
                    .max(second.line_height)
                    .max(third.line_height);
                let first_step = second.center_y() - first.center_y();
                let second_step = third.center_y() - second.center_y();
                let left_span = first.left.max(second.left).max(third.left)
                    - first.left.min(second.left).min(third.left);
                if third.top < second.bottom + 10
                    || !(30..=150).contains(&first_step)
                    || !(30..=150).contains(&second_step)
                    || first_step.max(second_step) > first_step.min(second_step) * 2
                    || third.bottom - first.top < 100
                    || left_span > 40
                    || large > small * 2
                    || ((left + right) / 2 - first.center_x()).abs() > 200
                {
                    continue;
                }
                if resources.iter().any(|(resource, value)| {
                    resource.top >= bottom - 8
                        && resource.bottom + 8 <= first.top
                        && first.top - resource.bottom <= 180
                        && (resource.center_x() - first.center_x()).abs() <= 180
                        && two_distinct_markers([&links[i], &links[j], &links[k]], numbers, *value)
                }) {
                    return true;
                }
            }
        }
    }
    false
}

pub(super) fn corroborates(lines: &[HudLine], details: &[HudLine], button: [i32; 4]) -> bool {
    if super::planning::other_turn(lines) || super::planning::other_turn(details) {
        return false;
    }
    let mut evidence: Vec<_> = lines.iter().chain(details).collect();
    evidence.sort_by_key(|line| (line.left, line.top, line.right, line.bottom));
    evidence.dedup_by(|a, b| same_box(a, b));
    let labels: Vec<_> = evidence
        .iter()
        .copied()
        .filter(|line| label(line))
        .collect();
    let numbers: Vec<_> = evidence
        .iter()
        .copied()
        .filter(|line| number(line))
        .collect();
    // An unusually dense observation stays unresolved instead of expanding work.
    if labels.len() > MAX_CELLS || numbers.len() > MAX_CELLS {
        return false;
    }
    row_hand(&labels, &numbers, button) || skill_rail(&evidence, &labels, &numbers, button)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game_text::relational_test_support::{fixture, input};
    use crate::game_text::{GameGenre, HudText, Situation, classify_with_capture_veto, planning};

    fn line(text: &str, bounds: [i32; 4]) -> HudLine {
        HudLine::new(text, bounds).unwrap()
    }

    #[test]
    fn recorded_rows_and_rails_keep_their_exact_turn_and_independent_support() {
        let fixture = fixture();
        let cases: Vec<_> = fixture
            .cases
            .iter()
            .filter(|case| case.has_role("hand_positive"))
            .collect();
        assert_eq!(cases.len(), 4);
        for case in cases {
            let lines = input(&case.full_lines);
            let details = input(&case.detail_lines);
            let button = planning::control_bounds(&lines).unwrap();
            assert!(corroborates(&lines, &details, button), "{}", case.id);
            assert_eq!(
                classify_with_capture_veto(case.genre, &lines, &details, false),
                HudText::Scene(Situation::Planning),
                "{}",
                case.id,
            );
            let mut missing_turn = lines.clone();
            missing_turn.retain(|line| !matches!(line.text.as_str(), "end" | "turn" | "end turn"));
            assert_eq!(
                planning::phase_with_details(case.genre, &missing_turn, &details),
                None
            );
            let mut opponent = details.clone();
            opponent.push(line("Enemy turn", [350, 100, 650, 140]));
            assert_eq!(
                planning::phase_with_details(case.genre, &lines, &opponent),
                None
            );
        }
        let incomplete = fixture
            .cases
            .iter()
            .find(|case| case.has_role("unresolved_hand"))
            .unwrap();
        let lines = input(&incomplete.full_lines);
        let details = input(&incomplete.detail_lines);
        let button = planning::control_bounds(&lines).unwrap();
        assert!(!corroborates(&lines, &details, button));
    }

    #[test]
    fn physical_cells_cannot_reuse_one_cost_or_resource_as_two_observations() {
        let button = [850, 780, 960, 820];
        let mut lines = vec![
            line("End Turn", button),
            line("Protect", [270, 840, 360, 865]),
            line("Protect", [450, 840, 540, 865]),
            line("Protect", [630, 840, 720, 865]),
            line("2", [250, 780, 268, 805]),
            line("1", [430, 780, 448, 805]),
            line("3", [610, 780, 628, 805]),
            line("5/5", [65, 820, 115, 855]),
        ];
        assert!(corroborates(&lines, &[], button));
        let saved = lines[7].clone();
        lines.remove(7);
        assert!(!corroborates(&lines, &[], button));
        lines.push(saved);
        let duplicate = lines[4].clone();
        lines[5] = duplicate.clone();
        lines[6] = duplicate;
        assert!(!corroborates(&lines, &[], button));
        assert_eq!(
            planning::phase_with_details(GameGenre::Shooter, &lines, &[]),
            None
        );
    }

    #[test]
    fn shifted_cost_boxes_do_not_create_independent_cells() {
        let button = [850, 780, 960, 820];
        let lines = vec![
            line("End Turn", button),
            line("Protect", [270, 840, 320, 865]),
            line("Strike", [380, 840, 430, 865]),
            line("Recover", [540, 840, 590, 865]),
            line("5/5", [65, 820, 115, 855]),
            line("2", [290, 780, 308, 805]),
        ];
        let shifted = [line("2", [291, 780, 309, 805])];
        assert!(!corroborates(&lines, &shifted, button));

        let separate = [line("2", [400, 780, 418, 805])];
        assert!(corroborates(&lines, &separate, button));
    }

    #[test]
    fn all_non_target_frames_keep_empty_hand_and_outcome_guards() {
        use crate::game_text::relational_test_support::reading;
        let fixture = fixture();
        let controls: Vec<_> = fixture
            .cases
            .iter()
            .filter(|case| case.has_role("non_target_control"))
            .collect();
        assert_eq!(controls.len(), 121);
        for case in controls {
            let lines = input(&case.full_lines);
            let details = input(&case.detail_lines);
            let reading = reading(case);
            assert!(
                !matches!(reading, HudText::Scene(Situation::Planning)),
                "{}: {reading:?}",
                case.id
            );
            if matches!(case.id.as_str(), "1076200-2" | "1668690-7" | "1668690-8") {
                let button = planning::control_bounds(&lines).unwrap();
                assert!(!corroborates(&lines, &details, button));
            }
        }
    }

    #[test]
    fn current_baseline_hand_recoveries_are_retained_without_new_gain_claims() {
        use crate::game_text::relational_test_support::reading;
        let fixture = fixture();
        let cases: Vec<_> = fixture
            .cases
            .iter()
            .filter(|case| case.has_role("baseline_positive_regression"))
            .collect();
        assert_eq!(cases.len(), 3);
        for case in cases {
            assert_eq!(
                reading(case),
                HudText::Scene(Situation::Planning),
                "{}",
                case.id
            );
        }
    }
}
