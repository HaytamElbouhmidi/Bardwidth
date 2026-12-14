//! Bardwidth v0.20.1 | Bounded recovery from unreadable Windows client surfaces.

use super::{CaptureAccess, CaptureView, has_visible_pixels};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Source {
    #[default]
    Client,
    VisibleDisplay,
}

impl Source {
    fn alternate(self) -> Self {
        match self {
            Self::Client => Self::VisibleDisplay,
            Self::VisibleDisplay => Self::Client,
        }
    }
}

fn source_area(
    source: Source,
    view: &CaptureView,
    access: CaptureAccess,
    area: [u32; 4],
) -> Option<[i32; 4]> {
    if !view.permits_full(access) || !view.permits(area, access) {
        return None;
    }
    let [x, y, width, height] = area.map(i64::from);
    let [x, y] = match source {
        Source::Client => [x, y],
        Source::VisibleDisplay => {
            // A screen DC is used only for a proven foreground target on a known display.
            // Visible background pins retain the window-only capture path.
            if !view.foreground || access.monitor.is_none() {
                return None;
            }
            [i64::from(view.bounds[0]) + x, i64::from(view.bounds[1]) + y]
        }
    };
    Some([
        i32::try_from(x).ok()?,
        i32::try_from(y).ok()?,
        i32::try_from(width).ok()?,
        i32::try_from(height).ok()?,
    ])
}

/// Try each permitted surface at most once. A successful call with empty pixels
/// must return None from the reader so it can recover through the other surface.
pub(super) fn read<T>(
    preferred: Source,
    view: &CaptureView,
    access: CaptureAccess,
    area: [u32; 4],
    reader: impl FnMut(Source, [i32; 4]) -> Option<T>,
) -> Option<(Source, T)> {
    read_prefer_complete(preferred, view, access, area, reader, |_| true)
}

/// Keep a usable partial result while checking whether another permitted surface
/// can provide all requested samples.
pub(super) fn read_prefer_complete<T>(
    preferred: Source,
    view: &CaptureView,
    access: CaptureAccess,
    area: [u32; 4],
    mut reader: impl FnMut(Source, [i32; 4]) -> Option<T>,
    complete: impl Fn(&T) -> bool,
) -> Option<(Source, T)> {
    let mut partial = None;
    for source in [preferred, preferred.alternate()] {
        let Some(bounds) = source_area(source, view, access, area) else {
            continue;
        };
        if let Some(value) = reader(source, bounds) {
            if complete(&value) {
                return Some((source, value));
            }
            if partial.is_none() {
                partial = Some((source, value));
            }
        }
    }
    partial
}

pub(super) fn unchanged(
    source: Source,
    before: &CaptureView,
    after: &CaptureView,
    access: CaptureAccess,
    area: [u32; 4],
) -> bool {
    before.bounds == after.bounds
        && source_area(source, before, access, area)
            .zip(source_area(source, after, access, area))
            .is_some_and(|(before, after)| before == after)
}

