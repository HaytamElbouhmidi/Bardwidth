//! Bardwidth 0.20.0 | Shop exits corroborated by separate offer cells.

use super::HudLine;

const MAX_PRICE_ROWS: usize = 128;

fn separate(a: &HudLine, b: &HudLine, gap: i32) -> bool {
    a.right + gap <= b.left
        || b.right + gap <= a.left
        || a.bottom + gap <= b.top
        || b.bottom + gap <= a.top
}

fn same_box(a: &HudLine, b: &HudLine) -> bool {
    [a.left, a.top, a.right, a.bottom] == [b.left, b.top, b.right, b.bottom]
}

fn exit_label(text: &str) -> bool {
    matches!(
        text,
        "leave shop" | "exit shop" | "leave store" | "exit store" | "leave market" | "exit market"
    )
}

fn exits(lines: &[HudLine]) -> Vec<HudLine> {
    let size = |line: &HudLine| {
        (18..=80).contains(&line.line_height)
            && (20..=400).contains(&(line.right - line.left))
            && line.center_y() >= 600
            && !line.in_chat()
    };
    let mut result: Vec<_> = lines
        .iter()
        .filter(|line| size(line) && exit_label(&line.text))
        .cloned()
        .collect();
    for first in lines
        .iter()
        .filter(|line| size(line) && matches!(line.text.as_str(), "leave" | "exit"))
    {
        for second in lines
            .iter()
            .filter(|line| size(line) && matches!(line.text.as_str(), "shop" | "store" | "market"))
        {
            let Some(joined) = first.joined(second) else {
                continue;
            };
            // A continuing sentence must not be shortened into an exit label.
            let continued = lines.iter().any(|other| {
                !same_box(other, first)
                    && !same_box(other, second)
                    && other.text.chars().any(char::is_alphabetic)
                    && second.joined(other).is_some()
            });
            if !continued && exit_label(&joined.text) && joined.bottom - joined.top <= 160 {
                result.push(joined);
            }
        }
    }
    result
}

fn prices(lines: &[HudLine]) -> Vec<&HudLine> {
    let mut prices: Vec<_> = lines
        .iter()
        .filter(|line| {
            (1..=6).contains(&line.text.len())
                && line.text.bytes().all(|byte| byte.is_ascii_digit())
                && (18..=80).contains(&line.line_height)
                && (12..=120).contains(&(line.right - line.left))
                && (100..=920).contains(&line.center_y())
        })
        .collect();
    prices.sort_by_key(|line| (line.left, line.top, line.right, line.bottom));
    prices.dedup_by(|a, b| same_box(a, b));
    prices
}

fn price_rows<'a>(prices: &[&'a HudLine]) -> Option<Vec<[&'a HudLine; 3]>> {
    let mut rows = Vec::new();
    for (i, first) in prices.iter().enumerate() {
        for (j, second) in prices.iter().enumerate().skip(i + 1) {
            if first.right + 25 > second.left {
                continue;
            }
            for third in prices.iter().skip(j + 1) {
                let small = first
                    .line_height
                    .min(second.line_height)
                    .min(third.line_height);
                let large = first
                    .line_height
                    .max(second.line_height)
                    .max(third.line_height);
                let top = first
                    .center_y()
                    .min(second.center_y())
                    .min(third.center_y());
                let bottom = first
                    .center_y()
                    .max(second.center_y())
                    .max(third.center_y());
                let left_step = second.center_x() - first.center_x();
                let right_step = third.center_x() - second.center_x();
                if second.right + 25 <= third.left
                    && third.center_x() - first.center_x() >= 220
                    && bottom - top <= small
                    && large <= small * 2
                    && left_step.min(right_step) >= 60
                    && left_step.max(right_step) <= left_step.min(right_step) * 2
                {
                    if rows.len() == MAX_PRICE_ROWS {
                        return None;
                    }
                    rows.push([*first, *second, *third]);
                }
            }
        }
    }
    Some(rows)
}

