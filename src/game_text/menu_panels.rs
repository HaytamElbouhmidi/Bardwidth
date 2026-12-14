//! Bardwidth 0.20.0 | Structured menu panels by Haytam Elbouhmidi.
// Resolve these panels after explicit outcomes and lifecycle interruptions.

use super::HudLine;

pub(super) fn structured_menu(lines: &[HudLine]) -> bool {
    if super::planning::other_turn(lines) {
        return false;
    }
    run_configuration(lines)
        || character_navigation(lines)
        || collection_navigation(lines)
        || purchase_confirmation(lines)
        || upgrade_grid(lines)
        || super::shop_grid::menu(lines)
        || super::paused_choices::menu(lines)
}

fn short_control(line: &HudLine) -> bool {
    (16..=80).contains(&line.line_height)
        && (20..=400).contains(&(line.right - line.left))
        && line.text.len() <= 64
        && line.text.split_whitespace().count() <= 6
}

fn separate(a: &HudLine, b: &HudLine, gap: i32) -> bool {
    a.right + gap <= b.left
        || b.right + gap <= a.left
        || a.bottom + gap <= b.top
        || b.bottom + gap <= a.top
}

fn cancellation(line: &HudLine) -> bool {
    short_control(line)
        && matches!(
            line.text.as_str(),
            "back" | "cancel" | "close" | "exit" | "return"
        )
}

fn quantity(text: &str) -> bool {
    let integer = |part: &str| {
        (1..=3).contains(&part.len()) && part.bytes().all(|byte| byte.is_ascii_digit())
    };
    integer(text)
        || text.split_once('/').is_some_and(|(current, maximum)| {
            integer(current.trim())
                && integer(maximum.trim())
                && maximum.trim().bytes().any(|byte| byte != b'0')
        })
}

fn configuration_family(text: &str) -> u8 {
    match text {
        "deck" | "starting deck" | "card sets" | "character" | "character class" | "class"
        | "loadout" | "primary clan" | "allied clan" | "party" => 1,
        "mutators" | "modifiers" | "rule modifiers" | "game mode" | "mode" => 2,
        "difficulty" | "challenge level" | "rank" | "prestige" | "covenant rank" => 4,
        "outfits" | "outfit" | "skin" | "appearance" => 8,
        _ if ["mutators ", "modifiers "]
            .iter()
            .any(|prefix| text.strip_prefix(prefix).is_some_and(quantity)) =>
        {
            2
        }
        _ => 0,
    }
}

fn run_configuration(lines: &[HudLine]) -> bool {
    let launch = |line: &HudLine| {
        short_control(line)
            && line.center_y() >= 780
            && matches!(
                line.text.as_str(),
                "start"
                    | "start game"
                    | "start run"
                    | "begin run"
                    | "begin adventure"
                    | "submit challenge"
                    | "custom start"
                    | "embark"
            )
    };
    if !lines.iter().filter(|line| launch(line)).any(|start| {
        lines.iter().any(|back| {
            cancellation(back)
                && matches!(back.text.as_str(), "back" | "cancel" | "return")
                && (back.center_y() <= 150 || back.center_y() >= 780)
                && separate(start, back, 20)
                && (start.center_x() - back.center_x()).abs()
                    + (start.center_y() - back.center_y()).abs()
                    >= 150
        })
    }) {
        return false;
    }
    let fields: Vec<_> = lines
        .iter()
        .filter(|line| {
            short_control(line)
                && !line.in_chat()
                && (100..=850).contains(&line.center_y())
                && configuration_family(&line.text) != 0
        })
        .collect();
    for (index, first) in fields.iter().enumerate() {
        for (offset, second) in fields[index + 1..].iter().enumerate() {
            if !separate(first, second, 12) {
                continue;
            }
            for third in &fields[index + offset + 2..] {
                let mask = configuration_family(&first.text)
                    | configuration_family(&second.text)
                    | configuration_family(&third.text);
                let horizontal = first
                    .center_x()
                    .max(second.center_x())
                    .max(third.center_x())
                    - first
                        .center_x()
                        .min(second.center_x())
                        .min(third.center_x());
                let vertical = first
                    .center_y()
                    .max(second.center_y())
                    .max(third.center_y())
                    - first
                        .center_y()
                        .min(second.center_y())
                        .min(third.center_y());
                if mask & 1 != 0
                    && mask.count_ones() == 3
                    && separate(first, third, 12)
                    && separate(second, third, 12)
                    && horizontal.max(vertical) >= 120
                {
                    return true;
                }
            }
        }
    }
    false
}

