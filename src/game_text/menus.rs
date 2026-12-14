//! Bardwidth 0.20.0 | Menu evidence from headings and independent controls.

use super::{GameGenre, HudLine};

pub(super) fn visible_controls(genre: GameGenre, lines: &[HudLine]) -> bool {
    if genre == GameGenre::Racing
        && (race_setup(lines) || kart_browser(lines) || network_browser(lines))
    {
        return true;
    }
    help_browser(lines)
        || collection_browser(genre, lines)
        || configurator(genre, lines)
        || ((opposed_choice_menu(lines) || collection_records(lines))
            && !matches!(
                super::lifecycle::phase(genre, lines),
                Some(super::Situation::Dialogue | super::Situation::Cinematic)
            ))
        || inventory_browser(lines)
}

fn heading(line: &HudLine) -> bool {
    (180..=820).contains(&line.center_x())
        && line.center_y() <= 170
        && (30..=130).contains(&line.line_height)
        && line.text.len() <= 60
}

fn control_size(line: &HudLine) -> bool {
    (16..=80).contains(&line.line_height) && line.text.len() <= 100
}

fn control(line: &HudLine) -> bool {
    !line.in_chat() && control_size(line)
}

fn race_setup(lines: &[HudLine]) -> bool {
    let start = lines.iter().find(|line| {
        control(line) && line.text == "start race" && line.centered() && line.center_y() >= 800
    });
    let Some(start) = start else { return false };
    let mut controls = 0_u8;
    for line in lines.iter().filter(|line| {
        control(line)
            && line.bottom < start.top
            && (350..=800).contains(&line.center_y())
            && line.center_x() >= 300
    }) {
        controls |= match line.text.as_str() {
            "number of laps" | "lap count" => 1,
            "number of ai karts" | "number of opponents" => 2,
            "drive in reverse" | "reverse track" => 4,
            "record the race for ghost replay" | "record ghost replay" => 8,
            _ => 0,
        };
    }
    controls.count_ones() >= 2
}

fn kart_browser(lines: &[HudLine]) -> bool {
    let title = lines.iter().any(|line| {
        heading(line)
            && matches!(
                line.text.as_str(),
                "choose a kart" | "select a kart" | "select your vehicle" | "choose your vehicle"
            )
    });
    if !title {
        return false;
    }
    let mut filters = 0_u8;
    for line in lines
        .iter()
        .filter(|line| control_size(line) && line.center_y() >= 850)
    {
        filters |= match line.text.as_str() {
            "all" => 1,
            "standard" => 2,
            "add ons" => 4,
            "all standard" => 3,
            "standard add ons" => 6,
            "all standard add ons" => 7,
            _ => 0,
        };
    }
    filters.count_ones() >= 2
}

fn phrase(text: &str, label: &str) -> bool {
    text == label
        || text.starts_with(&format!("{label} "))
        || text.ends_with(&format!(" {label}"))
        || text.contains(&format!(" {label} "))
}

fn network_browser(lines: &[HudLine]) -> bool {
    if !lines
        .iter()
        .any(|line| heading(line) && matches!(line.text.as_str(), "online" | "multiplayer"))
    {
        return false;
    }
    let mut controls = 0_u8;
    for line in lines
        .iter()
        .filter(|line| control_size(line) && line.center_y() >= 720)
    {
        for (index, label) in [
            "local networking",
            "global networking",
            "enter server address",
            "your profile",
        ]
        .iter()
        .enumerate()
        {
            if phrase(&line.text, label) {
                controls |= 1 << index;
            }
        }
    }
    controls.count_ones() >= 3 || controls & 0b0011 == 0b0011
}

fn help_browser(lines: &[HudLine]) -> bool {
    let help = lines.iter().any(|line| {
        heading(line)
            && line.text.split_whitespace().count() <= 4
            && (line.text == "help" || line.text.ends_with(" help"))
    });
    if !help {
        return false;
    }
    let mut sections = 0_u8;
    for line in lines
        .iter()
        .filter(|line| control_size(line) && line.center_x() <= 280 && line.center_y() >= 120)
    {
        sections |= match line.text.as_str() {
            "general" => 1,
            "game modes" => 2,
            "powerups" | "power ups" => 4,
            "story mode" => 8,
            "multiplayer" | "multi player" => 16,
            _ => 0,
        };
    }
    sections.count_ones() >= 3
}

fn collection_browser(genre: GameGenre, lines: &[HudLine]) -> bool {
    if !matches!(genre, GameGenre::Shooter | GameGenre::Moba) {
        return false;
    }
    let mut navigation = 0_u8;
    for line in lines
        .iter()
        .filter(|line| control(line) && line.center_y() <= 100)
    {
        for (index, label) in ["agents", "collection", "career", "store"]
            .iter()
            .enumerate()
        {
            if phrase(&line.text, label) {
                navigation |= 1 << index;
            }
        }
    }
    let details = lines.iter().any(|line| {
        control(line)
            && line.centered()
            && (500..=850).contains(&line.center_y())
            && phrase(&line.text, "view contract")
    });
    navigation.count_ones() >= 3 && details || character_contract(lines)
}

fn character_contract(lines: &[HudLine]) -> bool {
    let role = lines.iter().any(|line| {
        control(line)
            && (80..=300).contains(&line.center_y())
            && (600..=900).contains(&line.center_x())
            && matches!(
                line.text.as_str(),
                "duelist" | "initiator" | "controller" | "sentinel"
            )
    });
    role && lines.iter().any(|line| {
        let action_row = |line: &HudLine| {
            control(line)
                && (500..=850).contains(&line.center_y())
                && (300..=700).contains(&line.center_x())
                && (30..=400).contains(&(line.right - line.left))
        };
        action_row(line)
            && (line.text == "activate view contract"
                || line.text == "activate"
                    && lines.iter().any(|other| {
                        action_row(other)
                            && other.text == "view contract"
                            && (line.center_y() - other.center_y()).abs() <= 20
                            && (0..=80).contains(&(other.left - line.right))
                    }))
    })
}