fn two_named_cells(lines: &[HudLine], prices: [&HudLine; 3]) -> bool {
    let named: Vec<_> = lines
        .iter()
        .filter(|line| {
            (12..=80).contains(&line.line_height)
                && (15..=260).contains(&(line.right - line.left))
                && line.text.len() <= 60
                && line.text.split_whitespace().count() <= 7
                && line
                    .text
                    .chars()
                    .filter(|character| character.is_alphabetic())
                    .count()
                    >= 3
        })
        .collect();
    let belongs = |name: &HudLine, price: &HudLine| {
        (15..=350).contains(&(price.top - name.bottom))
            && (name.center_x() - price.center_x()).abs() <= 70
    };
    for (index, first) in prices.iter().enumerate() {
        for second in prices.iter().skip(index + 1) {
            if named.iter().any(|left| {
                belongs(left, first)
                    && named.iter().any(|right| {
                        belongs(right, second)
                            && separate(left, right, 12)
                            && (left.center_y() - right.center_y()).abs()
                                <= left.line_height.max(right.line_height)
                    })
            }) {
                return true;
            }
        }
    }
    false
}

pub(super) fn menu(lines: &[HudLine]) -> bool {
    if super::planning::other_turn(lines) {
        return false;
    }
    let exits = exits(lines);
    if exits.is_empty() {
        return false;
    }
    let prices = prices(lines);
    let Some(rows) = price_rows(&prices) else {
        return false;
    };
    let rows: Vec<_> = rows
        .into_iter()
        .map(|row| (row, two_named_cells(lines, row)))
        .collect();
    for (upper, upper_named) in &rows {
        for (lower, lower_named) in &rows {
            if !upper.iter().zip(lower).all(|(above, below)| {
                (80..=650).contains(&(below.top - above.bottom))
                    && (above.center_x() - below.center_x()).abs() <= 45
                    && separate(above, below, 20)
            }) {
                continue;
            }
            if (*upper_named || *lower_named)
                && exits.iter().any(|exit| {
                    upper
                        .iter()
                        .chain(lower)
                        .all(|price| separate(exit, price, 20))
                })
            {
                return true;
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game_text::relational_test_support::{fixture, input};
    use crate::game_text::{HudText, Situation, classify_with_capture_veto};

    #[test]
    fn recorded_shop_requires_exit_distinct_prices_and_named_cells() {
        let fixture = fixture();
        let case = fixture
            .cases
            .iter()
            .find(|case| case.has_role("shop_positive"))
            .unwrap();
        let original = input(&case.full_lines);
        assert!(menu(&original));
        assert_eq!(
            classify_with_capture_veto(case.genre, &original, &[], false),
            HudText::Scene(Situation::Menu),
        );
        let mut missing_exit = original.clone();
        missing_exit.retain(|line| !matches!(line.text.as_str(), "leave" | "shop"));
        assert!(!menu(&missing_exit));

        let mut duplicate_prices = original.clone();
        let price = (*prices(&original)[0]).clone();
        for candidate in &mut duplicate_prices {
            if candidate.text.bytes().all(|byte| byte.is_ascii_digit()) {
                *candidate = price.clone();
            }
        }
        assert!(!menu(&duplicate_prices));

        let mut no_names = original.clone();
        no_names.retain(|line| {
            line.text.bytes().all(|byte| byte.is_ascii_digit())
                || matches!(line.text.as_str(), "leave" | "shop")
        });
        assert!(!menu(&no_names));
        let incomplete = fixture
            .cases
            .iter()
            .find(|case| case.has_role("unresolved_shop"))
            .unwrap();
        assert!(!menu(&input(&incomplete.full_lines)));
    }

    #[test]
    fn all_recorded_non_target_passes_reject_the_shop_proof() {
        let fixture = fixture();
        let controls: Vec<_> = fixture
            .cases
            .iter()
            .filter(|case| case.has_role("non_target_control"))
            .collect();
        assert_eq!(controls.len(), 121);
        for case in controls {
            for pass in &case.passes {
                assert!(!menu(&input(&pass.lines)), "{} {}", case.id, pass.kind);
            }
        }
    }

    #[test]
    fn shop_grid_keeps_outcome_and_sticky_opponent_precedence() {
        let fixture = fixture();
        let case = fixture
            .cases
            .iter()
            .find(|case| case.has_role("shop_positive"))
            .unwrap();
        let original = input(&case.full_lines);
        assert_eq!(
            classify_with_capture_veto(case.genre, &original, &[], true),
            HudText::Unknown,
        );
        let mut outcome = original.clone();
        outcome.push(HudLine::new("Victory", [350, 200, 650, 280]).unwrap());
        assert_eq!(
            classify_with_capture_veto(case.genre, &outcome, &[], false),
            HudText::Scene(Situation::Victory),
        );
        let mut opponent = original;
        opponent.push(HudLine::new("Enemy turn", [350, 100, 650, 140]).unwrap());
        assert!(!menu(&opponent));
    }
}
