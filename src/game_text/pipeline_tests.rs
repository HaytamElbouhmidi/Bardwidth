//! Bardwidth v0.19.0 | Recognition retries and original viewport coordinates.

use super::{map_bounds, queue_retry_indices, recognizer::RecognizedLine, sidebar};
use crate::game::TextRegion;
use image::RgbImage;
use rten_imageproc::{Rect, RotatedRect};

fn detected(bounds: [i32; 4]) -> Vec<RotatedRect> {
    let [left, top, right, bottom] = bounds.map(|value| value as f32);
    vec![RotatedRect::from_rect(Rect::from_tlbr(
        top, left, bottom, right,
    ))]
}

fn recognized(text: &str, bounds: [i32; 4], score: f32) -> Option<RecognizedLine> {
    Some(RecognizedLine {
        text: text.to_owned(),
        bounds,
        mean_character_probability: score,
    })
}

#[test]
fn queue_retry_keeps_original_indices_after_empty_recognition_rows() {
    let frame = RgbImage::new(249, 61);
    let status = [165, 33, 214, 42];
    let clock = [167, 45, 206, 56];
    let lines = vec![detected([20, 5, 80, 12]), detected(status), detected(clock)];
    for status_reading in [None, recognized("FINNNG MAICH", status, 0.76)] {
        let readings = [None, status_reading, recognized("0:01", clock, 0.96)];
        assert_eq!(
            queue_retry_indices(&readings, &lines, &frame, TextRegion::QueueTop.viewport()),
            [1],
        );
    }
}

#[test]
fn queue_retry_requires_a_high_confidence_actual_colon_clock() {
    let frame = RgbImage::new(249, 61);
    let status = [165, 33, 214, 42];
    let clock = [167, 45, 206, 56];
    let lines = vec![detected(status), detected(clock)];
    for (text, score, expected) in [
        ("0:01", 0.96, vec![0]),
        ("0 01", 0.96, vec![]),
        ("0:61", 0.96, vec![]),
        ("12", 0.96, vec![]),
        ("0:01", 0.84, vec![]),
        ("Match 0:01", 0.96, vec![]),
    ] {
        let readings = [None, recognized(text, clock, score)];
        assert_eq!(
            queue_retry_indices(&readings, &lines, &frame, TextRegion::QueueTop.viewport()),
            expected,
            "{text} at probability {score}",
        );
    }
}

#[test]
fn queue_retry_does_not_borrow_an_unrelated_distant_clock() {
    let frame = RgbImage::new(249, 61);
    for (status, clock) in [
        ([165, 33, 214, 42], [20, 45, 59, 56]),
        ([165, 47, 214, 56], [167, 1, 206, 8]),
    ] {
        let lines = vec![detected(status), detected(clock)];
        let readings = [None, recognized("0:01", clock, 0.96)];
        assert!(
            queue_retry_indices(&readings, &lines, &frame, TextRegion::QueueTop.viewport())
                .is_empty(),
            "status {status:?}, clock {clock:?}",
        );
    }
}

#[test]
fn queue_retry_limits_the_second_model_to_the_two_nearest_candidates() {
    let frame = RgbImage::new(320, 100);
    let clock = [210, 55, 250, 70];
    let lines = vec![
        detected([208, 38, 254, 50]),
        detected(clock),
        detected([202, 75, 256, 87]),
        detected([208, 21, 254, 33]),
    ];
    let readings = [None, recognized("0:01", clock, 0.96), None, None];
    assert_eq!(
        queue_retry_indices(&readings, &lines, &frame, TextRegion::QueueTop.viewport()),
        [0, 2],
    );
}

#[test]
fn queue_retry_never_retries_clock_rows_even_beside_another_clock() {
    let frame = RgbImage::new(320, 100);
    let first_clock = [210, 55, 250, 70];
    let second_clock = [208, 21, 254, 33];
    let lines = vec![
        detected(first_clock),
        detected([130, 10, 184, 22]),
        detected(second_clock),
    ];
    let readings = [
        recognized("0:01", first_clock, 0.96),
        None,
        recognized("0:22", second_clock, 0.96),
    ];
    assert_eq!(
        queue_retry_indices(&readings, &lines, &frame, TextRegion::QueueTop.viewport()),
        [1],
    );
}

#[test]
fn focused_bounds_map_back_to_the_original_full_viewport() {
    // The recorded low-resolution clock occupies these native crop pixels.
    let frame = RgbImage::new(249, 61);
    let clock = [167, 45, 206, 56];
    for (region, expected) in [
        (TextRegion::QueueTop, [835, 162, 913, 201]),
        (TextRegion::QueueBottom, [835, 942, 913, 981]),
        (TextRegion::QueueCenter, [585, 162, 663, 201]),
    ] {
        assert_eq!(map_bounds(clock, &frame, region.viewport()), Some(expected));
    }
    assert_eq!(
        map_bounds([-3, -2, 252, 64], &frame, TextRegion::QueueTop.viewport()),
        Some([500, 0, 1000, 220]),
    );
    assert!(map_bounds([300, 10, 310, 20], &frame, TextRegion::QueueTop.viewport()).is_none());
}

#[test]
fn packed_sidebar_bounds_keep_the_original_top_and_bottom_positions() {
    let frame = RgbImage::new(120, 271);
    assert_eq!(
        map_bounds([30, 100, 90, 120], &frame, sidebar::VIEWPORT),
        Some([62, 369, 187, 442]),
    );
    assert_eq!(
        map_bounds([150, 100, 210, 120], &frame, sidebar::VIEWPORT),
        Some([62, 870, 187, 944]),
    );
    for bounds in [[119, 30, 130, 40], [130, 135, 150, 136]] {
        assert!(map_bounds(bounds, &frame, sidebar::VIEWPORT).is_none());
    }
}