fn character_family(text: &str) -> u8 {
    match text {
        "hero deck" | "deck" | "cards" => 1,
        "character sheet" | "character stats" | "stats" => 2,
        "equipment" | "inventory" => 4,
        "perks" | "traits" | "skills" | "level traits" => 8,
        _ => 0,
    }
}

fn character_navigation(lines: &[HudLine]) -> bool {
    let items: Vec<_> = lines
        .iter()
        .filter(|line| {
            short_control(line)
                && (100..=750).contains(&line.center_y())
                && (line.center_x() <= 320 || line.center_x() >= 680)
                && line.right - line.left <= 240
                && character_family(&line.text) != 0
        })
        .collect();
    for first in &items {
        for second in &items {
            if second.top < first.bottom + 12 {
                continue;
            }
            for third in &items {
                let mask = character_family(&first.text)
                    | character_family(&second.text)
                    | character_family(&third.text);
                let center_span = first
                    .center_x()
                    .max(second.center_x())
                    .max(third.center_x())
                    - first
                        .center_x()
                        .min(second.center_x())
                        .min(third.center_x());
                let explicit_character = [*first, *second, *third].iter().any(|line| {
                    matches!(
                        line.text.as_str(),
                        "hero deck" | "character sheet" | "character stats"
                    )
                });
                if mask.count_ones() != 3
                    || !explicit_character
                    || third.top < second.bottom + 12
                    || third.bottom - first.top < 120
                    || center_span > 80
                {
                    continue;
                }
                if lines.iter().any(|exit| {
                    cancellation(exit)
                        && exit.center_y() >= 500
                        && separate(exit, first, 20)
                        && separate(exit, second, 20)
                        && separate(exit, third, 20)
                }) {
                    return true;
                }
            }
        }
    }
    false
}

fn collection_navigation(lines: &[HudLine]) -> bool {
    let title = lines.iter().find(|line| {
        short_control(line)
            && (200..=800).contains(&line.center_x())
            && line.center_y() <= 170
            && matches!(
                line.text.as_str(),
                "collection"
                    | "card collection"
                    | "unit collection"
                    | "item collection"
                    | "card library"
                    | "item library"
            )
    });
    let Some(title) = title else { return false };
    if !lines.iter().any(|line| {
        cancellation(line)
            && matches!(line.text.as_str(), "back" | "return")
            && (line.center_y() <= 170 || line.center_y() >= 820)
            && separate(title, line, 20)
    }) {
        return false;
    }
    let family = |text: &str| match text {
        "cards" | "decks" | "items" | "characters" | "heroes" => 1_u8,
        "achievements" => 2,
        "stats" | "statistics" | "records" | "progress" => 4,
        _ => 0,
    };
    let items: Vec<_> = lines
        .iter()
        .filter(|line| short_control(line) && line.center_y() >= 820 && family(&line.text) != 0)
        .collect();
    for first in &items {
        for second in &items {
            if first.right + 20 > second.left {
                continue;
            }
            if items.iter().any(|third| {
                let y_min = first
                    .center_y()
                    .min(second.center_y())
                    .min(third.center_y());
                let y_max = first
                    .center_y()
                    .max(second.center_y())
                    .max(third.center_y());
                family(&first.text) | family(&second.text) | family(&third.text) == 7
                    && second.right + 20 <= third.left
                    && third.right - first.left >= 250
                    && y_max - y_min
                        <= first
                            .line_height
                            .min(second.line_height)
                            .min(third.line_height)
                            / 2
            }) {
                return true;
            }
        }
    }
    false
}

fn priced_purchase(text: &str) -> bool {
    let Some((action, cost)) = text.split_once(' ') else {
        return false;
    };
    if !matches!(action, "buy" | "purchase" | "hire") {
        return false;
    }
    let digits = cost
        .bytes()
        .take_while(|byte| byte.is_ascii_digit())
        .count();
    if !(1..=6).contains(&digits) {
        return false;
    }
    let currency = cost[digits..].trim();
    currency.is_empty()
        || matches!(currency, "gold" | "coins" | "credits")
        || (currency.len() <= 3 && currency.bytes().all(|byte| byte.is_ascii_alphabetic()))
}

