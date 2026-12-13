//! Bardwidth 0.16.0 | Menu evidence from headings and independent controls.

use super::{GameGenre, HudLine};

pub(super) fn visible_controls(genre: GameGenre, lines: &[HudLine]) -> bool {
    if genre == GameGenre::Racing
        && (race_setup(lines) || kart_browser(lines) || network_browser(lines))
    {
        return true;
    }
    help_browser(lines) || collection_browser(genre, lines) || configurator(genre, lines)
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
    navigation.count_ones() >= 3 && details
}

fn configurator(genre: GameGenre, lines: &[HudLine]) -> bool {
    if !matches!(genre, GameGenre::Simulation | GameGenre::Racing) {
        return false;
    }
    let title = lines.iter().any(|line| {
        line.center_y() <= 120
            && line.line_height >= 25
            && matches!(
                line.text.as_str(),
                "truck configurator" | "vehicle configurator" | "car configurator"
            )
    });
    if !title {
        return false;
    }
    let mut controls = 0_u8;
    for line in lines.iter().filter(|line| control_size(line)) {
        controls |= match line.text.as_str() {
            "accessories" => 1,
            "confirm" | "confirm order" => 2,
            "total to pay" => 4,
            "refunds" => 8,
            _ => 0,
        };
    }
    controls.count_ones() >= 2 && controls & 0b1100 != 0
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
}
