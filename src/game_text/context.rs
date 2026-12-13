//! Bardwidth 0.20.0 | Read small interface details inside one fresh capture.

use super::{
    Engine, GameGenre, HudLine, HudText, Situation, classify, planning, recognize_hud_lines_until,
};
use image::{RgbImage, imageops};
use std::time::Instant;

const FULL: [u16; 4] = [0, 0, 1000, 1000];

pub(super) struct Reading {
    pub(super) text: HudText,
    #[cfg(test)]
    pub(super) lines: Vec<HudLine>,
    #[cfg(test)]
    pub(super) passes: Vec<serde_json::Value>,
}

/// Refined controls and their supporting interface always share a capture time.
pub(super) fn read(
    engine: &Engine,
    genre: GameGenre,
    captured: &RgbImage,
    deadline: Option<Instant>,
) -> Option<Reading> {
    let fresh = || deadline.is_none_or(|limit| Instant::now() < limit);
    if captured.width() == 0 || captured.height() < 2 || !fresh() {
        return None;
    }
    let (left, top, width, height) = crate::auto_cues::viewport(captured);
    let source = imageops::crop_imm(captured, left, top, width, height).to_image();
    let [max_width, max_height] = crate::game::text_sample_size(width, height);
    let scale = (f64::from(max_width) / f64::from(width))
        .min(f64::from(max_height) / f64::from(height))
        .min(1.0);
    let primary = imageops::resize(
        &source,
        (f64::from(width) * scale).round().max(1.0) as u32,
        (f64::from(height) * scale).round().max(1.0) as u32,
        imageops::FilterType::Triangle,
    );
    #[cfg(test)]
    let started = Instant::now();
    let mut lines = recognize_hud_lines_until(engine, genre, &primary, FULL, deadline)?;
    #[cfg(test)]
    let mut passes = vec![record_pass(FULL, &primary, &lines, started)];
    let mut planning_veto = false;
    let mut text = classify_capture(genre, &lines, &mut planning_veto);

    if text == HudText::Unknown
        && source.width() >= primary.width().saturating_mul(3) / 2
        && source.height() >= primary.height().saturating_mul(3) / 2
        && let Some(viewports) = detail_regions(&lines)
    {
        // At most two bounded passes refine one coherent interface band.
        // A compact control is cheaper to resolve than the entire hand beside it.
        for viewport in viewports {
            if !fresh() {
                return None;
            }
            let detail = sample_region(&source, viewport)?;
            #[cfg(test)]
            let started = Instant::now();
            let refined = recognize_hud_lines_until(engine, genre, &detail, viewport, deadline)?;
            #[cfg(test)]
            passes.push(record_pass(viewport, &detail, &refined, started));
            planning_veto |= planning::other_turn(&refined);
            replace_region(&mut lines, viewport, refined);
            text = classify_capture(genre, &lines, &mut planning_veto);
            if text != HudText::Unknown {
                break;
            }
        }
    }
    if !fresh() {
        return None;
    }
    Some(Reading {
        text,
        #[cfg(test)]
        lines,
        #[cfg(test)]
        passes,
    })
}

fn classify_capture(genre: GameGenre, lines: &[HudLine], planning_veto: &mut bool) -> HudText {
    // A later spelling change cannot undo a phase already read in this capture.
    *planning_veto |= planning::other_turn(lines);
    match classify(genre, lines.iter().cloned()) {
        HudText::Scene(Situation::Planning) if *planning_veto => HudText::Unknown,
        text => text,
    }
}

fn detail_regions(lines: &[HudLine]) -> Option<[[u16; 4]; 2]> {
    let mut bands = [0_u32; 2];
    for line in lines {
        let letters = line
            .text
            .chars()
            .filter(|character| character.is_alphabetic())
            .count();
        if line.in_chat()
            || !(3..=70).contains(&letters)
            || !(12..=65).contains(&line.line_height)
            || line.text.split_whitespace().count() > 10
        {
            continue;
        }
        bands[usize::from(line.center_y() >= 500)] += 1;
    }
    if bands[0].max(bands[1]) < 3 {
        return None;
    }
    let (top, bottom) = if bands[1] > bands[0] {
        (500, 1000)
    } else {
        (0, 500)
    };
    let quadrants = [[0, top, 500, bottom], [500, top, 1000, bottom]];
    let turn_fragment = lines.iter().find(|line| {
        matches!(line.text.as_str(), "end" | "turn")
            && !line.in_chat()
            && (16..=65).contains(&line.line_height)
            && (12..=180).contains(&(line.right - line.left))
            && (i32::from(top)..i32::from(bottom)).contains(&line.center_y())
    });
    if let Some(control) = turn_fragment {
        let left = (control.center_x() - 125).clamp(0, 750) as u16;
        let upper =
            (control.center_y() - 150).clamp(i32::from(top), i32::from(bottom) - 300) as u16;
        let opposite = usize::from(control.center_x() < 500);
        return Some([[left, upper, left + 250, upper + 300], quadrants[opposite]]);
    }
    Some(quadrants)
}

