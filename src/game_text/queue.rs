//! Bardwidth 0.19.0 | Corroborated matchmaking, ready checks and selection phases.

use super::{GameGenre, HudLine, Situation};

/// A queue status needs its own layout evidence before it can replace gameplay music.
pub(super) fn phase(genre: GameGenre, lines: &[HudLine]) -> Option<Situation> {
    lines
        .iter()
        .filter_map(|status| {
            if let Some(phase) = waiting_status(genre, status, lines) {
                return Some(phase);
            }
            if !matches!(
                status.text.as_str(),
                "finding"
                    | "finding a"
                    | "searching"
                    | "searching for"
                    | "looking for"
                    | "waiting"
                    | "waiting for"
                    | "waiting for other"
                    | "in"
                    | "match"
                    | "game"
                    | "matchmaking"
                    | "confirming"
                    | "ready"
                    | "choose your"
                    | "select your"
                    | "declare your"
                    | "pick your"
            ) {
                return None;
            }
            lines.iter().find_map(|other| {
                status
                    .joined(other)
                    .and_then(|joined| waiting_status(genre, &joined, lines))
            })
        })
        .max_by_key(|phase| match phase {
            Situation::Selection => 3,
            Situation::ReadyCheck => 2,
            _ => 1,
        })
}

fn waiting_status(genre: GameGenre, status: &HudLine, lines: &[HudLine]) -> Option<Situation> {
    if centered_search_clock(genre, status, lines) {
        return Some(Situation::Waiting);
    }
    if !status_position(status) {
        return None;
    }
    if lower_right_match_icon(genre, status, lines) {
        return Some(Situation::Waiting);
    }
    // Some HUDs place their close control on the same OCR line as the label.
    let label = status.text.strip_suffix(" x").unwrap_or(&status.text);
    let phrase = if status.queue_clock {
        label.trim_end_matches(|character: char| character.is_ascii_digit() || character == ' ')
    } else {
        label
    };
    let inline_clock = phrase.len() < label.len();
    let strong = matches!(
        phrase,
        "waiting for players"
            | "waiting for other players"
            | "waiting for all players"
            | "waiting for players to join"
            | "waiting for players to ready up"
            | "waiting for opponents"
            | "waiting for opponent"
            | "waiting for match to start"
            | "waiting for the match to start"
            | "waiting for game to start"
            | "waiting for the game to start"
            | "matchmaking in progress"
    );
    let searching = strong
        || matches!(
            phrase,
            "finding match"
                | "finding a match"
                | "searching for match"
                | "searching for a match"
                | "looking for match"
                | "looking for a match"
                | "finding players"
                | "searching for players"
                | "waiting for match"
                | "waiting for a match"
                | "in queue"
                | "matchmaking"
                | "confirming match"
                | "confirming game"
                | "waiting for party leader"
                | "waiting for party members"
        );
    if searching {
        // A large explicit waiting banner already supplies a full sentence and
        // a distinct status layout. Compact queue labels require another signal.
        if inline_clock || strong && status.banner() && status.line_height >= 40 {
            return Some(Situation::Waiting);
        }
        return lines
            .iter()
            .any(|other| {
                !std::ptr::eq(status, other)
                    && support_position(other)
                    && status.near(other, 330, 220)
                    && (queue_control(&other.text)
                        || queue_timer(other)
                        || (matches!(phrase, "finding match" | "finding a match")
                            && client_icon_clock(genre, status, other))
                        || queue_summary(genre, status, other, lines))
            })
            .then_some(Situation::Waiting);
    }
    if matches!(phrase, "match found" | "game found" | "ready check") {
        let accepted = lines.iter().any(|other| {
            support_position(other)
                && status.near(other, 280, 380)
                && matches!(
                    other.text.as_str(),
                    "accept" | "accept match" | "accept game" | "ready" | "i am ready"
                )
        });
        let second = inline_clock
            || lines.iter().any(|other| {
                support_position(other)
                    && status.near(other, 280, 380)
                    && (matches!(
                        other.text.as_str(),
                        "decline" | "decline match" | "not ready"
                    ) || queue_timer(other)
                        || status.near(other, 160, 280)
                            && other.text.len() <= 2
                            && other.text.parse::<u8>().is_ok_and(|seconds| seconds <= 99))
            });
        return (status.banner() && accepted && second).then_some(Situation::ReadyCheck);
    }
    if matches!(
        genre,
        GameGenre::Moba | GameGenre::Shooter | GameGenre::Fighting | GameGenre::ActionRpg
    ) && status.banner()
        && matches!(
            phrase,
            "choose your champion"
                | "declare your champion"
                | "pick your champion"
                | "ban a champion"
                | "choose your hero"
                | "select your hero"
                | "choose your agent"
                | "select your agent"
                | "choose your character"
                | "select your character"
                | "select your loadout"
                | "choose your loadout"
        )
    {
        let countdown = lines.iter().any(|other| {
            support_position(other)
                && status.near(other, 150, 180)
                && other.text.len() <= 2
                && other
                    .text
                    .parse::<u8>()
                    .is_ok_and(|seconds| (1..=99).contains(&seconds))
        });
        let control = lines.iter().any(|other| {
            support_position(other)
                && status.near(other, 280, 650)
                && matches!(
                    other.text.as_str(),
                    "lock in" | "ban" | "confirm" | "confirm selection" | "confirm loadout"
                )
        });
        return (countdown && control).then_some(Situation::Selection);
    }
    None
}

