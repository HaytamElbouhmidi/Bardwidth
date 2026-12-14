//! Bardwidth 0.20.0 | Read small interface details inside one fresh capture.

#[cfg(test)]
use super::classify;
use super::{
    Engine, GameGenre, HudLine, HudText, Situation, classify_with_capture_veto, planning,
    recognize_hud_lines_until,
};
use image::{RgbImage, imageops};
use std::time::Instant;

const FULL: [u16; 4] = [0, 0, 1000, 1000];
const HAND: [u16; 4] = [110, 685, 890, 1000];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum DetailPlan {
    Pair([[u16; 4]; 2]),
    Hand,
}

impl DetailPlan {
    fn region(self, pass: usize, lines: &[HudLine], details: &[HudLine]) -> Option<[u16; 4]> {
        match self {
            Self::Pair(regions) => regions.get(pass).copied(),
            Self::Hand if pass == 0 => Some(HAND),
            Self::Hand if pass == 1 => {
                match planning::hand_counter_sides(lines.iter().chain(details)) {
                    [false, _] => Some([0, 680, 250, 1000]),
                    [true, false] => Some([750, 680, 1000, 1000]),
                    [true, true] => Some([0, 500, 500, 1000]),
                }
            }
            Self::Hand => None,
        }
    }
}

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
    let mut hand_details = Vec::new();
    let mut text = classify_capture_with_details(genre, &lines, &hand_details, &mut planning_veto);

    if text == HudText::Unknown
        && source.width() >= primary.width().saturating_mul(3) / 2
        && source.height() >= primary.height().saturating_mul(3) / 2
        && let Some(plan) = detail_regions(&lines)
    {
        if plan == DetailPlan::Hand {
            // A coarser reread must not erase a compact label already seen in this
            // capture. These labels corroborate the hand, never its turn control.
            retain_primary_hand_labels(&mut hand_details, &lines);
        }
        // At most two bounded passes refine one coherent interface band.
        // After the hand read, refine a missing counter or unresolved card labels.
        for pass in 0..2 {
            let Some(viewport) = plan.region(pass, &lines, &hand_details) else {
                break;
            };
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
            // Interior detail labels can resolve separate cards inside a merged
            // primary line. Cropped boundary fragments supply no new structure.
            retain_interior_details(&mut hand_details, &refined, viewport);
            replace_region(&mut lines, viewport, refined);
            text = classify_capture_with_details(genre, &lines, &hand_details, &mut planning_veto);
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

fn retain_primary_hand_labels(details: &mut Vec<HudLine>, lines: &[HudLine]) {
    retain_interior_details(
        details,
        lines.iter().filter(|line| {
            line.text
                .chars()
                .filter(|character| character.is_alphabetic())
                .count()
                >= 3
        }),
        HAND,
    );
}

fn retain_interior_details<'a>(
    details: &mut Vec<HudLine>,
    lines: impl IntoIterator<Item = &'a HudLine>,
    viewport: [u16; 4],
) {
    let [left, top, right, bottom] = viewport.map(i32::from);
    details.extend(
        lines
            .into_iter()
            .filter(|line| {
                line.left >= left + 4
                    && line.right <= right - 4
                    && line.top >= top + 3
                    && line.bottom <= bottom - 3
            })
            .cloned(),
    );
}

#[cfg(test)]
fn classify_capture(genre: GameGenre, lines: &[HudLine], planning_veto: &mut bool) -> HudText {
    classify_capture_with_details(genre, lines, &[], planning_veto)
}

fn classify_capture_with_details(
    genre: GameGenre,
    lines: &[HudLine],
    hand_details: &[HudLine],
    planning_veto: &mut bool,
) -> HudText {
    // A later spelling change cannot undo a phase already read in this capture.
    *planning_veto |= planning::other_turn(lines) || planning::other_turn(hand_details);
    match classify_with_capture_veto(genre, lines, hand_details, *planning_veto) {
        HudText::Scene(Situation::Planning) if *planning_veto => HudText::Unknown,
        text => text,
    }
}

fn detail_regions(lines: &[HudLine]) -> Option<DetailPlan> {
    let lower_hand = lines.iter().any(|line| {
        line.center_y() >= 720
            && (150..=850).contains(&line.center_x())
            && (16..=80).contains(&line.line_height)
            && line
                .text
                .chars()
                .filter(|character| character.is_alphabetic())
                .count()
                >= 3
    });
    if let Some([_, top, _, bottom]) = planning::control_bounds(lines) {
        if (top + bottom) / 2 >= 500 || lower_hand {
            // Keep the full hand row together while excluding the upper board.
            // Use the second read only while the capture remains unclassified.
            return Some(DetailPlan::Hand);
        }
        return Some(DetailPlan::Pair([[0, 0, 500, 500], [500, 0, 1000, 500]]));
    }
    let turn_fragment = lines.iter().find(|line| {
        matches!(line.text.as_str(), "end" | "turn")
            && !line.in_chat()
            && (16..=65).contains(&line.line_height)
            && (12..=180).contains(&(line.right - line.left))
    });
    if let Some(control) = turn_fragment {
        let top = if control.center_y() >= 500 { 500 } else { 0 };
        let left = (control.center_x() - 125).clamp(0, 750) as u16;
        let upper = (control.center_y() - 150).clamp(top, top + 200) as u16;
        let opposite = if control.center_x() < 500 { 500 } else { 0 };
        let support = if top == 500 || lower_hand {
            HAND
        } else {
            [opposite, 0, opposite + 500, 500]
        };
        return Some(DetailPlan::Pair([
            [left, upper, left + 250, upper + 300],
            support,
        ]));
    }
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
    Some(DetailPlan::Pair(quadrants))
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
        primary.text.len() > detail.text.len()
            && primary
                .text
                .match_indices(detail.text.as_str())
                .any(|(start, part)| {
                    let end = start + part.len();
                    (start == 0 || primary.text.as_bytes()[start - 1] == b' ')
                        && (end == primary.text.len() || primary.text.as_bytes()[end] == b' ')
                })
    };
    // A crop cannot replace the missing continuation of a boundary-crossing line.
    // A shorter whole-word span cannot erase a fully captured instruction.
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

    #[derive(serde::Deserialize)]
    struct RecordedLine {
        text: String,
        bounds: [i32; 4],
    }

    #[derive(serde::Deserialize)]
    struct RecordedPass {
        viewport: [u16; 4],
        recognized: Vec<RecordedLine>,
    }

    impl RecordedPass {
        fn lines(&self) -> Vec<HudLine> {
            self.recognized
                .iter()
                .map(|entry| HudLine::new(&entry.text, entry.bounds).unwrap())
                .collect()
        }
    }

    #[derive(serde::Deserialize)]
    struct RecordedCase {
        id: String,
        genre: GameGenre,
        passes: Vec<RecordedPass>,
    }

    #[derive(serde::Deserialize)]
    struct HandEvidenceFixtures {
        target: RecordedCase,
        controls: Vec<RecordedCase>,
    }

    struct ReplayedCapture {
        steps: Vec<HudText>,
        primary: Vec<HudLine>,
        details: Vec<HudLine>,
        opponent_veto: bool,
    }

    fn replay_recorded_passes(case: &RecordedCase, retain_primary: bool) -> ReplayedCapture {
        assert_eq!(case.passes[0].viewport, FULL);
        let mut primary = case.passes[0].lines();
        let mut details = Vec::new();
        let mut opponent_veto = false;
        let mut steps = vec![classify_capture_with_details(
            case.genre,
            &primary,
            &details,
            &mut opponent_veto,
        )];
        if steps[0] == HudText::Unknown
            && let Some(plan) = detail_regions(&primary)
        {
            if retain_primary && plan == DetailPlan::Hand {
                retain_primary_hand_labels(&mut details, &primary);
            }
            for (pass, recorded) in case.passes.iter().skip(1).enumerate() {
                assert!(pass < 2);
                assert_eq!(
                    plan.region(pass, &primary, &details),
                    Some(recorded.viewport),
                    "{}",
                    case.id
                );
                let refined = recorded.lines();
                opponent_veto |= planning::other_turn(&refined);
                retain_interior_details(&mut details, &refined, recorded.viewport);
                replace_region(&mut primary, recorded.viewport, refined);
                let text = classify_capture_with_details(
                    case.genre,
                    &primary,
                    &details,
                    &mut opponent_veto,
                );
                steps.push(text);
                if text != HudText::Unknown {
                    break;
                }
            }
        }
        ReplayedCapture {
            steps,
            primary,
            details,
            opponent_veto,
        }
    }

    fn hand_evidence_fixtures() -> HandEvidenceFixtures {
        serde_json::from_str(include_str!(
            "../../tests/gameplay/hand-evidence-fixtures-0.20.0.json"
        ))
        .unwrap()
    }

    #[test]
    fn all_three_recorded_passes_preserve_independent_original_hand_labels() {
        let fixtures = hand_evidence_fixtures();
        let old = replay_recorded_passes(&fixtures.target, false);
        assert_eq!(
            old.steps,
            [HudText::Unknown, HudText::Unknown, HudText::Unknown]
        );
        let mut repaired = replay_recorded_passes(&fixtures.target, true);
        assert_eq!(
            repaired.steps,
            [
                HudText::Unknown,
                HudText::Unknown,
                HudText::Scene(Situation::Planning)
            ]
        );
        assert!(!repaired.opponent_veto);
        assert!(
            repaired
                .primary
                .iter()
                .any(|line| line.text == "shield teward upbeat warbler spar stewar")
        );
        assert!(
            repaired
                .details
                .iter()
                .any(|line| line.text == "steward" && line.left == 657)
        );
        assert!(
            repaired
                .details
                .iter()
                .any(|line| line.text == "shield steward" && line.left == 402)
        );

        repaired
            .primary
            .retain(|line| !matches!(line.text.as_str(), "end" | "turn"));
        repaired
            .primary
            .push(line("Press End Turn to continue", [850, 808, 985, 883]));
        repaired
            .details
            .push(line("End Turn", [870, 808, 970, 883]));
        assert_eq!(
            classify_capture_with_details(
                fixtures.target.genre,
                &repaired.primary,
                &repaired.details,
                &mut false
            ),
            HudText::Unknown
        );

        let mut opposed = replay_recorded_passes(&fixtures.target, true);
        opposed
            .primary
            .push(line("Opponent turn", [350, 350, 650, 390]));
        assert_eq!(
            classify_capture_with_details(
                fixtures.target.genre,
                &opposed.primary,
                &opposed.details,
                &mut opposed.opponent_veto
            ),
            HudText::Unknown
        );
        assert!(opposed.opponent_veto);
    }

    #[test]
    fn retained_primary_hand_labels_preserve_all_recorded_non_target_controls() {
        let fixtures = hand_evidence_fixtures();
        assert_eq!(fixtures.controls.len(), 121);
        for case in fixtures.controls {
            let old = replay_recorded_passes(&case, false);
            let repaired = replay_recorded_passes(&case, true);
            assert_eq!(repaired.steps.last(), old.steps.last(), "{}", case.id);
            assert!(
                !matches!(
                    repaired.steps.last(),
                    Some(HudText::Scene(Situation::Menu | Situation::Planning))
                ),
                "{}",
                case.id
            );
        }
    }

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
            Some(DetailPlan::Pair([[0, 0, 500, 500], [500, 0, 1000, 500]]))
        );
        lines.extend([
            line("end", [850, 800, 910, 840]),
            line("turn", [850, 850, 920, 890]),
            line("attack", [300, 850, 400, 890]),
            line("defend", [500, 850, 600, 890]),
        ]);
        assert_eq!(detail_regions(&lines), Some(DetailPlan::Hand));
    }

    #[test]
    fn compact_control_refinement_follows_the_control_without_assuming_a_corner() {
        let lines = [
            line("end", [250, 50, 300, 85]),
            line("urn", [250, 90, 310, 125]),
            line("next unit", [450, 90, 580, 125]),
        ];
        assert_eq!(
            detail_regions(&lines),
            Some(DetailPlan::Pair([[150, 0, 400, 300], [500, 0, 1000, 500]]))
        );
    }

    #[test]
    fn resolved_turn_controls_prioritize_their_hand_over_a_denser_header() {
        let mut lines = vec![
            line("End Turn", [920, 780, 990, 805]),
            line("strike guard", [230, 900, 430, 940]),
            line("strike guard", [520, 900, 730, 940]),
        ];
        for (index, title) in ["health", "armor", "power", "status", "floor", "enemy"]
            .into_iter()
            .enumerate()
        {
            let y = 50 + index as i32 * 50;
            lines.push(line(title, [350, y, 500, y + 30]));
        }
        assert_eq!(detail_regions(&lines), Some(DetailPlan::Hand));

        lines[0] = line("End Turn", [20, 50, 80, 75]);
        assert_eq!(detail_regions(&lines), Some(DetailPlan::Hand));
        lines.drain(1..3);
        assert_eq!(
            detail_regions(&lines),
            Some(DetailPlan::Pair([[0, 0, 500, 500], [500, 0, 1000, 500]]))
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
    fn hand_band_preserves_original_pixels_inside_every_capture_budget() {
        for [original_width, original_height] in [
            [1920, 1080],
            [1080, 1920],
            [1440, 1440],
            [1440, 1080],
            [3440, 1440],
            [5120, 1440],
        ] {
            let [width, height] =
                crate::game::context_sample_size(original_width, original_height).map(u32::from);
            let source = RgbImage::from_fn(width, height, |x, y| {
                image::Rgb([(x % 251) as u8, (y % 251) as u8, ((x + y) % 251) as u8])
            });
            let sample = sample_region(&source, HAND).unwrap();
            assert!(u64::from(sample.width()) * u64::from(sample.height()) <= 640 * 360);
            let [left, top, right, bottom] = HAND;
            let x = width * u32::from(left) / 1000;
            let y = height * u32::from(top) / 1000;
            assert_eq!(
                sample,
                imageops::crop_imm(
                    &source,
                    x,
                    y,
                    width * u32::from(right) / 1000 - x,
                    height * u32::from(bottom) / 1000 - y
                )
                .to_image()
            );
            if (width, height) == (1280, 720) {
                assert_eq!(sample.dimensions(), (999, 227));
            }
        }
    }

    #[test]
    fn hand_followup_prioritizes_missing_counters_then_unresolved_labels() {
        let left = line("2/3", [60, 810, 140, 850]);
        let right = line("7", [900, 880, 930, 920]);
        assert_eq!(DetailPlan::Hand.region(0, &[], &[]), Some(HAND));
        assert_eq!(
            DetailPlan::Hand.region(1, &[], &[]),
            Some([0, 680, 250, 1000])
        );
        assert_eq!(
            DetailPlan::Hand.region(1, std::slice::from_ref(&left), &[]),
            Some([750, 680, 1000, 1000])
        );
        assert_eq!(
            DetailPlan::Hand.region(1, &[left.clone(), right.clone()], &[]),
            Some([0, 500, 500, 1000])
        );
        assert_eq!(
            DetailPlan::Hand.region(1, &[left], &[right]),
            Some([0, 500, 500, 1000])
        );
        assert_eq!(DetailPlan::Hand.region(2, &[], &[]), None);
    }

    #[test]
    fn complete_counters_do_not_end_a_read_with_unresolved_card_labels() {
        let mut primary = vec![
            line("end", [890, 808, 925, 847]),
            line("turn", [887, 844, 928, 883]),
            line("3", [75, 802, 110, 880]),
            line("5", [815, 897, 834, 941]),
            line("spretouch shield steward", [298, 913, 489, 972]),
            line("upbeat warbler spear", [512, 916, 659, 966]),
            line("steward", [657, 927, 709, 975]),
        ];
        let mut details = vec![
            line("sporetouch", [300, 930, 365, 967]),
            line(
                "shield teward upbeat warbler spar stewar",
                [403, 915, 706, 973],
            ),
        ];
        let mut veto = false;
        assert_eq!(
            classify_capture_with_details(GameGenre::TurnBased, &primary, &details, &mut veto),
            HudText::Unknown
        );
        let region = DetailPlan::Hand.region(1, &primary, &details).unwrap();
        assert_eq!(region, [0, 500, 500, 1000]);
        let refined = vec![
            line("shield steward", [402, 916, 485, 947]),
            line("sporetouch", [300, 927, 365, 968]),
        ];
        details.extend(refined.iter().cloned());
        replace_region(&mut primary, region, refined);
        assert_eq!(
            classify_capture_with_details(GameGenre::TurnBased, &primary, &details, &mut veto),
            HudText::Scene(Situation::Planning)
        );
        let source = RgbImage::from_fn(1280, 720, |x, y| image::Rgb([x as u8, y as u8, 90]));
        let sampled = sample_region(&source, region).unwrap();
        assert_eq!(sampled.dimensions(), (640, 360));
        assert_eq!(
            sampled,
            imageops::crop_imm(&source, 0, 360, 640, 360).to_image()
        );
        assert!(u64::from(sampled.width()) * u64::from(sampled.height()) <= 640 * 360);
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
            Some(DetailPlan::Pair([[0, 0, 500, 500], [500, 0, 1000, 500]]))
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
    fn contained_instructions_keep_complete_word_sequences() {
        for instruction in [
            "choose a card to discard",
            "you may choose a card",
            "you may choose a card to discard",
        ] {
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
    fn cropped_turn_instructions_stay_ineligible_even_with_detailed_hand_geometry() {
        let details = vec![
            line("End Turn", [780, 780, 910, 820]),
            line("1", [75, 802, 103, 880]),
            line("0", [818, 897, 842, 938]),
            line("strike", [340, 920, 410, 960]),
            line("guard", [500, 920, 560, 960]),
            line("strike", [650, 920, 720, 960]),
        ];
        let mut lines = vec![line("Press End Turn to continue", [650, 780, 960, 820])];
        replace_region(&mut lines, [500, 500, 1000, 1000], vec![details[0].clone()]);
        assert!(
            lines
                .iter()
                .any(|line| line.text == "press end turn to continue")
        );
        assert!(!lines.iter().any(|line| line.text == "end turn"));
        assert_eq!(
            classify_capture_with_details(GameGenre::TurnBased, &lines, &details, &mut false),
            HudText::Unknown
        );
    }

    #[test]
    fn refined_hand_support_does_not_override_results_or_conflicting_outcomes() {
        let primary = vec![
            line("End Turn", [900, 780, 990, 820]),
            line("1", [75, 802, 103, 880]),
            line("0", [818, 897, 842, 938]),
            line("strike guard strike", [300, 920, 720, 960]),
        ];
        let details = vec![
            line("strike", [340, 920, 410, 960]),
            line("guard", [500, 920, 560, 960]),
            line("strike", [650, 920, 720, 960]),
        ];
        assert_eq!(
            classify_capture_with_details(GameGenre::TurnBased, &primary, &details, &mut false),
            HudText::Scene(Situation::Planning)
        );
        for (status, scene) in [
            ("Victory", Situation::Victory),
            ("Reconnecting to server", Situation::Reconnecting),
            ("Skip cinematic", Situation::Cinematic),
        ] {
            let mut lines = primary.clone();
            lines.push(line(status, [350, 350, 650, 430]));
            assert_eq!(
                classify_capture_with_details(GameGenre::TurnBased, &lines, &details, &mut false),
                HudText::Scene(scene),
                "{status}"
            );
        }
        let mut conflicting = primary;
        conflicting.push(line("Victory", [350, 350, 650, 430]));
        conflicting.push(line("Defeat", [350, 450, 650, 530]));
        assert_eq!(
            classify_capture_with_details(GameGenre::TurnBased, &conflicting, &details, &mut false),
            HudText::Unknown
        );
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

    fn run_configuration_controls() -> Vec<HudLine> {
        vec![
            line("Back", [40, 900, 120, 940]),
            line("Start", [850, 900, 930, 940]),
            line("Deck", [250, 300, 400, 340]),
            line("Mutators", [250, 500, 400, 540]),
            line("Difficulty", [650, 300, 800, 340]),
        ]
    }

    #[test]
    fn structured_menu_keeps_an_opponent_veto_after_a_spelling_change() {
        let mut lines = run_configuration_controls();
        lines.push(line("Enemy turn", [150, 180, 350, 225]));
        let mut veto = false;
        assert_eq!(
            classify_capture(GameGenre::Auto, &lines, &mut veto),
            HudText::Unknown
        );
        assert!(veto);
        replace_region(
            &mut lines,
            [0, 0, 500, 500],
            vec![line("Enemv turn", [150, 180, 350, 225])],
        );
        assert!(!planning::other_turn(&lines));
        assert_eq!(
            classify(GameGenre::Auto, lines.clone()),
            HudText::Scene(Situation::Menu)
        );
        assert_eq!(
            classify_capture(GameGenre::Auto, &lines, &mut veto),
            HudText::Unknown
        );
        let mut fresh_capture_veto = false;
        assert_eq!(
            classify_capture(GameGenre::Auto, &lines, &mut fresh_capture_veto),
            HudText::Scene(Situation::Menu)
        );
        assert!(!fresh_capture_veto);
    }

    #[test]
    fn structured_menu_keeps_opponent_evidence_from_interior_details() {
        let lines = run_configuration_controls();
        let mut details = vec![line("Opponent turn", [150, 180, 350, 225])];
        let mut veto = false;
        assert_eq!(
            classify_capture_with_details(GameGenre::Auto, &lines, &details, &mut veto),
            HudText::Unknown
        );
        assert!(veto);
        replace_region(
            &mut details,
            [0, 0, 500, 500],
            vec![line("Opponent tum", [150, 180, 350, 225])],
        );
        assert!(!planning::other_turn(&details));
        assert_eq!(
            classify_capture_with_details(GameGenre::Auto, &lines, &details, &mut veto),
            HudText::Unknown
        );
        let mut fresh_capture_veto = false;
        assert_eq!(
            classify_capture_with_details(
                GameGenre::Auto,
                &lines,
                &details,
                &mut fresh_capture_veto,
            ),
            HudText::Scene(Situation::Menu)
        );
        assert!(!fresh_capture_veto);
    }

    #[test]
    fn established_pause_controls_keep_priority_over_a_capture_opponent_veto() {
        let mut lines = vec![line("Opponent turn", [350, 500, 650, 540])];
        let mut veto = false;
        assert_eq!(
            classify_capture(GameGenre::Auto, &lines, &mut veto),
            HudText::Unknown
        );
        assert!(veto);
        lines.extend([
            line("Game paused", [340, 180, 660, 230]),
            line("Resume game", [370, 290, 630, 330]),
            line("Return to main menu", [370, 350, 670, 390]),
        ]);
        assert_eq!(
            classify_capture(GameGenre::Auto, &lines, &mut veto),
            HudText::Scene(Situation::Menu)
        );
        assert!(veto);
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
