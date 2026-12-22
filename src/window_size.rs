//! Bardwidth v0.22.0 | The window opens at the size it had when it was closed.

use eframe::egui::{Context, Vec2, ViewportBuilder, ViewportCommand};
use serde::{Deserialize, Serialize};
use std::{fs, io, path::Path};

const USUAL: Vec2 = Vec2::new(1160., 740.);
const SMALLEST: Vec2 = Vec2::new(960., 600.);
const LARGEST: Vec2 = Vec2::new(7680., 4320.);
const FILE: &str = "window.json";
/// The window is on screen by its third frame.
const OPENING_FRAMES: u8 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WindowSize {
    width: f32,
    height: f32,
    maximized: bool,
    /// Some desktops ignore a maximized window until it is on screen, so it is asked for again.
    #[serde(skip)]
    opening: u8,
}

impl Default for WindowSize {
    fn default() -> Self {
        Self {
            width: USUAL.x,
            height: USUAL.y,
            maximized: false,
            opening: 0,
        }
    }
}

impl WindowSize {
    /// A missing, damaged or impossible size opens the usual window.
    pub fn load(folder: &Path) -> Self {
        fs::read(folder.join(FILE))
            .ok()
            .filter(|bytes| bytes.len() <= 1_024)
            .and_then(|bytes| serde_json::from_slice::<Self>(&bytes).ok())
            .filter(|saved| saved.width.is_finite() && saved.height.is_finite())
            .map(|saved| {
                let size = Vec2::new(saved.width, saved.height).clamp(SMALLEST, LARGEST);
                Self {
                    width: size.x,
                    height: size.y,
                    maximized: saved.maximized,
                    opening: if saved.maximized { OPENING_FRAMES } else { 0 },
                }
            })
            .unwrap_or_default()
    }

    pub fn save(self, folder: &Path) -> io::Result<()> {
        fs::create_dir_all(folder)?;
        let bytes = serde_json::to_vec(&self).map_err(io::Error::other)?;
        fs::write(folder.join(FILE), bytes)
    }

    pub fn viewport(self) -> ViewportBuilder {
        ViewportBuilder::default()
            .with_inner_size([self.width, self.height])
            .with_min_inner_size(SMALLEST)
            // A size saved on a large monitor still fits a smaller one.
            .with_clamp_size_to_monitor_size(true)
            .with_maximized(self.maximized)
    }

    /// A maximized window keeps the size it returns to.
    pub fn follow(&mut self, ctx: &Context) {
        let (size, maximized, hidden) = ctx.input(|input| {
            let window = input.viewport();
            (
                input.screen_rect().size(),
                window.maximized == Some(true),
                window.minimized == Some(true) || window.fullscreen == Some(true),
            )
        });
        if hidden {
            return;
        }
        if self.opening > 0 {
            self.opening -= 1;
            ctx.request_repaint();
            if self.opening == 0 && !maximized {
                ctx.send_viewport_cmd(ViewportCommand::Maximized(true));
            }
            return;
        }
        self.maximized = maximized;
        // Zoom changes the size of a point, so the saved size leaves it out.
        let size = size * ctx.zoom_factor();
        if !maximized && size.x >= SMALLEST.x && size.y >= SMALLEST.y {
            self.width = size.x.round();
            self.height = size.y.round();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{Pos2, RawInput, Rect, ViewportId};

    fn frame(ctx: &Context, size: Vec2, maximized: bool, minimized: bool) {
        let mut raw = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
            ..RawInput::default()
        };
        let window = raw.viewports.entry(ViewportId::ROOT).or_default();
        window.maximized = Some(maximized);
        window.minimized = Some(minimized);
        let _ = ctx.run(raw, |_| {});
    }

    #[test]
    fn the_last_size_returns_and_damaged_files_open_the_usual_window() {
        let folder = tempfile::tempdir().unwrap();
        assert_eq!(WindowSize::load(folder.path()), WindowSize::default());
        let ctx = Context::default();
        let mut window = WindowSize::default();
        frame(&ctx, Vec2::new(1500., 900.), false, false);
        window.follow(&ctx);
        frame(&ctx, Vec2::new(2560., 1400.), true, false);
        window.follow(&ctx);
        window.save(&folder.path().join("new")).unwrap();
        let saved = WindowSize::load(&folder.path().join("new"));
        assert_eq!(
            (saved.width, saved.height, saved.maximized),
            (1500., 900., true),
            "a maximized window remembers the size it returns to"
        );
        let before = window;
        frame(&ctx, Vec2::new(160., 28.), false, true);
        window.follow(&ctx);
        assert_eq!(window, before, "a minimized window changes nothing");
        for damaged in [
            "",
            "{",
            "[]",
            r#"{"width":null}"#,
            r#"{"width":1e99,"height":700}"#,
            &" ".repeat(4_000),
        ] {
            fs::write(folder.path().join(FILE), damaged).unwrap();
            assert_eq!(
                WindowSize::load(folder.path()),
                WindowSize::default(),
                "{damaged}"
            );
        }
        fs::write(
            folder.path().join(FILE),
            r#"{"width":10,"height":90000,"later":1}"#,
        )
        .unwrap();
        let bounded = WindowSize::load(folder.path());
        assert_eq!((bounded.width, bounded.height), (SMALLEST.x, LARGEST.y));
    }
    #[test]
    fn a_maximized_window_is_asked_for_once_when_the_desktop_ignored_it() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join(FILE);
        fs::write(file, r#"{"width":1200,"height":800,"maximized":true}"#).unwrap();
        for ignored in [true, false] {
            let ctx = Context::default();
            let mut window = WindowSize::load(folder.path());
            let mut asked = 0;
            for _ in 0..8 {
                let mut raw = RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1200., 800.))),
                    ..RawInput::default()
                };
                raw.viewports.entry(ViewportId::ROOT).or_default().maximized =
                    Some(!ignored || asked > 0);
                let output = ctx.run(raw, |ctx| window.follow(ctx));
                asked += output.viewport_output[&ViewportId::ROOT]
                    .commands
                    .iter()
                    .filter(|command| matches!(command, ViewportCommand::Maximized(true)))
                    .count();
            }
            assert_eq!(asked, usize::from(ignored));
            assert!(window.maximized);
        }
    }
}