// A compact shooter queue can put a small status below a prominent elapsed clock.
// Keep the actual colon, scale contrast and shared top-center alignment as evidence.
fn centered_search_clock(genre: GameGenre, status: &HudLine, lines: &[HudLine]) -> bool {
    genre == GameGenre::Shooter
        && status.text == "searching"
        && (430..=570).contains(&status.center_x())
        && (30..=180).contains(&status.center_y())
        && (10..=36).contains(&status.line_height)
        && (40..=180).contains(&(status.right - status.left))
        && lines.iter().any(|clock| {
            clock.queue_clock
                && (clock
                    .text
                    .split_whitespace()
                    .all(|word| word.bytes().all(|byte| byte.is_ascii_digit()))
                    || clock.text.strip_prefix("x ").is_some_and(|tail| {
                        tail.split_whitespace().count() == 2 && normalized_clock_tail(tail)
                    }))
                && clock.line_height >= status.line_height * 2
                && clock.line_height <= 100
                && (30..=180).contains(&(clock.right - clock.left))
                && clock.bottom <= status.top
                && status.top - clock.bottom <= 40
                && (clock.center_x() - status.center_x()).abs() <= 40
        })
}

pub(super) fn canonical_label(phrase: &str) -> &str {
    // Recognition can omit spaces while preserving every status character.
    // Restore only exact status spellings, then require their usual evidence.
    for label in [
        "finding match",
        "finding a match",
        "finding match x",
        "finding a match x",
        "searching for match",
        "searching for a match",
        "in queue",
        "match found",
        "game found",
        "ready check",
        "waiting for players",
    ] {
        if phrase
            .bytes()
            .filter(|byte| *byte != b' ')
            .eq(label.bytes().filter(|byte| *byte != b' '))
        {
            return label;
        }
    }
    match phrase {
        "buscando partida"
        | "buscando una partida"
        | "recherche de partie"
        | "recherche d une partie"
        | "suche nach spiel"
        | "procurando partida"
        | "ricerca partita" => "finding match",
        "en cola" | "dans la file" | "in warteschlange" | "na fila" | "in coda" => "in queue",
        "esperando jugadores"
        | "en attente de joueurs"
        | "warte auf spieler"
        | "aguardando jogadores"
        | "in attesa di giocatori" => "waiting for players",
        "partida encontrada" | "partie trouvee" | "spiel gefunden" | "partita trovata" => {
            "match found"
        }
        "cancelar" | "annuler" | "abbrechen" | "annulla" => "cancel",
        "aceptar" | "aceitar" | "accepter" | "annehmen" | "accetta" => "accept",
        "rechazar" | "recusar" | "refuser" | "ablehnen" | "rifiuta" => "decline",
        "elige tu campeon"
        | "choisissez votre champion"
        | "wahle deinen champion"
        | "escolha seu campeao"
        | "scegli il tuo campione" => "choose your champion",
        "confirmar" | "confirmer" | "bestatigen" | "conferma" => "confirm",
        _ => phrase,
    }
}

fn status_position(line: &HudLine) -> bool {
    !line.in_chat()
        && (14..=160).contains(&line.line_height)
        && (20..=980).contains(&line.center_y())
        && line.right - line.left >= 50
        && line.text.split_whitespace().count() <= 9
}

fn support_position(line: &HudLine) -> bool {
    !line.in_chat() && (10..=160).contains(&line.line_height)
}