fn sample_region(source: &RgbImage, viewport: [u16; 4]) -> Option<RgbImage> {
    let [left, top, right, bottom] = viewport;
    let x = source.width() * u32::from(left) / 1000;
    let y = source.height() * u32::from(top) / 1000;
    let right = source.width() * u32::from(right) / 1000;
    let bottom = source.height() * u32::from(bottom) / 1000;
    let width = right.checked_sub(x)?;
    let height = bottom.checked_sub(y)?;
    if width == 0 || height < 2 || u64::from(width) * u64::from(height) > 640 * 360 {
        return None;
    }
    Some(imageops::crop_imm(source, x, y, width, height).to_image())
}

fn replace_region(lines: &mut Vec<HudLine>, viewport: [u16; 4], mut refined: Vec<HudLine>) {
    let [left, top, right, bottom] = viewport.map(i32::from);
    let contained = |line: &HudLine| {
        line.left >= left && line.right <= right && line.top >= top && line.bottom <= bottom
    };
    let overlap = |line: &HudLine, other: &HudLine| {
        let line_left = line.left.max(left);
        let line_top = line.top.max(top);
        let line_right = line.right.min(right);
        let line_bottom = line.bottom.min(bottom);
        let horizontal = line_right.min(other.right) - line_left.max(other.left);
        let vertical = line_bottom.min(other.bottom) - line_top.max(other.top);
        horizontal > 0
            && vertical > 0
            && horizontal * 2 >= (line_right - line_left).min(other.right - other.left)
            && vertical * 2 >= line_bottom - line_top
            && vertical * 2 >= other.bottom - other.top
    };
    let shorter_phrase = |primary: &HudLine, detail: &HudLine| {
        primary
            .text
            .strip_prefix(&detail.text)
            .is_some_and(|remaining| remaining.starts_with(' '))
            || primary
                .text
                .strip_suffix(&detail.text)
                .is_some_and(|remaining| remaining.ends_with(' '))
    };
    // A crop cannot replace the missing continuation of a boundary-crossing line.
    // An exact shorter phrase also cannot erase a fully captured instruction.
    let protected: Vec<_> = lines
        .iter()
        .filter(|primary| {
            !contained(primary)
                || refined
                    .iter()
                    .any(|detail| overlap(primary, detail) && shorter_phrase(primary, detail))
        })
        .collect();
    // Similar row heights and substantial overlap keep nearby labels independent.
    refined.retain(|detail| !protected.iter().any(|primary| overlap(primary, detail)));
    // Missing text in a reread is not evidence that a readable control vanished.
    lines.retain(|line| !contained(line) || !refined.iter().any(|detail| overlap(line, detail)));
    lines.extend(refined);
}

