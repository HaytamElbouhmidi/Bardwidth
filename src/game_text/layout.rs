//! Bardwidth v0.19.0 | Preserve separate HUD controls during text layout.

use rten_imageproc::{BoundingRect, PointF, RotatedRect};

/// ocrs adds three detector pixels around each word. Keep that same context
/// in native pixels after an enlarged detection pass, without changing glyphs.
pub(super) fn detected_to_native(word: RotatedRect, scale: u32) -> Option<RotatedRect> {
    if scale == 0
        || !word.width().is_finite()
        || !word.height().is_finite()
        || word.width() <= 0.0
        || word.height() <= 0.0
        || word
            .corners()
            .iter()
            .any(|point| !point.x.is_finite() || !point.y.is_finite())
    {
        return None;
    }
    if scale == 1 {
        return Some(word);
    }
    let divisor = scale as f32;
    let center = word.center();
    let restored_padding = 6.0 * (1.0 - 1.0 / divisor);
    Some(RotatedRect::new(
        PointF::from_yx(center.y / divisor, center.x / divisor),
        word.up_axis(),
        word.width() / divisor + restored_padding,
        word.height() / divisor + restored_padding,
    ))
}

/// Padded fragments of one control can exceed the upstream line grouper's
/// overlap allowance. Rejoin their original boxes only on a shared baseline.
pub(super) fn merge_overlapping_lines(mut lines: Vec<Vec<RotatedRect>>) -> Vec<Vec<RotatedRect>> {
    lines.retain(|line| !line.is_empty());
    let mut index = 0;
    while index < lines.len() {
        let mut candidate = index + 1;
        while candidate < lines.len() {
            if overlapping_baseline(&lines[index], &lines[candidate]) {
                let mut joined = lines.remove(candidate);
                lines[index].append(&mut joined);
                lines[index].sort_by(|left, right| {
                    left.bounding_rect()
                        .left()
                        .total_cmp(&right.bounding_rect().left())
                });
                // A newly joined fragment can bridge an earlier candidate.
                candidate = index + 1;
            } else {
                candidate += 1;
            }
        }
        index += 1;
    }
    lines
}

fn overlapping_baseline(left: &[RotatedRect], right: &[RotatedRect]) -> bool {
    let Some(first) = left.first() else {
        return false;
    };
    let axis = first.up_axis();
    let mut smallest = f32::INFINITY;
    let mut largest = 0.0_f32;
    let mut overlap_top = f32::NEG_INFINITY;
    let mut overlap_bottom = f32::INFINITY;
    let mut lowest_bottom = f32::INFINITY;
    let mut highest_bottom = f32::NEG_INFINITY;
    for word in left.iter().chain(right) {
        let bounds = word.bounding_rect();
        if [bounds.left(), bounds.top(), bounds.right(), bounds.bottom()]
            .iter()
            .any(|value| !value.is_finite())
            || bounds.width() <= 0.0
            || bounds.height() <= 0.0
        {
            return false;
        }
        let other_axis = word.up_axis();
        let alignment = axis.x * other_axis.x + axis.y * other_axis.y;
        if !alignment.is_finite() || alignment < 0.98 {
            return false;
        }
        smallest = smallest.min(bounds.height());
        largest = largest.max(bounds.height());
        overlap_top = overlap_top.max(bounds.top());
        overlap_bottom = overlap_bottom.min(bounds.bottom());
        lowest_bottom = lowest_bottom.min(bounds.bottom());
        highest_bottom = highest_bottom.max(bounds.bottom());
    }
    largest <= smallest * 1.5
        && overlap_bottom - overlap_top >= largest * 0.75
        && highest_bottom - lowest_bottom <= smallest * 0.25
        && left.iter().any(|left| {
            let left = left.bounding_rect();
            right.iter().any(|right| {
                let right = right.bounding_rect();
                left.right().min(right.right()) > left.left().max(right.left())
            })
        })
}