fn queue_control(phrase: &str) -> bool {
    matches!(
        phrase,
        "cancel"
            | "cancel search"
            | "cancel matchmaking"
            | "leave queue"
            | "stop search"
            | "stop matchmaking"
    )
}

fn queue_timer(line: &HudLine) -> bool {
    if line.queue_clock
        && line
            .text
            .split_whitespace()
            .all(|word| word.bytes().all(|byte| byte.is_ascii_digit()))
    {
        return true;
    }
    let phrase = line.text.as_str();
    [
        "estimated ",
        "estimated time ",
        "estimated wait ",
        "elapsed ",
        "time in queue ",
        "queue time ",
    ]
    .iter()
    .any(|prefix| {
        phrase.strip_prefix(prefix).is_some_and(|tail| {
            !tail.is_empty()
                && tail.len() <= 30
                && tail.bytes().any(|byte| byte.is_ascii_digit())
                && tail.split_whitespace().all(|word| {
                    word.bytes().all(|byte| byte.is_ascii_digit())
                        || matches!(
                            word,
                            "s" | "m" | "h" | "sec" | "min" | "seconds" | "minutes" | "eta"
                        )
                })
        })
    })
}

// A client panel can place one small icon beside its colon-form clock.
// Keep this exception below an explicit top-right matchmaking status.
fn client_icon_clock(genre: GameGenre, status: &HudLine, line: &HudLine) -> bool {
    if genre != GameGenre::Moba
        || !line.queue_clock
        || status.center_x() < 750
        || !(30..=250).contains(&status.center_y())
        || line.top < status.bottom
        || line.bottom > 300
        || line.line_height < status.line_height
        || !status.near(line, 120, 140)
    {
        return false;
    }
    let mut words = line.text.split_whitespace();
    let (Some(icon), Some(_), Some(_), None) =
        (words.next(), words.next(), words.next(), words.next())
    else {
        return false;
    };
    icon.len() == 1 && icon.as_bytes()[0].is_ascii_alphabetic() && normalized_clock_tail(&line.text)
}

fn queue_summary(genre: GameGenre, status: &HudLine, line: &HudLine, lines: &[HudLine]) -> bool {
    // Dota's queue timer shares a line with its selected mode and region. The
    // lower-right placement prevents a profile status from borrowing that timer.
    genre == GameGenre::Moba
        && status.center_x() >= 650
        && status.center_y() >= 850
        && line.left >= 500
        && line.center_y() >= 800
        && status.near(line, 220, 120)
        && ["normal match ", "ranked match ", "bot match "]
            .iter()
            .any(|prefix| line.text.starts_with(prefix))
        && (line.queue_clock
            || normalized_clock_tail(&line.text)
            || lines.iter().any(|clock| {
                support_position(clock)
                    && clock.text.split_whitespace().count() == 2
                    && normalized_clock_tail(&clock.text)
                    && line
                        .joined(clock)
                        .is_some_and(|joined| normalized_clock_tail(&joined.text))
            }))
}

// OCR can read a close icon as 3. Keep this single-token exception tied to an
// explicit lower-right finding-match status and a separate mode summary clock.
fn lower_right_match_icon(genre: GameGenre, status: &HudLine, lines: &[HudLine]) -> bool {
    status
        .text
        .strip_suffix(" 3")
        .is_some_and(|phrase| matches!(phrase, "finding match" | "finding a match"))
        && lines.iter().any(|summary| {
            support_position(summary)
                && summary.queue_clock
                && normalized_clock_tail(&summary.text)
                && summary.bottom <= status.top
                && queue_summary(genre, status, summary, lines)
        })
}

fn normalized_clock_tail(text: &str) -> bool {
    let mut words = text.split_whitespace().rev();
    let (Some(seconds), Some(minutes)) = (words.next(), words.next()) else {
        return false;
    };
    seconds.len() == 2
        && seconds.bytes().all(|byte| byte.is_ascii_digit())
        && seconds.parse::<u8>().is_ok_and(|value| value < 60)
        && (1..=4).contains(&minutes.len())
        && minutes.bytes().all(|byte| byte.is_ascii_digit())
}