#[cfg(test)]
fn record_pass(
    viewport: [u16; 4],
    frame: &RgbImage,
    lines: &[HudLine],
    started: Instant,
) -> serde_json::Value {
    serde_json::json!({
        "viewport": viewport,
        "input_size": [frame.width(), frame.height()],
        "inference_ms": started.elapsed().as_secs_f64() * 1000.0,
        "recognized": lines.iter().map(|line| serde_json::json!({
            "text": line.text,
            "bounds": [line.left, line.top, line.right, line.bottom],
        })).collect::<Vec<_>>(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str, bounds: [i32; 4]) -> HudLine {
        HudLine::new(text, bounds).unwrap()
    }

    #[test]
    fn isolated_labels_and_numeric_huds_do_not_request_more_ocr() {
        let lines = [
            line("a location name", [300, 30, 700, 70]),
            line("100", [10, 10, 80, 50]),
            line("2", [20, 600, 40, 650]),
            line("15", [800, 600, 850, 640]),
        ];
        assert_eq!(detail_regions(&lines), None);
    }

    #[test]
    fn small_interface_rows_select_one_coherent_band() {
        let mut lines = vec![
            line("equipment", [200, 50, 400, 90]),
            line("character", [200, 200, 400, 240]),
            line("inventory", [200, 350, 400, 390]),
        ];
        assert_eq!(
            detail_regions(&lines),
            Some([[0, 0, 500, 500], [500, 0, 1000, 500]])
        );
        lines.extend([
            line("end", [850, 800, 910, 840]),
            line("turn", [850, 850, 920, 890]),
            line("attack", [300, 850, 400, 890]),
            line("defend", [500, 850, 600, 890]),
        ]);
        assert_eq!(
            detail_regions(&lines),
            Some([[750, 670, 1000, 970], [0, 500, 500, 1000]])
        );
    }

    #[test]
    fn compact_control_refinement_follows_the_control_without_assuming_a_corner() {
        let lines = [
            line("end", [250, 50, 300, 85]),
            line("turn", [250, 90, 310, 125]),
            line("next unit", [450, 90, 580, 125]),
        ];
        assert_eq!(
            detail_regions(&lines),
            Some([[150, 0, 400, 300], [500, 0, 1000, 500]])
        );
    }

    #[test]
    fn detail_pixels_come_from_the_same_original_without_resizing() {
        let source = RgbImage::from_fn(1280, 720, |x, y| {
            image::Rgb([(x % 251) as u8, (y % 251) as u8, ((x + y) % 251) as u8])
        });
        let sample = sample_region(&source, [500, 500, 1000, 1000]).unwrap();
        assert_eq!(sample.dimensions(), (640, 360));
        assert_eq!(
            sample,
            imageops::crop_imm(&source, 640, 360, 640, 360).to_image()
        );
        assert!(sample_region(&source, FULL).is_none());
    }

    #[test]
    fn reread_replaces_old_spelling_instead_of_duplicating_a_control() {
        let mut lines = vec![
            line("inventory", [300, 100, 500, 140]),
            line("end", [890, 800, 930, 840]),
            line("urn", [895, 850, 930, 890]),
        ];
        replace_region(
            &mut lines,
            [500, 500, 1000, 1000],
            vec![
                line("end", [890, 800, 930, 840]),
                line("turn", [885, 850, 930, 890]),
            ],
        );
        assert_eq!(
            lines
                .iter()
                .map(|line| line.text.as_str())
                .collect::<Vec<_>>(),
            ["inventory", "end", "turn"]
        );
    }

    #[test]
    fn partial_tile_does_not_discard_a_label_crossing_its_boundary() {
        let mut lines = vec![
            line("card collection", [470, 100, 600, 140]),
            line("inventory", [150, 200, 300, 240]),
        ];
        replace_region(&mut lines, [0, 0, 500, 500], Vec::new());
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].text, "card collection");
        replace_region(&mut lines, [500, 0, 1000, 500], Vec::new());
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].text, "card collection");
    }

    #[test]
    fn a_cropped_instruction_cannot_become_a_shorter_reward_prompt() {
        let mut lines = vec![
            line("choose a card to discard", [350, 250, 650, 286]),
            line("iron shield", [270, 600, 370, 635]),
            line("healing potion", [480, 600, 600, 635]),
            line("skip", [400, 920, 450, 955]),
            line("control hints", [150, 50, 270, 80]),
            line("card targets", [700, 120, 820, 150]),
        ];
        assert_eq!(
            classify(GameGenre::TurnBased, lines.clone()),
            HudText::Unknown
        );
        assert_eq!(
            detail_regions(&lines),
            Some([[0, 0, 500, 500], [500, 0, 1000, 500]])
        );
        replace_region(
            &mut lines,
            [0, 0, 500, 500],
            vec![
                line("choose a card", [350, 250, 500, 286]),
                line("control hints", [150, 50, 270, 80]),
                line("armor", [120, 350, 190, 385]),
            ],
        );
        assert!(
            lines
                .iter()
                .any(|line| line.text == "choose a card to discard")
        );
        assert!(!lines.iter().any(|line| line.text == "choose a card"));
        assert!(lines.iter().any(|line| line.text == "armor"));
        assert_eq!(classify(GameGenre::TurnBased, lines), HudText::Unknown);
    }

    #[test]
    fn contained_instructions_keep_exact_word_prefixes_and_suffixes() {
        for instruction in ["choose a card to discard", "you may choose a card"] {
            let mut lines = vec![
                line(instruction, [300, 250, 650, 286]),
                line("iron shield", [270, 600, 370, 635]),
                line("healing potion", [480, 600, 600, 635]),
                line("skip", [400, 920, 450, 955]),
            ];
            assert_eq!(
                classify(GameGenre::TurnBased, lines.clone()),
                HudText::Unknown
            );
            replace_region(
                &mut lines,
                [0, 0, 1000, 500],
                vec![
                    line("choose a card", [350, 250, 550, 286]),
                    line("inventory", [700, 330, 850, 366]),
                ],
            );
            assert!(lines.iter().any(|line| line.text == instruction));
            assert!(!lines.iter().any(|line| line.text == "choose a card"));
            assert!(lines.iter().any(|line| line.text == "inventory"));
            assert_eq!(classify(GameGenre::TurnBased, lines), HudText::Unknown);
        }
    }

    #[test]
    fn genuine_spelling_corrections_and_partial_words_remain_replaceable() {
        for previous in ["choosc a card", "choose a cardboard"] {
            let mut lines = vec![
                line(previous, [350, 250, 550, 286]),
                line("iron shield", [270, 600, 370, 635]),
                line("healing potion", [480, 600, 600, 635]),
                line("skip", [400, 920, 450, 955]),
            ];
            replace_region(
                &mut lines,
                [0, 0, 1000, 500],
                vec![line("choose a card", [350, 250, 550, 286])],
            );
            assert!(!lines.iter().any(|line| line.text == previous));
            assert_eq!(
                classify(GameGenre::TurnBased, lines),
                HudText::Scene(Situation::Menu)
            );
        }
    }

    #[test]
    fn crossing_lines_do_not_suppress_independent_rows_or_adjacent_controls() {
        let mut lines = vec![
            line("complete horizontal label", [470, 100, 600, 140]),
            line("complete vertical label", [200, 470, 380, 530]),
        ];
        replace_region(
            &mut lines,
            [0, 0, 500, 500],
            vec![
                line("horizontal", [475, 103, 500, 138]),
                line("vertical", [200, 473, 380, 500]),
                line("neighbor below", [475, 150, 495, 185]),
                line("adjacent control", [350, 103, 450, 138]),
            ],
        );
        assert_eq!(
            lines
                .iter()
                .map(|line| line.text.as_str())
                .collect::<Vec<_>>(),
            [
                "complete horizontal label",
                "complete vertical label",
                "neighbor below",
                "adjacent control",
            ]
        );
    }

    #[test]
    fn a_partial_reread_only_replaces_the_primary_lines_it_actually_recognized() {
        let mut lines = vec![
            line("inventory", [150, 200, 300, 240]),
            line("enemv turn", [150, 300, 350, 340]),
        ];
        replace_region(
            &mut lines,
            [0, 0, 500, 500],
            vec![line("enemy turn", [152, 302, 348, 338])],
        );
        assert_eq!(
            lines
                .iter()
                .map(|line| line.text.as_str())
                .collect::<Vec<_>>(),
            ["inventory", "enemy turn"]
        );
    }

    fn tactical_controls() -> Vec<HudLine> {
        vec![
            line("end turn", [800, 820, 920, 860]),
            line("next unit", [610, 820, 740, 860]),
            line("undo move", [420, 820, 550, 860]),
        ]
    }

    #[test]
    fn opponent_phase_evidence_is_monotonic_within_one_capture() {
        for (status, replacements) in [
            (
                vec![line("enemy turn", [350, 180, 650, 225])],
                vec![line("unreadable status", [350, 180, 650, 225])],
            ),
            (
                vec![
                    line("opponent", [400, 180, 540, 215]),
                    line("turn", [430, 222, 510, 257]),
                ],
                vec![
                    line("status", [400, 180, 540, 215]),
                    line("phase", [430, 222, 510, 257]),
                ],
            ),
        ] {
            let mut lines = tactical_controls();
            lines.extend(status);
            let mut veto = false;
            assert_eq!(
                classify_capture(GameGenre::Strategy, &lines, &mut veto),
                HudText::Unknown
            );
            assert!(veto);
            replace_region(&mut lines, [0, 0, 1000, 500], replacements);
            assert_eq!(
                classify(GameGenre::Strategy, lines.clone()),
                HudText::Scene(Situation::Planning)
            );
            assert_eq!(
                classify_capture(GameGenre::Strategy, &lines, &mut veto),
                HudText::Unknown
            );
        }
        let mut next_capture_veto = false;
        assert_eq!(
            classify_capture(
                GameGenre::Strategy,
                &tactical_controls(),
                &mut next_capture_veto
            ),
            HudText::Scene(Situation::Planning)
        );
    }
}