fn configurator(genre: GameGenre, lines: &[HudLine]) -> bool {
    if !matches!(genre, GameGenre::Simulation | GameGenre::Racing) {
        return false;
    }
    let title = lines.iter().any(|line| {
        configurator_heading(line)
            || matches!(line.text.as_str(), "truck" | "vehicle" | "car")
                && lines.iter().any(|other| {
                    other.text == "configurator"
                        && line
                            .joined(other)
                            .is_some_and(|joined| configurator_heading(&joined))
                })
    });
    if !title {
        return false;
    }
    let mut controls = 0_u8;
    for line in lines.iter().filter(|line| control_size(line)) {
        controls |= match line.text.as_str() {
            "accessories" => 1,
            "confirm" | "confirm order" => 2,
            text if amount_label(text, "total to pay") => 4,
            text if amount_label(text, "refunds") => 8,
            _ => 0,
        };
    }
    controls.count_ones() >= 2 && controls & 0b1100 != 0
}

fn configurator_heading(line: &HudLine) -> bool {
    line.center_y() <= 120
        && (16..=80).contains(&line.line_height)
        && matches!(
            line.text.as_str(),
            "truck configurator" | "vehicle configurator" | "car configurator"
        )
}

fn amount_label(text: &str, label: &str) -> bool {
    if text == label {
        return true;
    }
    text.strip_prefix(label)
        .and_then(|tail| tail.strip_prefix(' '))
        .is_some_and(|amount| {
            (1..=16).contains(&amount.len())
                && (1..=4).contains(&amount.split_whitespace().count())
                && amount
                    .split_whitespace()
                    .all(|group| group.bytes().all(|byte| byte.is_ascii_digit()))
        })
}

fn choice_label(text: &str, label: &str) -> bool {
    if text == label {
        return true;
    }
    text.strip_prefix(label)
        .and_then(|tail| tail.strip_prefix(' '))
        .is_some_and(|detail| {
            let mut words = detail.split_whitespace();
            matches!(words.next(), Some("receive" | "gain" | "lose"))
                && (1..=12).contains(&words.count())
                && detail.bytes().any(|byte| byte.is_ascii_digit())
        })
}

fn opposed_choice_menu(lines: &[HudLine]) -> bool {
    let choice = |line: &HudLine| {
        control(line)
            && (20..=70).contains(&line.line_height)
            && (550..=930).contains(&line.center_y())
            && (160..=800).contains(&line.left)
            && line.right <= 950
            && (35..=600).contains(&(line.right - line.left))
    };
    for accept in lines
        .iter()
        .filter(|line| choice(line) && choice_label(&line.text, "accept"))
    {
        for refuse in lines
            .iter()
            .filter(|line| choice(line) && choice_label(&line.text, "refuse"))
        {
            let (upper, lower) = if accept.top < refuse.top {
                (accept, refuse)
            } else {
                (refuse, accept)
            };
            if accept.text != "accept" && refuse.text != "refuse"
                || (upper.left - lower.left).abs() > 30
                || !(12..=140).contains(&(lower.top - upper.bottom))
                || upper.line_height.min(lower.line_height) * 3
                    < upper.line_height.max(lower.line_height) * 2
            {
                continue;
            }
            let narrative = |line: &HudLine| {
                control(line)
                    && line.text.split_whitespace().count() >= 5
                    && (160..=650).contains(&(line.right - line.left))
                    && (line.left - upper.left).abs() <= 100
                    && line.bottom <= upper.top - 40
            };
            if lines.iter().filter(|line| narrative(line)).any(|first| {
                lines.iter().any(|second| {
                    narrative(second)
                        && second.top >= first.bottom - 8
                        && lines.iter().any(|title| {
                            control(title)
                                && (20..=80).contains(&title.line_height)
                                && (100..=300).contains(&title.center_y())
                                && title.centered()
                                && (60..=500).contains(&(title.right - title.left))
                                && (2..=4).contains(&title.text.split_whitespace().count())
                                && title.text.len() <= 60
                                && title.bottom <= first.top - 30
                        })
                })
            }) {
                return true;
            }
        }
    }
    false
}

fn inventory_field(text: &str) -> u8 {
    match text {
        "rarity" => 1,
        "type" => 2,
        "cost" => 4,
        "name" => 8,
        "weight" => 16,
        "value" => 32,
        _ => 0,
    }
}

fn inventory_browser(lines: &[HudLine]) -> bool {
    // An exact footer may occupy the same corner as a chat overlay. It only
    // counts together with three independent inventory fields above it.
    if !lines.iter().any(|line| {
        matches!(line.text.as_str(), "return" | "back")
            && (22..=70).contains(&line.line_height)
            && (600..=950).contains(&line.center_y())
            && (25..=160).contains(&(line.right - line.left))
    }) {
        return false;
    }
    let fields: Vec<_> = lines
        .iter()
        .filter(|line| {
            inventory_field(&line.text) != 0
                && (16..=60).contains(&line.line_height)
                && (80..=350).contains(&line.center_y())
                && (150..=850).contains(&line.center_x())
                && (24..=180).contains(&(line.right - line.left))
        })
        .collect();
    let same_row = |a: &HudLine, b: &HudLine| {
        let small_height = a.line_height.min(b.line_height);
        let large_height = a.line_height.max(b.line_height);
        (a.center_y() - b.center_y()).abs() <= small_height / 2
            && small_height * 3 >= large_height * 2
            && (a.right + 12 <= b.left || b.right + 12 <= a.left)
    };
    for (index, first) in fields.iter().enumerate() {
        for (offset, second) in fields[index + 1..].iter().enumerate() {
            if !same_row(first, second) {
                continue;
            }
            for third in &fields[index + offset + 2..] {
                let mask = inventory_field(&first.text)
                    | inventory_field(&second.text)
                    | inventory_field(&third.text);
                let inventory_labels = mask & 0b010001 != 0 || mask & 0b000110 == 0b000110;
                let span = first.right.max(second.right).max(third.right)
                    - first.left.min(second.left).min(third.left);
                if mask.count_ones() == 3
                    && inventory_labels
                    && span >= 180
                    && same_row(first, third)
                    && same_row(second, third)
                {
                    return true;
                }
            }
        }
    }
    false
}