fn shop_exit(text: &str) -> bool {
    matches!(
        text,
        "exit shop"
            | "leave shop"
            | "exit store"
            | "leave store"
            | "exit tavern"
            | "leave tavern"
            | "exit market"
            | "leave market"
    )
}

fn purchase_confirmation(lines: &[HudLine]) -> bool {
    let exits: Vec<_> = lines
        .iter()
        .filter(|line| short_control(line) && line.center_y() >= 600 && shop_exit(&line.text))
        .collect();
    if exits.is_empty() {
        return false;
    }
    let attributes: Vec<_> = lines
        .iter()
        .filter(|line| short_control(line) && (80..=650).contains(&line.center_y()))
        .filter_map(|line| {
            let family = match line.text.as_str() {
                "weapons" | "armour" | "armor" | "equipment" => 1,
                "talents" | "skills" | "abilities" => 2,
                "passives" | "traits" => 4,
                "level" | "attributes" => 8,
                _ => 0,
            };
            (family != 0).then_some((line, family))
        })
        .collect();
    if !attributes.iter().any(|(first, family)| {
        attributes
            .iter()
            .any(|(second, other)| family != other && separate(first, second, 12))
    }) {
        return false;
    }
    lines
        .iter()
        .filter(|line| short_control(line) && line.center_y() >= 550 && priced_purchase(&line.text))
        .any(|buy| {
            lines.iter().any(|cancel| {
                cancellation(cancel)
                    && separate(buy, cancel, 12)
                    && (buy.center_x() - cancel.center_x()).abs() <= 420
                    && (buy.center_y() - cancel.center_y()).abs()
                        <= buy.line_height.max(cancel.line_height) / 2 + 8
                    && exits
                        .iter()
                        .any(|exit| separate(exit, buy, 20) && separate(exit, cancel, 20))
            })
        })
}

fn upgrade_grid(lines: &[HudLine]) -> bool {
    let title = lines.iter().any(|line| {
        short_control(line)
            && line.center_y() <= 170
            && matches!(
                line.text.as_str(),
                "forge" | "blacksmith" | "workshop" | "shop" | "store"
            )
    });
    let exit = lines
        .iter()
        .any(|line| cancellation(line) && line.center_y() >= 820);
    if !title || !exit {
        return false;
    }
    let prices: Vec<_> = lines
        .iter()
        .filter(|line| {
            short_control(line)
                && (1..=6).contains(&line.text.len())
                && line.text.bytes().all(|byte| byte.is_ascii_digit())
        })
        .collect();
    let offers: Vec<_> = lines
        .iter()
        .filter(|line| {
            short_control(line) && line.text == "upgrade" && (450..=900).contains(&line.center_y())
        })
        .collect();
    for first in &offers {
        for second in &offers {
            if first.right + 25 > second.left {
                continue;
            }
            if offers.iter().any(|third| {
                let y_min = first
                    .center_y()
                    .min(second.center_y())
                    .min(third.center_y());
                let y_max = first
                    .center_y()
                    .max(second.center_y())
                    .max(third.center_y());
                second.right + 25 <= third.left
                    && third.right - first.left >= 300
                    && y_max - y_min <= 70
                    && independent_prices(&prices, [first, second, third])
            }) {
                return true;
            }
        }
    }
    false
}