pub(super) fn has_clock(text: &str) -> bool {
    text.split_whitespace().any(|token| {
        let token = token.trim_matches(|character: char| {
            !(character.is_ascii_digit() || matches!(character, ':' | '.'))
        });
        let parts: Vec<_> = token.split(':').collect();
        if !(2..=3).contains(&parts.len()) {
            return false;
        }
        parts.iter().enumerate().all(|(index, part)| {
            let digits = if index + 1 == parts.len() {
                if let Some((whole, fraction)) = part.split_once('.') {
                    if !(1..=3).contains(&fraction.len())
                        || !fraction.bytes().all(|byte| byte.is_ascii_digit())
                    {
                        return false;
                    }
                    whole
                } else {
                    part
                }
            } else {
                part
            };
            let max_len = if index == 0 { 4 } else { 2 };
            !digits.is_empty()
                && digits.len() <= max_len
                && digits.bytes().all(|byte| byte.is_ascii_digit())
                && (index == 0 || digits.len() == 2 && digits.parse::<u8>().is_ok_and(|n| n < 60))
        })
    })
}

#[cfg(test)]
mod tests {
    use super::{GameGenre, HudLine};

    fn waiting(lines: &[HudLine]) -> bool {
        super::phase(GameGenre::Moba, lines).is_some()
    }

    fn line(text: &str, bounds: [i32; 4]) -> HudLine {
        HudLine::new(text, bounds).unwrap()
    }

    #[test]
    fn missing_spaces_preserve_exact_status_letters_and_corroboration() {
        for status in ["FINDINGMATCHX", "FINDING MATCHX", "F I N D I N G MATCH X"] {
            let make = || line(status, [790, 915, 970, 950]);
            assert!(!waiting(&[make()]));
            assert!(waiting(&[
                make(),
                line(
                    "NORMAL MATCH / ALL PICK / EUROPE WEST 3:29",
                    [700, 875, 970, 905],
                )
            ]));
        }
        for status in [
            "FINDMATCH",
            "FINDINGMACH",
            "NOTFINDINGMATCH",
            "FINDINGMATCHNOW",
        ] {
            assert!(!waiting(&[
                line(status, [790, 915, 970, 950]),
                line(
                    "NORMAL MATCH / ALL PICK / EUROPE WEST 3:29",
                    [700, 875, 970, 905]
                ),
            ]));
        }
    }

    #[test]
    fn queue_labels_require_nearby_status_evidence() {
        for label in [
            "FINDING MATCH",
            "Searching for a match...",
            "IN QUEUE",
            "MATCHMAKING",
        ] {
            let make = || line(label, [720, 120, 950, 156]);
            assert!(!waiting(&[make()]));
            assert!(waiting(&[make(), line("0:49", [795, 180, 885, 212])]));
            assert!(waiting(&[make(), line("CANCEL", [760, 240, 910, 272])]));
            assert!(!waiting(&[make(), line("0:49", [320, 750, 400, 782])]));
        }
    }

    #[test]
    fn compact_shooter_searching_requires_its_own_prominent_clock() {
        use crate::{game::TextRegion, game_text::HudText, profile::Situation};

        let viewport = TextRegion::QueueCenter.viewport();
        let make = || {
            vec![
                line("05:25", [440, 90, 560, 270])
                    .in_viewport(viewport)
                    .unwrap(),
                line("SEARCHING...", [450, 335, 550, 400])
                    .in_viewport(viewport)
                    .unwrap(),
            ]
        };
        assert_eq!(
            super::super::classify_region(GameGenre::Shooter, make(), viewport),
            HudText::Scene(Situation::Waiting),
        );
        assert_eq!(
            super::super::classify(GameGenre::Shooter, make()),
            HudText::Scene(Situation::Waiting),
        );
        for genre in [GameGenre::Moba, GameGenre::Auto, GameGenre::Racing] {
            assert!(super::phase(genre, &make()).is_none());
        }
        for clock in ["05 25", "5:9", "05:70", "13/11", "Estimated 05:25"] {
            assert!(
                super::phase(
                    GameGenre::Shooter,
                    &[
                        line(clock, [470, 20, 530, 60]),
                        line("Searching", [475, 73, 525, 88]),
                    ],
                )
                .is_none(),
                "{clock}",
            );
        }
    }