fn acquisition_prompt(text: &str) -> bool {
    let mut words = text.split_whitespace();
    if !matches!(words.next(), Some("choose" | "select" | "take")) {
        return false;
    }
    let mut object = words.next();
    if matches!(object, Some("a" | "an" | "one")) {
        object = words.next();
    }
    if object == Some("new") {
        object = words.next();
    }
    matches!(
        object,
        Some("card" | "reward" | "item" | "spell" | "upgrade")
    ) && words.next().is_none()
}

fn reward_skip(text: &str) -> bool {
    text == "skip"
        || text.strip_prefix("skip ").is_some_and(|object| {
            matches!(
                object,
                "cards" | "rewards" | "items" | "spells" | "upgrades"
            ) || ((1..=6).contains(&object.len())
                && object.bytes().all(|byte| byte.is_ascii_digit()))
        })
}

fn reward_prompts(lines: &[HudLine]) -> Vec<HudLine> {
    let mut prompts = Vec::new();
    for first in lines.iter().filter(|line| {
        matches!(
            line.text.split_whitespace().next(),
            Some("choose" | "select" | "take")
        )
    }) {
        let mut prompt = first.clone();
        // OCR can split a short heading into several neighbors. Include every
        // adjacent fragment so instructional prose cannot become a shorter label.
        for _ in 0..4 {
            let next = lines
                .iter()
                .filter(|line| {
                    let small = prompt.line_height.min(line.line_height);
                    let large = prompt.line_height.max(line.line_height);
                    (0..=36).contains(&(line.left - prompt.right))
                        && (prompt.center_y() - line.center_y()).abs() <= small / 3
                        && small * 3 >= large * 2
                })
                .min_by_key(|line| line.left);
            let Some(next) = next else { break };
            let Some(joined) = prompt.joined(next) else {
                break;
            };
            prompt = joined;
        }
        prompts.push(prompt);
    }
    prompts
}

pub(super) fn reward_choice_menu(lines: &[HudLine]) -> bool {
    for prompt in reward_prompts(lines).iter().filter(|line| {
        acquisition_prompt(&line.text)
            && (22..=80).contains(&line.line_height)
            && (250..=750).contains(&line.center_x())
            && (120..=420).contains(&line.center_y())
            && (70..=420).contains(&(line.right - line.left))
    }) {
        let skip = lines.iter().find(|line| {
            reward_skip(&line.text)
                && (16..=70).contains(&line.line_height)
                && line.top >= 750
                && (line.center_x() - prompt.center_x()).abs() <= 150
                && (20..=180).contains(&(line.right - line.left))
        });
        let Some(skip) = skip else { continue };
        let title = |line: &HudLine| {
            control(line)
                && (20..=65).contains(&line.line_height)
                && (40..=260).contains(&(line.right - line.left))
                && (200..=800).contains(&line.center_x())
                && line.top >= prompt.bottom + 100
                && line.bottom <= skip.top - 120
                && line.text.len() <= 60
                && line.text.split_whitespace().count() <= 6
                && line.text.chars().filter(|c| c.is_alphabetic()).count() >= 4
        };
        // A shared printed name can still identify distinct physical variants.
        for left in lines.iter().filter(|line| title(line)) {
            if left.center_x() >= prompt.center_x() - 40 {
                continue;
            }
            if lines.iter().any(|right| {
                title(right)
                    && right.center_x() >= prompt.center_x() + 40
                    && right.left - left.right >= 40
                    && (left.center_y() - right.center_y()).abs()
                        <= left.line_height.min(right.line_height) / 2
                    && left.line_height.min(right.line_height) * 3
                        >= left.line_height.max(right.line_height) * 2
                    && ((left.center_x() + right.center_x()) / 2 - prompt.center_x()).abs() <= 100
            }) {
                return true;
            }
        }
    }
    false
}