pub(super) fn has_content(pixels: &[u32]) -> bool {
    has_visible_pixels(
        pixels.len(),
        pixels.iter().map(|pixel| {
            let [b, g, r, _] = pixel.to_le_bytes();
            r.max(g).max(b)
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target() -> (CaptureView, CaptureAccess, [u32; 4]) {
        (
            CaptureView {
                bounds: [-2560, -360, 0, 1080],
                occluders: Vec::new(),
                foreground: true,
            },
            CaptureAccess {
                background: false,
                monitor: Some([-2560, -360, 0, 1080]),
            },
            [0, 0, 2560, 1440],
        )
    }

    #[test]
    fn failed_and_empty_client_reads_recover_from_the_same_visible_target() {
        let (view, access, area) = target();
        let blank = vec![0xff00_0000; 64 * 36];
        let visible = vec![0xff21_8542; 64 * 36];
        for primary in [None, Some(blank.clone())] {
            let mut calls = Vec::new();
            let result = read(Source::Client, &view, access, area, |source, bounds| {
                calls.push((source, bounds));
                let pixels = match source {
                    Source::Client => primary.clone(),
                    Source::VisibleDisplay => Some(visible.clone()),
                }?;
                has_content(&pixels).then_some(pixels)
            });
            assert_eq!(result, Some((Source::VisibleDisplay, visible.clone())));
            assert_eq!(
                calls,
                vec![
                    (Source::Client, [0, 0, 2560, 1440]),
                    (Source::VisibleDisplay, [-2560, -360, 2560, 1440]),
                ]
            );
        }
    }

    #[test]
    fn fallback_never_accepts_blank_or_sparse_artifact_frames() {
        let (view, access, area) = target();
        let mut sparse = vec![0; 64 * 36];
        sparse[17] = 0xffff_ffff;
        let mut calls = 0;
        let result = read(Source::Client, &view, access, area, |_, _| {
            calls += 1;
            has_content(&sparse).then(|| sparse.clone())
        });
        assert!(result.is_none());
        assert_eq!(calls, 2);
    }

    #[test]
    fn a_working_display_surface_is_reused_and_a_failed_one_can_return_to_client() {
        let (view, access, area) = target();
        let visible = vec![0xff12_3456_u32; 64 * 36];
        let mut calls = Vec::new();
        let result = read(Source::VisibleDisplay, &view, access, area, |source, _| {
            calls.push(source);
            Some(visible.clone())
        });
        assert_eq!(result, Some((Source::VisibleDisplay, visible.clone())));
        assert_eq!(calls, vec![Source::VisibleDisplay]);
        calls.clear();
        let result = read(Source::VisibleDisplay, &view, access, area, |source, _| {
            calls.push(source);
            (source == Source::Client).then(|| visible.clone())
        });
        assert_eq!(result, Some((Source::Client, visible)));
        assert_eq!(calls, vec![Source::VisibleDisplay, Source::Client]);
    }

    #[test]
    fn motion_only_success_does_not_hide_a_recoverable_visual_frame() {
        let (view, access, area) = target();
        let motion_only = (Some(17_u8), None);
        let full = (Some(29_u8), Some("verified visual frame"));
        for (visual_required, fallback, expected, expected_calls) in [
            (true, Some(full), (Source::VisibleDisplay, full), 2),
            (true, None, (Source::Client, motion_only), 2),
            (
                true,
                Some((Some(29), None)),
                (Source::Client, motion_only),
                2,
            ),
            (false, Some(full), (Source::Client, motion_only), 1),
        ] {
            let mut calls = 0;
            let result = read_prefer_complete(
                Source::Client,
                &view,
                access,
                area,
                |source, _| {
                    calls += 1;
                    match source {
                        Source::Client => Some(motion_only),
                        Source::VisibleDisplay => fallback,
                    }
                },
                |(_, visual)| !visual_required || visual.is_some(),
            );
            assert_eq!(result, Some(expected));
            assert_eq!(calls, expected_calls);
        }
    }

    #[test]
    fn screen_recovery_cannot_read_covered_background_or_unselected_pixels() {
        let (view, access, area) = target();
        let mut occluded = view.clone();
        occluded.occluders.push([-2400, -300, -2200, -100]);
        for (view, access) in [
            (occluded, access),
            (
                view.clone(),
                CaptureAccess {
                    monitor: Some([0, 0, 1920, 1080]),
                    ..access
                },
            ),
        ] {
            assert!(
                read::<()>(Source::Client, &view, access, area, |_, _| {
                    panic!("A forbidden viewport must not reach a capture API.")
                })
                .is_none()
            );
        }
        let mut background = view.clone();
        background.foreground = false;
        for (view, access) in [
            (
                background,
                CaptureAccess {
                    background: true,
                    ..access
                },
            ),
            (
                view,
                CaptureAccess {
                    monitor: None,
                    ..access
                },
            ),
        ] {
            let mut calls = Vec::new();
            assert!(
                read::<()>(Source::VisibleDisplay, &view, access, area, |source, _| {
                    calls.push(source);
                    None
                })
                .is_none()
            );
            assert_eq!(calls, vec![Source::Client]);
        }
    }

    #[test]
    fn subregion_recovery_uses_physical_monitor_offsets_and_rejects_overflow() {
        let (view, access, _) = target();
        assert_eq!(
            source_area(Source::VisibleDisplay, &view, access, [1280, 0, 1280, 316]),
            Some([-1280, -360, 1280, 316])
        );
        for area in [[2560, 0, 1, 1], [0, 0, 0, 1440], [u32::MAX, 0, 1, 1]] {
            assert!(source_area(Source::VisibleDisplay, &view, access, area).is_none());
        }
        let huge = CaptureView {
            bounds: [i32::MIN, i32::MIN, i32::MAX, i32::MAX],
            ..view
        };
        let access = CaptureAccess {
            monitor: Some(huge.bounds),
            ..access
        };
        assert!(
            source_area(
                Source::VisibleDisplay,
                &huge,
                access,
                huge.full_area().unwrap()
            )
            .is_none()
        );
    }

    #[test]
    fn a_read_is_discarded_if_focus_geometry_or_visibility_changes() {
        let (before, access, area) = target();
        assert!(unchanged(
            Source::VisibleDisplay,
            &before,
            &before,
            access,
            area
        ));
        let mut moved = before.clone();
        moved.bounds[0] += 1;
        let mut covered = before.clone();
        covered.occluders.push([-2560, 1000, 0, 1080]);
        let mut unfocused = before.clone();
        unfocused.foreground = false;
        for after in [moved, covered, unfocused] {
            assert!(!unchanged(
                Source::VisibleDisplay,
                &before,
                &after,
                access,
                area
            ));
        }
    }
}