    #[test]
    fn compact_searching_cannot_borrow_an_unrelated_timer_or_menu_label() {
        let status = || line("Searching", [475, 73, 525, 88]);
        assert!(super::phase(GameGenre::Shooter, &[status()]).is_none());
        for bounds in [
            [470, 40, 530, 60],
            [620, 20, 680, 60],
            [470, 110, 530, 150],
            [470, 0, 530, 30],
        ] {
            assert!(
                super::phase(GameGenre::Shooter, &[line("05:25", bounds), status()]).is_none(),
                "{bounds:?}",
            );
        }
        for label in [
            "Search",
            "Start search",
            "Searching files",
            "Searching for treasure",
        ] {
            assert!(
                super::phase(
                    GameGenre::Shooter,
                    &[
                        line("05:25", [470, 20, 530, 60]),
                        line(label, [475, 73, 525, 88]),
                    ],
                )
                .is_none(),
                "{label}",
            );
        }
        for (clock, status) in [
            ([30, 720, 90, 760], [35, 773, 85, 788]),
            ([470, 420, 530, 460], [475, 473, 525, 488]),
            ([700, 20, 760, 60], [705, 73, 755, 88]),
        ] {
            assert!(
                super::phase(
                    GameGenre::Shooter,
                    &[line("05:25", clock), line("Searching", status)],
                )
                .is_none(),
            );
        }
    }

    #[test]
    fn recorded_shooter_close_icon_clock_keeps_its_original_viewport() {
        use crate::{game::TextRegion, game_text::HudText, profile::Situation};

        let labels = || {
            vec![
                line("x 05:25", [450, 18, 525, 62]),
                line("SEARCHING...", [471, 69, 524, 84]),
            ]
        };
        assert_eq!(
            super::super::classify_region(
                GameGenre::Shooter,
                labels(),
                TextRegion::QueueCenter.viewport(),
            ),
            HudText::Scene(Situation::Waiting),
        );
        for genre in [GameGenre::Moba, GameGenre::Auto, GameGenre::Racing] {
            assert!(super::phase(genre, &labels()).is_none());
        }
    }

    #[test]
    fn shooter_close_icon_cannot_replace_clock_or_layout_evidence() {
        let status = || line("Searching", [471, 69, 524, 84]);
        for clock in [
            "x 05 25",
            "x 5:9",
            "x 05:70",
            "x 05:25 remaining",
            "x x 05:25",
            "a 05:25",
            "3 05:25 x",
            "xx 05:25",
            "x 13/11",
            "x 1:05:25",
            "Estimated x 05:25",
        ] {
            assert!(
                super::phase(
                    GameGenre::Shooter,
                    &[line(clock, [450, 18, 525, 62]), status()],
                )
                .is_none(),
                "{clock}",
            );
        }
        for bounds in [
            [450, 42, 525, 62],
            [600, 18, 675, 62],
            [450, 90, 525, 134],
            [450, 0, 525, 28],
        ] {
            assert!(
                super::phase(GameGenre::Shooter, &[line("x 05:25", bounds), status()]).is_none(),
                "{bounds:?}",
            );
        }
        for label in [
            "Search",
            "Start search",
            "Searching files",
            "Searching for treasure",
        ] {
            assert!(
                super::phase(
                    GameGenre::Shooter,
                    &[
                        line("x 05:25", [450, 18, 525, 62]),
                        line(label, [471, 69, 524, 84]),
                    ],
                )
                .is_none(),
                "{label}",
            );
        }
    }

    #[test]
    fn explicit_waiting_banner_is_a_readable_match_status() {
        for label in ["WAITING FOR PLAYERS", "MATCHMAKING IN PROGRESS"] {
            assert!(waiting(&[line(label, [280, 220, 720, 275])]));
            assert!(!waiting(&[line(label, [280, 220, 720, 244])]));
        }
    }

    #[test]
    fn match_found_requires_ready_check_controls() {
        let make = || line("MATCH FOUND", [330, 240, 670, 300]);
        assert!(!waiting(&[make()]));
        assert!(!waiting(&[make(), line("ACCEPT", [330, 550, 470, 595])]));
        assert!(waiting(&[
            make(),
            line("ACCEPT", [330, 550, 470, 595]),
            line("DECLINE", [530, 550, 670, 595]),
        ]));
        assert_eq!(
            super::phase(
                GameGenre::Moba,
                &[
                    make(),
                    line("ACCEPT", [330, 550, 470, 595]),
                    line("12", [470, 360, 530, 405]),
                ]
            ),
            Some(super::Situation::ReadyCheck)
        );
    }

    #[test]
    fn menu_buttons_chat_and_prose_do_not_claim_a_queue() {
        for label in ["PLAY", "FIND MATCH", "QUEUE", "LOBBY", "READY", "NOT READY"] {
            assert!(!waiting(&[
                line(label, [330, 720, 670, 780]),
                line("0:49", [460, 680, 540, 712]),
                line("CANCEL", [380, 820, 620, 860]),
            ]));
        }
        assert!(!waiting(&[
            line("finding match", [12, 700, 270, 734]),
            line("0:49", [120, 750, 200, 780]),
            line("cancel", [20, 810, 200, 840]),
        ]));
        assert!(!waiting(&[
            line(
                "we are waiting for players to join us",
                [250, 220, 750, 275]
            ),
            line("0:49", [450, 300, 550, 345]),
        ]));
    }