fn collection_records(lines: &[HudLine]) -> bool {
    let header = |line: &HudLine| {
        (20..=80).contains(&line.line_height)
            && (40..=180).contains(&line.center_y())
            && (50..=900).contains(&line.center_x())
            && (40..=450).contains(&(line.right - line.left))
    };
    for collection in lines.iter().filter(|line| {
        header(line)
            && matches!(
                line.text.as_str(),
                "collection"
                    | "card collection"
                    | "unit collection"
                    | "item collection"
                    | "card library"
                    | "item library"
            )
    }) {
        for records in lines.iter().filter(|line| {
            header(line)
                && matches!(
                    line.text.as_str(),
                    "best win streaks"
                        | "win streaks"
                        | "clan progress"
                        | "collection progress"
                        | "career statistics"
                        | "records"
                        | "statistics"
                        | "progress"
                )
                && (line.right + 30 <= collection.left || collection.right + 30 <= line.left)
                && (line.center_y() - collection.center_y()).abs()
                    <= line.line_height.max(collection.line_height) / 2
        }) {
            let rows: Vec<_> = lines
                .iter()
                .filter(|line| {
                    (20..=70).contains(&line.line_height)
                        && (145..=840).contains(&line.center_y())
                        && line.top >= collection.bottom.max(records.bottom) + 25
                        && line.left >= 150
                        && line.right <= 850
                        && (40..=350).contains(&(line.right - line.left))
                        && line.text.len() <= 60
                        && line.text.split_whitespace().count() <= 7
                        && line.text.chars().filter(|c| c.is_alphabetic()).count() >= 4
                })
                .collect();
            for first in &rows {
                for second in &rows {
                    let first_step = second.center_y() - first.center_y();
                    if !(65..=230).contains(&first_step)
                        || second.top < first.bottom + 30
                        || first.text == second.text
                    {
                        continue;
                    }
                    if rows.iter().any(|third| {
                        let second_step = third.center_y() - second.center_y();
                        let left_span = first.left.max(second.left).max(third.left)
                            - first.left.min(second.left).min(third.left);
                        let center_span = first
                            .center_x()
                            .max(second.center_x())
                            .max(third.center_x())
                            - first
                                .center_x()
                                .min(second.center_x())
                                .min(third.center_x());
                        let small_height = first
                            .line_height
                            .min(second.line_height)
                            .min(third.line_height);
                        let large_height = first
                            .line_height
                            .max(second.line_height)
                            .max(third.line_height);
                        (65..=230).contains(&second_step)
                            && third.top >= second.bottom + 30
                            && third.bottom - first.top >= 220
                            && first_step.max(second_step) <= first_step.min(second_step) * 2 + 10
                            && (left_span <= 45 || center_span <= 45)
                            && small_height * 2 >= large_height
                            && third.text != first.text
                            && third.text != second.text
                    }) {
                        return true;
                    }
                }
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game_text::{HudText, classify};
    use crate::profile::Situation;

    fn line(text: &str, bounds: [i32; 4]) -> HudLine {
        HudLine::new(text, bounds).unwrap()
    }

    #[test]
    fn race_setup_needs_start_control_and_multiple_configuration_labels() {
        let make = || {
            vec![
                line("Number of laps", [505, 520, 640, 565]),
                line("Number of AI karts", [505, 590, 670, 635]),
                line("Start Race", [450, 920, 550, 965]),
            ]
        };
        assert_eq!(
            classify(GameGenre::Racing, make()),
            HudText::Scene(Situation::Menu)
        );
        assert_eq!(classify(GameGenre::Shooter, make()), HudText::Unknown);
        let mut incomplete = make();
        incomplete.remove(1);
        assert_eq!(classify(GameGenre::Racing, incomplete), HudText::Unknown);
        assert_eq!(
            classify(
                GameGenre::Racing,
                [line("Start Race", [450, 920, 550, 965])]
            ),
            HudText::Unknown
        );
    }

    #[test]
    fn network_navigation_is_distinct_from_a_current_matchmaking_status() {
        let labels = vec![
            line("Online", [440, 10, 560, 90]),
            line("Local Networking", [80, 840, 235, 890]),
            line("Global Networking", [310, 840, 470, 890]),
        ];
        assert_eq!(
            classify(GameGenre::Racing, labels),
            HudText::Scene(Situation::Menu)
        );
        assert_eq!(
            classify(GameGenre::Racing, [line("Online", [440, 10, 560, 90])]),
            HudText::Unknown
        );
        assert_eq!(
            classify(
                GameGenre::Racing,
                [line(
                    "Read about local networking and global networking",
                    [50, 600, 900, 650]
                )]
            ),
            HudText::Unknown
        );
    }

    #[test]
    fn menu_footer_and_sidebar_controls_need_their_top_heading() {
        let help = || {
            vec![
                line("SuperTuxKart Help", [320, 10, 680, 90]),
                line("General", [90, 130, 180, 165]),
                line("Story Mode", [75, 640, 180, 685]),
                line("Multiplayer", [70, 900, 180, 950]),
            ]
        };
        assert_eq!(
            classify(GameGenre::Racing, help()),
            HudText::Scene(Situation::Menu)
        );
        assert_eq!(
            classify(GameGenre::Racing, help().into_iter().skip(1)),
            HudText::Unknown
        );
        let kart = || {
            vec![
                line("Choose a Kart", [370, 20, 630, 90]),
                line("All Standard", [160, 930, 535, 965]),
                line("Add Ons", [780, 935, 855, 965]),
            ]
        };
        assert_eq!(
            classify(GameGenre::Racing, kart()),
            HudText::Scene(Situation::Menu)
        );
        assert_eq!(
            classify(GameGenre::Racing, kart().into_iter().skip(1)),
            HudText::Unknown
        );
    }

    #[test]
    fn collection_controls_do_not_establish_timed_character_selection() {
        let labels = vec![
            line("Agents", [260, 10, 370, 35]),
            line("Career", [595, 10, 630, 35]),
            line("Store", [735, 10, 765, 35]),
            line("Activate View Contract", [385, 730, 605, 765]),
        ];
        assert_eq!(
            classify(GameGenre::Shooter, labels),
            HudText::Scene(Situation::Menu)
        );
        assert_eq!(
            classify(
                GameGenre::Shooter,
                [line("View Contract", [385, 730, 605, 765])]
            ),
            HudText::Unknown
        );
    }

    #[test]
    fn recorded_character_contract_uses_readable_actions_without_guessing_navigation() {
        let labels = || {
            vec![
                line("batrlepass adents play faneer collecten", [265, 2, 701, 30]),
                line("duelist", [707, 138, 765, 161]),
                line("activate view contract", [387, 736, 601, 766]),
            ]
        };
        assert_eq!(
            classify(GameGenre::Shooter, labels()),
            HudText::Scene(Situation::Menu),
        );
        assert_eq!(classify(GameGenre::Auto, labels()), HudText::Unknown);
        assert_eq!(classify(GameGenre::Racing, labels()), HudText::Unknown);
        assert_eq!(
            classify(
                GameGenre::Shooter,
                [
                    line("sentinel", [707, 138, 780, 161]),
                    line("activate", [355, 730, 475, 765]),
                    line("view contract", [485, 730, 615, 765]),
                ],
            ),
            HudText::Scene(Situation::Menu),
        );
    }

    #[test]
    fn character_contract_needs_its_role_and_bounded_explicit_action_row() {
        let role = || line("duelist", [707, 138, 765, 161]);
        let actions = || line("activate view contract", [387, 736, 601, 766]);
        assert_eq!(classify(GameGenre::Shooter, [actions()]), HudText::Unknown,);
        for label in [
            "activate",
            "view contract",
            "activate this agent and view contract",
            "player activate view contract",
            "activate view contract rewards",
            "activale view contracl",
        ] {
            assert_eq!(
                classify(
                    GameGenre::Shooter,
                    [role(), line(label, [387, 736, 601, 766])],
                ),
                HudText::Unknown,
                "{label}",
            );
        }
        for bounds in [
            [15, 736, 230, 766],
            [387, 436, 601, 466],
            [387, 900, 601, 930],
            [200, 736, 800, 766],
            [387, 736, 601, 750],
        ] {
            assert_eq!(
                classify(
                    GameGenre::Shooter,
                    [role(), line("activate view contract", bounds)],
                ),
                HudText::Unknown,
                "{bounds:?}",
            );
        }
        for bounds in [[707, 438, 765, 461], [107, 138, 165, 161]] {
            assert_eq!(
                classify(GameGenre::Shooter, [line("duelist", bounds), actions()]),
                HudText::Unknown,
                "{bounds:?}",
            );
        }
        for bounds in [[485, 790, 615, 825], [600, 730, 730, 765]] {
            assert_eq!(
                classify(
                    GameGenre::Shooter,
                    [
                        role(),
                        line("activate", [355, 730, 475, 765]),
                        line("view contract", bounds),
                    ],
                ),
                HudText::Unknown,
                "{bounds:?}",
            );
        }
    }

    #[test]
    fn small_configurator_labels_require_independent_financial_controls() {
        let title = || line("Truck Configurator", [46, 30, 170, 52]);
        let total = || line("Total to pay: €3,998", [9, 881, 209, 902]);
        let confirm = || line("Confirm Order", [90, 935, 170, 962]);
        assert_eq!(
            classify(GameGenre::Simulation, [title(), total(), confirm()]),
            HudText::Scene(Situation::Menu),
        );
        assert_eq!(
            classify(
                GameGenre::Simulation,
                [
                    line("Vehicle", [46, 30, 100, 52]),
                    line("Configurator", [108, 30, 190, 52]),
                    total(),
                    line("Refunds: €1,197", [9, 850, 209, 872]),
                ],
            ),
            HudText::Scene(Situation::Menu),
        );
        assert_eq!(
            classify(GameGenre::Simulation, [title(), total()]),
            HudText::Unknown,
        );
        assert_eq!(
            classify(GameGenre::Shooter, [title(), total(), confirm()]),
            HudText::Unknown,
        );
        for text in [
            "Truck",
            "Truck conf figura",
            "Truck configurator tips",
            "Open truck configurator",
            "Truck configurator 8805",
        ] {
            assert_eq!(
                classify(
                    GameGenre::Simulation,
                    [line(text, [46, 30, 270, 52]), total(), confirm()],
                ),
                HudText::Unknown,
                "{text}",
            );
        }
        for text in [
            "Total to pay later",
            "Total to pay 3998 more",
            "Total to pay 2/3",
            "Total to pay 30%",
            "Total to pay 1 2 3 4 5",
            "Refunds are not available",
        ] {
            assert_eq!(
                classify(
                    GameGenre::Simulation,
                    [title(), line(text, [9, 881, 209, 902]), confirm()],
                ),
                HudText::Unknown,
                "{text}",
            );
        }
        assert_eq!(
            classify(
                GameGenre::Simulation,
                [
                    line("Truck Configurator", [46, 330, 170, 352]),
                    total(),
                    confirm(),
                ],
            ),
            HudText::Unknown,
        );
    }

    #[test]
    fn menu_headers_without_their_controls_do_not_replace_gameplay() {
        for text in [
            "Choose a Kart",
            "Game Help",
            "Truck Configurator",
            "Online",
            "Multiplayer",
        ] {
            assert_eq!(
                classify(GameGenre::Racing, [line(text, [300, 20, 700, 80])]),
                HudText::Unknown,
                "{text}"
            );
        }
    }

    fn recorded_choices() -> Vec<HudLine> {
        vec![
            line("council of ghosts", [226, 225, 367, 255]),
            line(
                "continue your ascent thick black smoke",
                [473, 330, 734, 366],
            ),
            line("another puppet of neow i think", [429, 469, 648, 508]),
            line(
                "accept receive 5 apparition lose 50% max hp",
                [446, 750, 762, 788],
            ),
            line("refuse", [443, 827, 501, 861]),
        ]
    }

    #[test]
    fn recorded_opposed_choices_need_title_narrative_and_both_actions() {
        for genre in [
            GameGenre::TurnBased,
            GameGenre::ActionAdventure,
            GameGenre::Auto,
        ] {
            assert_eq!(
                classify(genre, recorded_choices()),
                HudText::Scene(Situation::Menu),
            );
        }
        for missing in 0..5 {
            let mut incomplete = recorded_choices();
            incomplete.remove(missing);
            assert_eq!(
                classify(GameGenre::TurnBased, incomplete),
                HudText::Unknown,
                "missing row {missing}",
            );
        }
        let mut generic = recorded_choices();
        generic[0] = line("A New Offer", [220, 180, 380, 215]);
        generic[1] = line("A traveller offers to trade supplies", [440, 330, 800, 366]);
        generic[2] = line("You can decide whether to trade", [440, 430, 780, 466]);
        generic[3] = line("Accept", [446, 750, 520, 788]);
        assert_eq!(
            classify(GameGenre::ActionRpg, generic),
            HudText::Scene(Situation::Menu),
        );
    }

    #[test]
    fn opposed_choices_require_separate_aligned_compact_rows() {
        for bounds in [
            [603, 827, 661, 861],
            [443, 770, 501, 804],
            [443, 790, 501, 824],
            [443, 940, 501, 974],
            [443, 400, 501, 434],
            [443, 827, 501, 839],
            [443, 817, 501, 887],
            [43, 827, 101, 861],
        ] {
            let mut misplaced = recorded_choices();
            misplaced[4] = line("refuse", bounds);
            assert_eq!(
                classify(GameGenre::TurnBased, misplaced),
                HudText::Unknown,
                "{bounds:?}",
            );
        }
        for bounds in [[700, 330, 990, 366], [473, 745, 734, 781]] {
            let mut misplaced = recorded_choices();
            misplaced[1] = line("continue your ascent thick black smoke", bounds);
            assert_eq!(
                classify(GameGenre::TurnBased, misplaced),
                HudText::Unknown,
                "narrative {bounds:?}",
            );
        }
    }

    #[test]
    fn dialogue_mentions_and_unreadable_actions_do_not_become_choice_controls() {
        for text in [
            "we accept your offer",
            "accept your fate",
            "acceptable rewards",
            "accept receive rewards",
            "accept 5 rewards",
            "accepl receive 5 rewards",
        ] {
            let mut dialogue = recorded_choices();
            dialogue[3] = line(text, [446, 750, 762, 788]);
            assert_eq!(
                classify(GameGenre::TurnBased, dialogue),
                HudText::Unknown,
                "{text}",
            );
        }
        for text in ["they refuse", "refused", "refuse the offer", "refusc"] {
            let mut dialogue = recorded_choices();
            dialogue[4] = line(text, [443, 827, 601, 861]);
            assert_eq!(
                classify(GameGenre::TurnBased, dialogue),
                HudText::Unknown,
                "{text}",
            );
        }
        let mut descriptive_pair = recorded_choices();
        descriptive_pair[4] = line("refuse lose 5 supplies", [443, 827, 651, 861]);
        assert_eq!(
            classify(GameGenre::TurnBased, descriptive_pair),
            HudText::Unknown,
        );
        let mut dialogue = recorded_choices();
        dialogue[3] = line("You may accept the offer", [446, 750, 762, 788]);
        dialogue[4] = line("They will refuse", [443, 827, 601, 861]);
        dialogue.push(line("Skip dialogue", [600, 900, 780, 940]));
        assert_eq!(
            classify(GameGenre::TurnBased, dialogue),
            HudText::Scene(Situation::Dialogue),
        );
    }

    #[test]
    fn explicit_dialogue_and_cinematic_controls_keep_their_phase_with_valid_choices() {
        for (text, phase) in [
            ("Skip dialogue", Situation::Dialogue),
            ("Skip cinematic", Situation::Cinematic),
        ] {
            let mut choices = recorded_choices();
            choices.push(line(text, [600, 900, 780, 940]));
            assert!(opposed_choice_menu(&choices));
            assert_eq!(
                classify(GameGenre::TurnBased, choices),
                HudText::Scene(phase),
                "{text}",
            );
        }
        let mut choices = recorded_choices();
        choices.push(line("Skip", [600, 900, 780, 940]));
        assert_eq!(
            classify(GameGenre::TurnBased, choices),
            HudText::Scene(Situation::Menu),
        );
    }

    fn recorded_inventory() -> Vec<HudLine> {
        vec![
            line("rarity", [201, 150, 245, 188]),
            line("type", [323, 158, 359, 194]),
            line("cost", [560, 158, 592, 186]),
            line("return", [32, 811, 90, 852]),
        ]
    }

    #[test]
    fn recorded_inventory_needs_three_distinct_fields_and_an_independent_footer() {
        for genre in [GameGenre::TurnBased, GameGenre::ActionRpg, GameGenre::Auto] {
            assert_eq!(
                classify(genre, recorded_inventory()),
                HudText::Scene(Situation::Menu),
            );
        }
        for missing in 0..4 {
            let mut incomplete = recorded_inventory();
            incomplete.remove(missing);
            assert_eq!(
                classify(GameGenre::TurnBased, incomplete),
                HudText::Unknown,
                "missing row {missing}",
            );
        }
        let mut duplicate = recorded_inventory();
        duplicate[1] = line("rarity", [323, 158, 389, 194]);
        assert_eq!(classify(GameGenre::TurnBased, duplicate), HudText::Unknown);
        for text in ["return cards", "back to battle", "returned", "refurn"] {
            let mut ambiguous = recorded_inventory();
            ambiguous[3] = line(text, [32, 811, 190, 852]);
            assert_eq!(
                classify(GameGenre::TurnBased, ambiguous),
                HudText::Unknown,
                "{text}",
            );
        }
        assert_eq!(
            classify(
                GameGenre::ActionRpg,
                [
                    line("Name", [190, 150, 255, 185]),
                    line("Type", [330, 150, 385, 185]),
                    line("Weight", [500, 150, 585, 185]),
                    line("Back", [700, 850, 775, 890]),
                ],
            ),
            HudText::Scene(Situation::Menu),
        );
    }

    #[test]
    fn inventory_fields_require_one_separate_upper_row_at_a_consistent_scale() {
        for bounds in [
            [323, 258, 359, 294],
            [223, 158, 259, 194],
            [323, 158, 359, 174],
            [323, 158, 359, 228],
            [40, 158, 76, 194],
            [323, 658, 359, 694],
        ] {
            let mut scattered = recorded_inventory();
            scattered[1] = line("type", bounds);
            assert_eq!(
                classify(GameGenre::TurnBased, scattered),
                HudText::Unknown,
                "{bounds:?}",
            );
        }
        let mut stacked = recorded_inventory();
        stacked[1] = line("type", [201, 215, 245, 251]);
        stacked[2] = line("cost", [201, 280, 245, 308]);
        assert_eq!(classify(GameGenre::TurnBased, stacked), HudText::Unknown);
        let mut inline_footer = recorded_inventory();
        inline_footer[3] = line("return", [700, 150, 780, 190]);
        assert_eq!(
            classify(GameGenre::TurnBased, inline_footer),
            HudText::Unknown
        );
        let mut garbled = recorded_inventory();
        garbled[0] = line("rarify", [201, 150, 245, 188]);
        assert_eq!(classify(GameGenre::TurnBased, garbled), HudText::Unknown);
        assert_eq!(
            classify(
                GameGenre::TurnBased,
                [
                    line("Rarity Type Cost", [201, 150, 592, 188]),
                    line("Return", [32, 811, 90, 852]),
                ],
            ),
            HudText::Unknown,
        );
    }

    #[test]
    fn shop_fragments_and_combat_card_costs_do_not_establish_a_menu() {
        assert_eq!(
            classify(
                GameGenre::TurnBased,
                [
                    line("cord removal", [765, 594, 851, 619]),
                    line("service", [778, 616, 831, 652]),
                    line("157", [525, 675, 550, 705]),
                    line("258", [603, 680, 628, 702]),
                    line("leave", [40, 813, 84, 841]),
                ],
            ),
            HudText::Unknown,
        );
        assert_eq!(
            classify(
                GameGenre::TurnBased,
                [
                    line("Attack", [400, 610, 470, 645]),
                    line("Items", [520, 610, 580, 645]),
                    line("Flee", [640, 610, 700, 645]),
                    line("Rarity", [201, 750, 265, 788]),
                    line("Type", [323, 758, 359, 794]),
                    line("Cost", [560, 758, 612, 786]),
                    line("2", [300, 710, 330, 740]),
                    line("Return", [32, 811, 90, 852]),
                ],
            ),
            HudText::Scene(Situation::Combat),
        );
    }

    fn recorded_reward_choice() -> Vec<HudLine> {
        vec![
            line("choose a card", [446, 250, 548, 286]),
            line("animus ofspeed", [354, 625, 460, 663]),
            line("vinemother", [551, 630, 632, 663]),
            line("skip", [460, 958, 489, 1000]),
        ]
    }

    #[test]
    fn card_choice_needs_an_exact_prompt_two_alternatives_and_a_separate_skip() {
        assert_eq!(
            classify(GameGenre::TurnBased, recorded_reward_choice()),
            HudText::Scene(Situation::Menu),
        );
        for missing in 0..4 {
            let mut incomplete = recorded_reward_choice();
            incomplete.remove(missing);
            assert_eq!(
                classify(GameGenre::TurnBased, incomplete),
                HudText::Unknown,
                "missing {missing}",
            );
        }
        let mut items = recorded_reward_choice();
        items[0] = line("Select an item", [400, 230, 600, 270]);
        items[1] = line("Iron Shield", [330, 600, 450, 640]);
        items[2] = line("Healing Potion", [550, 600, 720, 640]);
        items[3] = line("Skip (+25)", [450, 880, 550, 920]);
        assert_eq!(
            classify(GameGenre::Auto, items),
            HudText::Scene(Situation::Menu),
        );
    }

    #[test]
    fn fragmented_reward_headings_keep_the_entire_neighboring_phrase() {
        let mut split = recorded_reward_choice();
        split[0] = line("choose", [450, 255, 501, 283]);
        split.push(line("card", [514, 258, 548, 280]));
        assert_eq!(
            classify(GameGenre::TurnBased, split.clone()),
            HudText::Scene(Situation::Menu),
        );
        split.push(line("to discard", [558, 258, 658, 280]));
        assert_eq!(classify(GameGenre::TurnBased, split), HudText::Unknown);
        let mut distant = recorded_reward_choice();
        distant[0] = line("choose", [300, 255, 351, 283]);
        distant.push(line("card", [514, 258, 548, 280]));
        assert_eq!(classify(GameGenre::TurnBased, distant), HudText::Unknown);
        let mut other_row = recorded_reward_choice();
        other_row[0] = line("choose", [450, 255, 501, 283]);
        other_row.push(line("card", [514, 310, 548, 332]));
        assert_eq!(classify(GameGenre::TurnBased, other_row), HudText::Unknown);
    }

    #[test]
    fn reward_options_need_two_columns_at_the_same_scale_below_the_prompt() {
        for bounds in [
            [551, 730, 632, 763],
            [410, 630, 491, 663],
            [551, 630, 632, 645],
            [551, 630, 632, 700],
            [551, 340, 632, 373],
            [551, 890, 632, 923],
        ] {
            let mut misplaced = recorded_reward_choice();
            misplaced[2] = line("vinemother", bounds);
            assert_eq!(
                classify(GameGenre::TurnBased, misplaced),
                HudText::Unknown,
                "{bounds:?}",
            );
        }
        for bounds in [[60, 958, 100, 1000], [460, 650, 500, 690]] {
            let mut misplaced = recorded_reward_choice();
            misplaced[3] = line("skip", bounds);
            assert_eq!(classify(GameGenre::TurnBased, misplaced), HudText::Unknown);
        }
        let mut duplicate = recorded_reward_choice();
        duplicate[2] = line("animus ofspeed", [551, 630, 682, 663]);
        assert_eq!(classify(GameGenre::TurnBased, duplicate), HudText::Unknown);
    }

    #[test]
    fn card_description_text_and_explicit_dialogue_do_not_become_reward_menus() {
        for text in [
            "Choose a card to discard",
            "You may choose a card",
            "Choose one",
            "Choosc a card",
            "Draw a card",
        ] {
            let mut description = recorded_reward_choice();
            description[0] = line(text, [350, 250, 650, 286]);
            assert_eq!(
                classify(GameGenre::TurnBased, description),
                HudText::Unknown,
                "{text}",
            );
        }
        for (text, expected) in [
            ("Skip dialogue", Situation::Dialogue),
            ("Skip cinematic", Situation::Cinematic),
        ] {
            let mut dialogue = recorded_reward_choice();
            dialogue.push(line(text, [350, 850, 650, 890]));
            assert_eq!(
                classify(GameGenre::TurnBased, dialogue),
                HudText::Scene(expected),
            );
        }
    }

    #[test]
    fn an_explicit_outcome_keeps_priority_over_a_following_reward_choice() {
        for (label, expected) in [
            ("Victory", Situation::Victory),
            ("Defeat", Situation::Defeat),
        ] {
            let mut reward = recorded_reward_choice();
            reward.push(line(label, [350, 350, 650, 430]));
            assert_eq!(
                classify(GameGenre::TurnBased, reward),
                HudText::Scene(expected),
            );
        }
    }

    fn recorded_collection_headers_and_rows() -> Vec<HudLine> {
        vec![
            line("best win streaks", [71, 77, 167, 105]),
            line("card collection", [578, 72, 660, 104]),
            line("u hellhorned", [296, 136, 395, 177]),
            line("2 awoken", [295, 261, 375, 302]),
            line("8 stygian guard", [298, 394, 412, 427]),
        ]
    }

    #[test]
    fn collection_records_need_exact_independent_headers_and_repeated_rows() {
        assert_eq!(
            classify(GameGenre::TurnBased, recorded_collection_headers_and_rows()),
            HudText::Scene(Situation::Menu),
        );
        for missing in 0..5 {
            let mut incomplete = recorded_collection_headers_and_rows();
            incomplete.remove(missing);
            assert_eq!(
                classify(GameGenre::TurnBased, incomplete),
                HudText::Unknown,
                "missing {missing}",
            );
        }
        let mut garbled = recorded_collection_headers_and_rows();
        garbled[1] = line("cand collection", [579, 66, 660, 105]);
        assert_eq!(classify(GameGenre::TurnBased, garbled), HudText::Unknown);
        let mut garbled = recorded_collection_headers_and_rows();
        garbled[0] = line("clan progres", [242, 72, 317, 122]);
        assert_eq!(classify(GameGenre::TurnBased, garbled), HudText::Unknown);
        assert_eq!(
            classify(
                GameGenre::Auto,
                [
                    line("Statistics", [180, 60, 320, 100]),
                    line("Unit Collection", [500, 60, 700, 100]),
                    line("Sword unit", [300, 180, 450, 215]),
                    line("Shield unit", [300, 300, 460, 335]),
                    line("Bow unit", [300, 420, 430, 455]),
                ],
            ),
            HudText::Scene(Situation::Menu),
        );
    }

    #[test]
    fn collection_columns_cannot_be_replaced_by_scattered_or_duplicate_prose() {
        for bounds in [
            [650, 261, 730, 302],
            [295, 181, 375, 222],
            [295, 520, 375, 561],
            [295, 261, 375, 276],
        ] {
            let mut scattered = recorded_collection_headers_and_rows();
            scattered[3] = line("2 awoken", bounds);
            assert_eq!(
                classify(GameGenre::TurnBased, scattered),
                HudText::Unknown,
                "{bounds:?}",
            );
        }
        let mut duplicate = recorded_collection_headers_and_rows();
        duplicate[4] = line("2 awoken", [298, 394, 412, 427]);
        assert_eq!(classify(GameGenre::TurnBased, duplicate), HudText::Unknown);
        let mut stacked_headers = recorded_collection_headers_and_rows();
        stacked_headers[1] = line("card collection", [71, 140, 190, 172]);
        assert_eq!(
            classify(GameGenre::TurnBased, stacked_headers),
            HudText::Unknown
        );
        let mut dialogue = recorded_collection_headers_and_rows();
        dialogue.push(line("Skip dialogue", [350, 850, 650, 890]));
        assert_eq!(
            classify(GameGenre::TurnBased, dialogue),
            HudText::Scene(Situation::Dialogue),
        );
    }

    #[test]
    fn location_names_and_narration_do_not_establish_a_menu() {
        for (text, bounds) in [
            ("t he wildwood", [93, 713, 189, 758]),
            ("you had reached the wetlands", [307, 30, 681, 83]),
        ] {
            assert_eq!(
                classify(GameGenre::TurnBased, [line(text, bounds)]),
                HudText::Unknown,
            );
        }
    }

    #[test]
    fn recorded_reward_variants_need_distinct_boxes_and_an_independent_skip() {
        use crate::game_text::relational_test_support::{fixture, input};
        let fixture = fixture();
        let case = fixture
            .cases
            .iter()
            .find(|case| case.has_role("reward_positive"))
            .unwrap();
        let original = input(&case.full_lines);
        assert!(reward_choice_menu(&original));
        assert_eq!(
            classify(case.genre, original.clone()),
            HudText::Scene(Situation::Menu),
        );
        let mut missing_skip = original.clone();
        missing_skip.retain(|line| !reward_skip(&line.text));
        assert!(!reward_choice_menu(&missing_skip));

        let first = original
            .iter()
            .find(|line| line.text == "bow snipe" && line.center_x() < 400)
            .unwrap();
        let mut duplicate: Vec<_> = original
            .iter()
            .filter(|line| {
                matches!(
                    line.text.as_str(),
                    "take a spell" | "skip upgrades" | "bow snipe"
                )
            })
            .cloned()
            .collect();
        assert_eq!(duplicate.len(), 5);
        assert!(reward_choice_menu(&duplicate));
        for candidate in &mut duplicate {
            if candidate.text == "bow snipe" {
                *candidate = first.clone();
            }
        }
        assert!(!reward_choice_menu(&duplicate));

        let mut narrative = original;
        for candidate in &mut narrative {
            if candidate.text == "take a spell" {
                candidate.text = "take a spell from your deck next turn".into();
            }
        }
        assert!(!reward_choice_menu(&narrative));
    }

    #[test]
    fn exact_functional_reward_actions_do_not_accept_instruction_fragments() {
        for text in [
            "take a spell",
            "select a new card",
            "choose one reward",
            "take an item",
        ] {
            assert!(acquisition_prompt(text), "{text}");
        }
        for text in [
            "you can take a spell",
            "take a spell next turn",
            "select a new card from your hand",
            "take damage",
            "choose one",
        ] {
            assert!(!acquisition_prompt(text), "{text}");
        }
        assert!(reward_skip("skip upgrades"));
        assert!(!reward_skip("skip upgrades until next turn"));
        assert!(!reward_skip("skip dialogue"));
    }

    #[test]
    fn reward_extensions_keep_recorded_outcomes_and_all_non_target_controls() {
        use crate::game_text::relational_test_support::{fixture, input, reading};
        let fixture = fixture();
        let controls: Vec<_> = fixture
            .cases
            .iter()
            .filter(|case| case.has_role("non_target_control"))
            .collect();
        assert_eq!(controls.len(), 121);
        for case in controls {
            let reading = reading(case);
            assert!(
                !matches!(
                    reading,
                    HudText::Scene(Situation::Menu | Situation::Planning)
                ),
                "{} {}: {reading:?}",
                case.id,
                case.expected,
            );
            if case.has_role("outcome_precedence") {
                assert_eq!(case.baseline_prediction, "Abstain");
                assert_eq!(reading, HudText::Unknown);
                let mut explicit = input(&case.full_lines);
                explicit.push(line("Victory", [350, 100, 650, 160]));
                assert_eq!(
                    classify(case.genre, explicit),
                    HudText::Scene(Situation::Victory),
                );
            }
        }
        let reward = fixture
            .cases
            .iter()
            .find(|case| case.has_role("reward_positive"))
            .unwrap();
        let mut explicit = input(&reward.full_lines);
        explicit.push(line("Victory", [350, 100, 650, 160]));
        assert!(reward_choice_menu(&explicit));
        assert_eq!(
            classify(reward.genre, explicit),
            HudText::Scene(Situation::Victory),
        );
    }
}