fn independent_prices(prices: &[&HudLine], buttons: [&HudLine; 3]) -> bool {
    let aligned = |button: &HudLine, price: &HudLine| {
        (8..=100).contains(&(button.top - price.bottom))
            && (button.center_x() - price.center_x()).abs() <= 50
    };
    prices
        .iter()
        .filter(|price| aligned(buttons[0], price))
        .any(|first| {
            prices
                .iter()
                .filter(|price| aligned(buttons[1], price) && separate(first, price, 8))
                .any(|second| {
                    prices.iter().any(|third| {
                        aligned(buttons[2], third)
                            && separate(first, third, 8)
                            && separate(second, third, 8)
                    })
                })
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(serde::Deserialize)]
    struct RecordedLine {
        text: String,
        bounds: [i32; 4],
    }

    #[derive(serde::Deserialize)]
    struct Pass {
        kind: String,
        lines: Vec<RecordedLine>,
    }

    #[derive(serde::Deserialize)]
    struct Positive {
        id: String,
        lines: Vec<RecordedLine>,
    }

    #[derive(serde::Deserialize)]
    struct Negative {
        id: String,
        dataset: String,
        passes: Vec<Pass>,
    }

    #[derive(serde::Deserialize)]
    struct Fixture {
        positive_cases: Vec<Positive>,
        negative_cases: Vec<Negative>,
    }

    fn fixture() -> Fixture {
        serde_json::from_str(include_str!(
            "../../tests/gameplay/menu-panel-fixtures-0.20.0.json"
        ))
        .unwrap()
    }

    fn input(lines: &[RecordedLine]) -> Vec<HudLine> {
        lines
            .iter()
            .map(|line| HudLine::new(&line.text, line.bounds).unwrap())
            .collect()
    }

    fn line(text: &str, bounds: [i32; 4]) -> HudLine {
        HudLine::new(text, bounds).unwrap()
    }

    #[test]
    fn recorded_menu_panels_need_their_independent_exit_controls() {
        let fixture = fixture();
        assert_eq!(fixture.positive_cases.len(), 6);
        for sample in fixture.positive_cases {
            let mut lines = input(&sample.lines);
            assert!(structured_menu(&lines), "{}", sample.id);
            lines.retain(|line| !cancellation(line) && !shop_exit(&line.text));
            assert!(
                !structured_menu(&lines),
                "{} without exit controls",
                sample.id
            );
        }
    }

    #[test]
    fn all_frozen_non_target_and_application_passes_remain_ineligible() {
        let fixture = fixture();
        assert_eq!(fixture.negative_cases.len(), 121);
        assert_eq!(
            fixture
                .negative_cases
                .iter()
                .filter(|sample| { sample.dataset == "application-controls-0.20.0.json" })
                .count(),
            18
        );
        let mut passes = 0;
        for sample in fixture.negative_cases {
            assert!(!sample.passes.is_empty());
            for pass in sample.passes {
                passes += 1;
                assert!(
                    !structured_menu(&input(&pass.lines)),
                    "{} {}",
                    sample.id,
                    pass.kind
                );
            }
        }
        assert_eq!(passes, 573);
    }

    #[test]
    fn structured_panels_keep_explicit_outcome_and_conflict_precedence() {
        use crate::game_text::{HudText, classify};
        use crate::profile::{GameGenre, Situation};

        for sample in fixture().positive_cases {
            let mut lines = input(&sample.lines);
            lines.push(line("Victory", [350, 350, 650, 430]));
            assert_eq!(
                classify(GameGenre::Auto, lines.clone()),
                HudText::Scene(Situation::Victory),
                "{} with an explicit outcome",
                sample.id
            );
            lines.push(line("Defeat", [350, 450, 650, 530]));
            assert_eq!(
                classify(GameGenre::Auto, lines),
                HudText::Unknown,
                "{} with conflicting outcomes",
                sample.id
            );
        }
    }

    #[test]
    fn structured_panels_cannot_conceal_an_opponent_turn() {
        use crate::game_text::{HudText, classify};
        use crate::profile::GameGenre;

        for sample in fixture().positive_cases {
            for status in ["Enemy turn", "Opponent turn", "Resolving turn"] {
                let mut lines = input(&sample.lines);
                lines.push(line(status, [350, 350, 650, 390]));
                assert!(!structured_menu(&lines), "{} {status}", sample.id);
                assert_eq!(
                    classify(GameGenre::Auto, lines),
                    HudText::Unknown,
                    "{} {status} through classifier",
                    sample.id
                );
            }
            let mut lines = input(&sample.lines);
            lines.extend([
                line("Opponent", [350, 350, 490, 390]),
                line("Turn", [500, 350, 570, 390]),
            ]);
            assert!(!structured_menu(&lines), "{} split status", sample.id);
            assert_eq!(
                classify(GameGenre::Auto, lines),
                HudText::Unknown,
                "{} split status through classifier",
                sample.id
            );
        }
    }

    #[test]
    fn structured_panels_keep_detail_only_opponent_turn_evidence() {
        use crate::game_text::{HudText, classify_with_details};
        use crate::profile::GameGenre;

        for sample in fixture().positive_cases {
            let lines = input(&sample.lines);
            for details in [
                vec![line("Enemy turn", [350, 350, 650, 390])],
                vec![line("Resolving turn", [350, 350, 650, 390])],
                vec![
                    line("Opponent", [350, 350, 490, 390]),
                    line("Turn", [500, 350, 570, 390]),
                ],
            ] {
                assert_eq!(
                    classify_with_details(GameGenre::Auto, &lines, &details),
                    HudText::Unknown,
                    "{} with detail-only opponent status",
                    sample.id
                );
            }
        }
    }

    #[test]
    fn setup_words_in_narration_or_one_box_are_not_configuration_fields() {
        let mut lines = vec![
            line("Back", [40, 900, 120, 940]),
            line("Start", [850, 900, 930, 940]),
            line("Choose your deck before you start", [200, 300, 700, 340]),
            line("These mutators change the difficulty", [200, 400, 700, 440]),
            line("Select an outfit for your character", [200, 500, 700, 540]),
        ];
        assert!(!structured_menu(&lines));
        lines.truncate(2);
        lines.extend([
            line("Deck", [250, 300, 400, 340]),
            line("Mutators", [250, 300, 400, 340]),
            line("Difficulty", [250, 300, 400, 340]),
        ]);
        assert!(!structured_menu(&lines));
        lines[3] = line("Mutators", [250, 500, 400, 540]);
        lines[4] = line("Difficulty", [650, 300, 800, 340]);
        assert!(structured_menu(&lines));
        lines[1] = line("Press Start to begin", [650, 900, 930, 940]);
        assert!(!structured_menu(&lines));
    }

    #[test]
    fn collection_tabs_need_distinct_geometry_and_an_actual_navigation_exit() {
        let mut lines = vec![
            line("Collection", [350, 50, 650, 95]),
            line("Back", [50, 50, 130, 95]),
            line("Cards", [100, 900, 220, 940]),
            line("Achievements", [400, 900, 600, 940]),
            line("Stats", [800, 900, 920, 940]),
        ];
        assert!(structured_menu(&lines));
        lines[4] = line("Stats", [400, 900, 600, 940]);
        assert!(!structured_menu(&lines));
        lines[4] = line("Stats are available after the run", [500, 700, 950, 740]);
        assert!(!structured_menu(&lines));
    }

    #[test]
    fn prices_and_store_words_cannot_create_purchase_actions() {
        let mut lines = vec![
            line("Shop", [350, 50, 650, 95]),
            line("Close", [450, 920, 550, 960]),
            line("100", [250, 730, 310, 770]),
            line("200", [500, 730, 560, 770]),
            line("300", [750, 730, 810, 770]),
            line("A service is available for a price", [250, 450, 750, 490]),
        ];
        assert!(!structured_menu(&lines));
        lines.extend([
            line("Upgrade", [230, 800, 330, 840]),
            line("Upgrade", [480, 800, 580, 840]),
            line("Upgrade", [730, 800, 830, 840]),
        ]);
        assert!(structured_menu(&lines));
        lines.remove(3);
        assert!(!structured_menu(&lines));
        for phrase in [
            "hire 450 heroes",
            "buy now",
            "purchase 1/2",
            "you can hire 450",
            "hire 450 fl now",
        ] {
            assert!(!priced_purchase(phrase), "{phrase}");
        }
    }

    #[test]
    fn upgrade_columns_cannot_reuse_one_price_box() {
        let mut lines = vec![
            line("Shop", [350, 50, 650, 95]),
            line("Close", [450, 920, 550, 960]),
            line("Upgrade", [100, 800, 170, 824]),
            line("Upgrade", [195, 800, 265, 824]),
            line("Upgrade", [450, 800, 520, 824]),
            line("100", [160, 740, 205, 770]),
            line("200", [460, 740, 510, 770]),
        ];
        assert!(!structured_menu(&lines));
        lines.push(line("100", [160, 740, 205, 770]));
        assert!(!structured_menu(&lines));
        lines[5] = line("100", [110, 740, 160, 770]);
        lines[7] = line("150", [205, 740, 255, 770]);
        assert!(structured_menu(&lines));
    }
}