    #[test]
    fn estimated_queue_time_is_not_arbitrary_help_text() {
        let status = || line("FINDING MATCH", [690, 100, 970, 140]);
        assert!(waiting(&[
            status(),
            line("Estimated: 1:25", [710, 165, 950, 195]),
        ]));
        assert!(!waiting(&[
            status(),
            line("Estimated wait depends on your rank", [590, 165, 980, 195]),
        ]));
    }

    #[test]
    fn split_queue_labels_still_need_their_own_control() {
        let make = || {
            [
                line("FINDING", [715, 100, 825, 136]),
                line("MATCH", [835, 100, 945, 136]),
            ]
        };
        assert!(!waiting(&make()));
        let mut labels = make().into_iter().collect::<Vec<_>>();
        labels.push(line("CANCEL", [760, 200, 910, 236]));
        assert!(waiting(&labels));
        assert_eq!(
            super::phase(GameGenre::Moba, &labels),
            Some(super::Situation::Waiting)
        );
        assert!(!waiting(&[
            line("FINDING", [200, 100, 320, 136]),
            line("MATCH", [715, 100, 835, 136]),
            line("CANCEL", [715, 200, 835, 236]),
        ]));
    }

    #[test]
    fn dota_queue_summary_is_local_to_the_active_search() {
        let labels = || {
            [
                line("FINDING MATCH X", [792, 941, 961, 966]),
                line(
                    "NORMAL MATCH / ALL PICK / EUROPE WEST 73:29",
                    [696, 912, 963, 931],
                ),
            ]
        };
        assert!(waiting(&labels()));
        assert!(super::phase(GameGenre::Shooter, &labels()).is_none());
        assert!(!waiting(&[
            line("FINDING A MATCH", [110, 120, 310, 150]),
            line(
                "NORMAL MATCH / ALL PICK / EUROPE WEST 73:29",
                [696, 912, 963, 931]
            ),
        ]));
        assert!(waiting(&[
            line("FINDING MATCH", [737, 939, 936, 972]),
            line("BOT MATCH / ALL PICK / REGIONS 0 02", [721, 904, 986, 923]),
        ]));
        assert!(!waiting(&[
            line("FINDING MATCH", [737, 939, 936, 972]),
            line("BOT MATCH / ALL PICK / REGIONS 3", [721, 904, 986, 923]),
        ]));
        assert!(waiting(&[
            line("FINDING MATCH", [738, 942, 936, 971]),
            line("BOT MATCH / ALL PICK / REGIONS", [721, 904, 926, 923]),
            line("0 02", [959, 904, 986, 918]),
        ]));
        assert!(!waiting(&[
            line("FINDING MATCH", [738, 942, 936, 971]),
            line("BOT MATCH / ALL PICK / REGIONS", [721, 904, 926, 923]),
            line("0 02", [500, 904, 570, 918]),
        ]));
    }

    #[test]
    fn recorded_dota_close_icon_requires_its_mode_summary_clock() {
        use crate::{game::TextRegion, game_text::HudText, profile::Situation};

        let labels = || {
            vec![
                line("FINDING MATCH 3", [792, 933, 983, 973]),
                line(
                    "NORMAL MATCH ALL PICK / EUROPE WEST EUROPE EAST 91:02",
                    [696, 912, 963, 929],
                ),
            ]
        };
        assert_eq!(
            super::super::classify_region(
                GameGenre::Moba,
                labels(),
                TextRegion::QueueBottom.viewport(),
            ),
            HudText::Scene(Situation::Waiting),
        );
        for genre in [GameGenre::Shooter, GameGenre::Auto, GameGenre::Racing] {
            assert!(super::phase(genre, &labels()).is_none());
        }
    }