/// Game interfaces place independent controls on the same baseline. Paragraph
/// layout can merge them across the whole screen and distort short glyphs when
/// a large heading shares their row.
pub(super) fn split_controls(lines: Vec<Vec<RotatedRect>>, width: u32) -> Vec<Vec<RotatedRect>> {
    let mut output = Vec::new();
    for line in lines {
        let mut current: Vec<RotatedRect> = Vec::new();
        for word in line {
            if let Some(previous) = current.last() {
                let left = previous.bounding_rect();
                let right = word.bounding_rect();
                let small = left.height().min(right.height()).max(1.0);
                let large = left.height().max(right.height());
                let gap = right.left() - left.right();
                if large > small * 1.8 || gap > (small * 3.0).max(width as f32 * 0.035) {
                    output.push(std::mem::take(&mut current));
                }
            }
            current.push(word);
        }
        if !current.is_empty() {
            output.push(current);
        }
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;
    use rten_imageproc::Rect;

    fn word(left: f32, top: f32, width: f32, height: f32) -> RotatedRect {
        RotatedRect::from_rect(Rect::from_tlbr(top, left, top + height, left + width))
    }

    #[test]
    fn detector_scaling_preserves_native_glyph_bounds_and_three_pixel_context() {
        for scale in [1, 2, 3] {
            let factor = scale as f32;
            // The actual glyph envelope is [40, 20, 80, 24] in native pixels.
            let detected = word(
                40.0 * factor - 3.0,
                20.0 * factor - 3.0,
                40.0 * factor + 6.0,
                4.0 * factor + 6.0,
            );
            let mapped = detected_to_native(detected, scale).unwrap();
            let bounds = mapped.bounding_rect();
            for (actual, expected) in [
                (bounds.left(), 37.0),
                (bounds.top(), 17.0),
                (bounds.right(), 83.0),
                (bounds.bottom(), 27.0),
            ] {
                assert!(
                    (actual - expected).abs() < 0.00001,
                    "{scale}: {actual} != {expected}"
                );
            }
            if scale == 1 {
                assert_eq!(mapped.center(), detected.center());
                assert_eq!(mapped.width(), detected.width());
                assert_eq!(mapped.height(), detected.height());
                assert_eq!(mapped.up_axis().x, detected.up_axis().x);
                assert_eq!(mapped.up_axis().y, detected.up_axis().y);
            }
        }
    }

    #[test]
    fn native_restoration_preserves_rotated_axes_and_allows_later_frame_clipping() {
        use rten_imageproc::Vec2;

        let detected = RotatedRect::new(
            PointF::from_yx(20.0, 30.0),
            Vec2::from_yx(0.8, 0.6),
            46.0,
            14.0,
        );
        let mapped = detected_to_native(detected, 2).unwrap();
        assert_eq!(mapped.center(), PointF::from_yx(10.0, 15.0));
        assert!((mapped.width() - 26.0).abs() < 0.00001);
        assert!((mapped.height() - 10.0).abs() < 0.00001);
        assert!((mapped.up_axis().x - detected.up_axis().x).abs() < 0.00001);
        assert!((mapped.up_axis().y - detected.up_axis().y).abs() < 0.00001);
        let edge = detected_to_native(word(-3.0, -3.0, 26.0, 14.0), 2)
            .unwrap()
            .bounding_rect();
        assert_eq!(
            [edge.left(), edge.top(), edge.right(), edge.bottom()],
            [-3.0, -3.0, 13.0, 7.0]
        );
    }

    #[test]
    fn native_restoration_rejects_invalid_scale_and_word_geometry() {
        assert!(detected_to_native(word(0.0, 0.0, 10.0, 8.0), 0).is_none());
        for bad in [
            word(0.0, 0.0, 0.0, 8.0),
            word(0.0, 0.0, 10.0, 0.0),
            word(f32::NAN, 0.0, 10.0, 8.0),
            word(0.0, 0.0, f32::INFINITY, 8.0),
        ] {
            assert!(detected_to_native(bad, 2).is_none());
        }
    }

    #[test]
    fn recorded_continue_fragments_merge_without_changing_the_detected_boxes() {
        for (x_scale, y_scale) in [(1.0, 1.0), (0.64, 0.36)] {
            let first = word(
                467.0 * x_scale,
                830.0 * y_scale,
                29.0 * x_scale,
                28.0 * y_scale,
            );
            let second = word(
                490.0 * x_scale,
                825.0 * y_scale,
                41.0 * x_scale,
                33.0 * y_scale,
            );
            let lines = merge_overlapping_lines(vec![vec![second], vec![first]]);
            assert_eq!(lines.len(), 1);
            assert_eq!(lines[0].len(), 2);
            assert_eq!(lines[0][0].bounding_rect(), first.bounding_rect());
            assert_eq!(lines[0][1].bounding_rect(), second.bounding_rect());
            assert_eq!(split_controls(lines, 1000).len(), 1);
        }
    }

    #[test]
    fn overlapping_fragments_keep_score_columns_stacked_rows_and_headings_separate() {
        let lines = merge_overlapping_lines(vec![
            vec![word(467.0, 830.0, 29.0, 28.0)],
            vec![word(490.0, 825.0, 41.0, 33.0)],
            vec![word(600.0, 830.0, 40.0, 28.0)],
            vec![word(470.0, 850.0, 60.0, 28.0)],
            vec![word(450.0, 795.0, 100.0, 65.0)],
        ]);
        assert_eq!(lines.iter().map(Vec::len).collect::<Vec<_>>(), [2, 1, 1, 1]);
    }

    #[test]
    fn line_envelopes_do_not_join_controls_across_empty_column_gaps() {
        let lines = merge_overlapping_lines(vec![
            vec![
                word(100.0, 200.0, 20.0, 20.0),
                word(250.0, 200.0, 20.0, 20.0),
            ],
            vec![word(170.0, 200.0, 20.0, 20.0)],
        ]);
        assert_eq!(lines.iter().map(Vec::len).collect::<Vec<_>>(), [2, 1]);
        assert_eq!(split_controls(lines, 1000).len(), 3);
    }

    #[test]
    fn overlap_bridges_preserve_order_without_drifting_between_baselines() {
        let lines = merge_overlapping_lines(vec![
            vec![word(0.0, 10.0, 10.0, 12.0)],
            vec![word(16.0, 10.0, 10.0, 12.0)],
            vec![word(8.0, 10.0, 10.0, 12.0)],
        ]);
        assert_eq!(lines.len(), 1);
        assert_eq!(
            lines[0]
                .iter()
                .map(|word| word.bounding_rect().left())
                .collect::<Vec<_>>(),
            [0.0, 8.0, 16.0],
        );

        let stacked = merge_overlapping_lines(vec![
            vec![word(0.0, 0.0, 20.0, 20.0)],
            vec![word(18.0, 4.0, 20.0, 20.0)],
            vec![word(36.0, 8.0, 20.0, 20.0)],
        ]);
        assert_eq!(stacked.iter().map(Vec::len).collect::<Vec<_>>(), [2, 1]);
        assert!(merge_overlapping_lines(vec![vec![]]).is_empty());
    }

    #[test]
    fn opposing_team_headers_keep_their_own_glyph_scale() {
        let lines = split_controls(
            vec![vec![
                word(90.0, 39.0, 44.0, 7.0),
                word(278.0, 18.0, 84.0, 31.0),
                word(510.0, 39.0, 45.0, 7.0),
            ]],
            640,
        );
        assert_eq!(lines.iter().map(Vec::len).collect::<Vec<_>>(), [1, 1, 1]);
        assert_eq!(lines[1][0].height(), 31.0);
    }

    #[test]
    fn scorecards_separate_players_but_preserve_each_control_phrase() {
        let lines = split_controls(
            vec![vec![
                word(82.0, 239.0, 31.0, 8.0),
                word(116.0, 239.0, 24.0, 8.0),
                word(189.0, 239.0, 31.0, 8.0),
                word(223.0, 239.0, 24.0, 8.0),
            ]],
            640,
        );
        assert_eq!(lines.iter().map(Vec::len).collect::<Vec<_>>(), [2, 2]);
    }

    #[test]
    fn ordinary_adjacent_words_and_empty_inputs_remain_intact() {
        let lines = split_controls(
            vec![vec![
                word(10.0, 10.0, 40.0, 12.0),
                word(55.0, 11.0, 35.0, 11.0),
            ]],
            640,
        );
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].len(), 2);
        assert!(split_controls(vec![vec![]], 640).is_empty());
    }
}