    #[test]
    fn dota_close_icon_ambiguity_cannot_strip_arbitrary_tokens_or_borrow_evidence() {
        let summary_text = "NORMAL MATCH ALL PICK / EUROPE WEST EUROPE EAST 91:02";
        let summary = || line(summary_text, [696, 912, 963, 929]);
        let status = || line("FINDING MATCH 3", [792, 933, 983, 973]);
        assert!(!waiting(&[status()]));
        for label in [
            "FINDING MATCH 4",
            "FINDING MATCH 33",
            "FINDING MATCH 3 3",
            "FINDING MATCH PLAYER 3",
            "FIND MATCH 3",
            "SEARCHING 3",
            "SEARCHING FOR MATCH 3",
            "IN QUEUE 3",
            "WAITING FOR PLAYERS 3",
            "PROFILE FINDING MATCH 3",
        ] {
            assert!(
                !waiting(&[line(label, [792, 933, 983, 973]), summary()]),
                "{label}"
            );
        }
        for text in [
            "NORMAL MATCH ALL PICK / EUROPE WEST EUROPE EAST 91 02",
            "NORMAL MATCH ALL PICK / EUROPE WEST EUROPE EAST 91:72",
            "NORMAL MATCH ALL PICK / EUROPE WEST EUROPE EAST 91:02 FRIENDS",
            "ALL PICK / EUROPE WEST EUROPE EAST 91:02",
            "PROFILE 91:02",
            "91:02",
            "CANCEL",
        ] {
            assert!(
                !waiting(&[status(), line(text, [696, 912, 963, 929])]),
                "{text}"
            );
        }
        for bounds in [
            [150, 400, 450, 420],
            [696, 974, 963, 991],
            [696, 920, 963, 929],
        ] {
            assert!(
                !waiting(&[status(), line(summary_text, bounds)]),
                "{bounds:?}"
            );
        }
        for bounds in [[792, 133, 983, 173], [350, 933, 541, 973]] {
            assert!(
                !waiting(&[line("FINDING MATCH 3", bounds), summary()]),
                "{bounds:?}"
            );
        }
    }

    #[test]
    fn champion_selection_requires_countdown_and_lock_control() {
        let status = || line("DECLARE YOUR CHAMPION", [280, 100, 720, 150]);
        assert!(!waiting(&[status()]));
        assert!(!waiting(&[status(), line("LOCK IN", [400, 680, 600, 730])]));
        let labels = [
            status(),
            line("15", [470, 180, 530, 220]),
            line("LOCK IN", [400, 680, 600, 730]),
        ];
        assert!(waiting(&labels));
        assert!(super::phase(GameGenre::Auto, &labels).is_none());
        assert_eq!(
            super::phase(GameGenre::Moba, &labels),
            Some(super::Situation::Selection)
        );
    }

    #[test]
    fn confirmed_queue_is_not_a_paused_scene() {
        use super::super::{HudText, Situation, classify};
        assert_eq!(
            classify(
                GameGenre::Moba,
                [
                    line("FINDING MATCH", [720, 100, 950, 140]),
                    line("0:49", [780, 165, 890, 200]),
                    line("PAUSED", [300, 400, 700, 470]),
                    line("LOW HEALTH", [300, 600, 700, 650]),
                ]
            ),
            HudText::Scene(Situation::Waiting)
        );
        assert_eq!(
            classify(GameGenre::Moba, [line("PAUSED", [300, 400, 700, 470]),]),
            HudText::Scene(Situation::Menu)
        );
    }

    #[test]
    fn localized_queue_labels_keep_the_same_clock_and_control_requirements() {
        for label in [
            "Buscando partida",
            "Recherche de partie",
            "Suche nach Spiel",
            "Procurando partida",
            "Ricerca partita",
        ] {
            let status = || line(label, [720, 120, 950, 156]);
            assert!(super::phase(GameGenre::Moba, &[status()]).is_none());
            assert_eq!(
                super::phase(
                    GameGenre::Moba,
                    &[status(), line("0:49", [795, 180, 885, 212])]
                ),
                Some(super::Situation::Waiting)
            );
        }
        for (title, accept, decline) in [
            ("Partida encontrada", "Aceptar", "Rechazar"),
            ("Partie trouvée", "Accepter", "Refuser"),
            ("Spiel gefunden", "Annehmen", "Ablehnen"),
            ("Partida encontrada", "Aceitar", "Recusar"),
            ("Partita trovata", "Accetta", "Rifiuta"),
        ] {
            assert_eq!(
                super::phase(
                    GameGenre::Moba,
                    &[
                        line(title, [330, 240, 670, 300]),
                        line(accept, [330, 550, 470, 595]),
                        line(decline, [530, 550, 670, 595]),
                    ]
                ),
                Some(super::Situation::ReadyCheck)
            );
        }
        assert!(
            super::phase(
                GameGenre::Moba,
                &[
                    line("Buscando partida", [10, 710, 200, 750]),
                    line("Cancelar", [10, 760, 200, 800]),
                ]
            )
            .is_none()
        );
    }

    #[test]
    fn cropped_regions_keep_original_screen_positions() {
        let small_caption = line("WAITING FOR PLAYERS", [200, 300, 800, 370])
            .in_viewport([500, 780, 1000, 1000])
            .unwrap();
        assert_eq!(
            [
                small_caption.left,
                small_caption.top,
                small_caption.right,
                small_caption.bottom
            ],
            [600, 846, 900, 861]
        );
        assert!(!small_caption.banner());
        assert!(!waiting(&[small_caption]));
        let full = line("WAITING FOR PLAYERS", [200, 300, 800, 370])
            .in_viewport([0, 0, 1000, 1000])
            .unwrap();
        assert!(waiting(&[full]));
    }

    #[test]
    fn queue_clocks_reject_scores_and_malformed_numbers() {
        for label in ["0:49", "1402:54", "01:20:45", "Elapsed: 2:03"] {
            assert!(super::has_clock(label), "{label}");
        }
        for label in ["0 49", "3/5", "5:9", "01:70", "02:15.help", "12:xx"] {
            assert!(!super::has_clock(label), "{label}");
        }
    }

    #[test]
    fn compact_client_status_still_requires_an_actual_queue_clock() {
        let status = || line("FINDING MATCH", [815, 115, 950, 134]);
        assert!(!waiting(&[status()]));
        assert!(waiting(&[status(), line("0:49", [850, 140, 920, 154])]));
        assert!(!waiting(&[status(), line("49", [850, 140, 920, 154])]));
        assert!(waiting(&[line(
            "Finding Match - 0:49",
            [700, 120, 950, 150]
        )]));
        assert!(!waiting(&[line("Find Match - 0:49", [700, 120, 950, 150])]));
        assert!(!waiting(&[line(
            "Finding Match 0 49",
            [700, 120, 950, 150]
        )]));
    }

    #[test]
    fn legacy_client_icon_clock_requires_a_separate_real_clock_and_queue_status() {
        use super::super::{HudText, Situation, classify_region};
        let status = || line("FINDING MATCH", [830, 119, 910, 140]);
        let clock = || line("C 0:04", [834, 159, 916, 201]);
        assert_eq!(
            classify_region(
                GameGenre::Moba,
                vec![status(), clock()],
                [500, 0, 1000, 220]
            ),
            HudText::Scene(Situation::Waiting)
        );
        assert!(!waiting(&[clock()]));
        assert!(!waiting(&[status()]));
        assert_eq!(super::phase(GameGenre::Shooter, &[status(), clock()]), None);
        assert!(!waiting(&[
            line("FIND MATCH", [830, 119, 910, 140]),
            clock(),
        ]));
        for text in [
            "C 0 04",
            "C0:04",
            "CC 0:04",
            "At 0:04",
            "Scene C 0:04",
            "C 0:99",
            "C 0:04 extra",
            "C 0:04 12:30",
            "C 0:04 9",
            "C 0/04",
        ] {
            assert!(
                !waiting(&[status(), line(text, [834, 159, 916, 201])]),
                "{text}"
            );
        }
    }

    #[test]
    fn icon_clock_cannot_borrow_status_from_another_screen_region() {
        let status = || line("FINDING MATCH", [830, 119, 910, 140]);
        for bounds in [
            [834, 40, 916, 82],
            [834, 600, 916, 642],
            [20, 800, 100, 842],
            [300, 159, 382, 201],
        ] {
            assert!(!waiting(&[status(), line("C 0:04", bounds)]));
        }
        assert!(!waiting(&[
            line("FINDING MATCH", [330, 119, 410, 140]),
            line("C 0:04", [334, 159, 416, 201]),
        ]));
    }

    #[test]
    fn focused_ocr_does_not_promote_an_unrelated_gameplay_caption() {
        use super::super::{HudText, Situation, classify_region};
        let make = || vec![line("LOW HEALTH", [300, 600, 700, 650])];
        assert_eq!(
            classify_region(GameGenre::Moba, make(), [0, 0, 1000, 1000]),
            HudText::Scene(Situation::LowHealth)
        );
        assert_eq!(
            classify_region(GameGenre::Moba, make(), [500, 780, 1000, 1000]),
            HudText::Unknown
        );
    }
}
