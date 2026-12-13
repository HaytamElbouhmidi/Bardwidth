//! Bardwidth 0.14.1 | Foreground sensing and focused matchmaking text capture.

use crate::{
    desktop_context::{self, ContextKind, DesktopContext},
    game_emulators, game_media,
    game_stores::{StoreLookup, StoreSource},
    game_titles,
    installed_games::DetectedGame,
    profile::{GameGenre, Situation},
    scenes::CaptureState,
    steam_catalog,
    steam_games::SteamLibrary,
    steam_tags::TagProfile,
};
use image::RgbImage;
use serde::{Deserialize, Serialize};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

const INTERVAL: Duration = Duration::from_millis(250);
const TEXT_INTERVAL: Duration = Duration::from_millis(750);
const TITLE_INTERVAL: Duration = Duration::from_secs(1);
const BRIEF_CAPTURE_GAP: Duration = Duration::from_millis(1_500);
const WIDTH: usize = 64;
const HEIGHT: usize = 36;
const MAX_START_WINDOWS: usize = 64;
const MONITOR_REFRESH: Duration = Duration::from_secs(2);
type Frame = [u8; WIDTH * HEIGHT];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum TextRegion {
    #[default]
    Full,
    QueueBottom,
    QueueTop,
}

impl TextRegion {
    pub(crate) fn viewport(self) -> [u16; 4] {
        match self {
            Self::Full => [0, 0, 1_000, 1_000],
            Self::QueueBottom => [500, 780, 1_000, 1_000],
            Self::QueueTop => [500, 0, 1_000, 220],
        }
    }

    pub(crate) fn next(self) -> Self {
        match self {
            Self::Full => Self::QueueBottom,
            Self::QueueBottom => Self::QueueTop,
            Self::QueueTop => Self::Full,
        }
    }
}

pub(crate) struct TextFrame {
    pub(crate) image: RgbImage,
    pub(crate) captured: Instant,
    pub(crate) viewport: [u16; 4],
}

pub(crate) enum TextCapture {
    Deferred,
    Unavailable,
    Frame(TextFrame),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Monitor {
    pub id: String,
    pub label: String,
    pub primary: bool,
    pub(crate) bounds: [i32; 4],
}

fn selected_monitor<'a>(monitors: &'a [Monitor], preferred: Option<&str>) -> Option<&'a Monitor> {
    preferred
        .and_then(|id| monitors.iter().find(|monitor| monitor.id == id))
        .or_else(|| monitors.iter().find(|monitor| monitor.primary))
        .or_else(|| monitors.first())
}

fn on_selected_monitor(bounds: [i32; 4], monitors: &[Monitor], preferred: Option<&str>) -> bool {
    let Some(selected) = selected_monitor(monitors, preferred) else {
        return false;
    };
    let overlap = |monitor: &Monitor| {
        let [left, top, right, bottom] = monitor.bounds;
        (i64::from(bounds[2].min(right)) - i64::from(bounds[0].max(left))).max(0)
            * (i64::from(bounds[3].min(bottom)) - i64::from(bounds[1].max(top))).max(0)
    };
    monitors
        .iter()
        .max_by_key(|monitor| (overlap(monitor), monitor.primary))
        .is_some_and(|monitor| overlap(monitor) > 0 && monitor.id == selected.id)
}

#[cfg(target_os = "linux")]
#[path = "game_wayland.rs"]
mod wayland;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ScreenShareStatus {
    pub(crate) active: bool,
    pub(crate) pending: bool,
    pub(crate) message: String,
    pub(crate) restore_token: Option<String>,
    pub(crate) token_revision: u64,
}

#[cfg(target_os = "linux")]
const SHARED_WINDOW: Window = Window {
    handle: usize::MAX,
    pid: 0,
};

pub(crate) struct StartContext {
    pub(crate) genre: GameGenre,
    pub(crate) tags: Option<TagProfile>,
    pub(crate) scene: Option<Situation>,
    pub(crate) name: String,
    pub(crate) desktop: Option<DesktopContext>,
}

struct StartCandidate {
    window: Window,
    image: Option<Executable>,
    title: Option<String>,
    steam_id: Option<u32>,
    fullscreen: bool,
    foreground: bool,
}

/// A window covered by other apps is not visible context for a new playback request.
fn exposed_start_area(bounds: [i32; 4], occluders: &[[i32; 4]]) -> bool {
    let [left, top, right, bottom] = bounds;
    if right - left < 320 || bottom - top < 180 {
        return false;
    }
    let original = i64::from(right - left) * i64::from(bottom - top);
    let mut pieces = vec![bounds];
    for &[left, top, right, bottom] in occluders.iter().take(MAX_START_WINDOWS) {
        let mut remaining = Vec::new();
        for [x1, y1, x2, y2] in pieces {
            let [a, b, c, d] = [x1.max(left), y1.max(top), x2.min(right), y2.min(bottom)];
            if a >= c || b >= d {
                remaining.push([x1, y1, x2, y2]);
                continue;
            }
            for part in [
                [x1, y1, x2, b],
                [x1, d, x2, y2],
                [x1, b, a, d],
                [c, b, x2, d],
            ] {
                if part[2] > part[0] && part[3] > part[1] {
                    remaining.push(part);
                }
            }
        }
        if remaining.len() > 512 {
            return false;
        }
        pieces = remaining;
        if pieces.is_empty() {
            return false;
        }
    }
    let visible: i64 = pieces
        .iter()
        .map(|r| i64::from(r[2] - r[0]) * i64::from(r[3] - r[1]))
        .sum();
    visible * 10 >= original
}

fn start_helper(name: &str) -> bool {
    let name = name.strip_suffix(".exe").unwrap_or(name);
    matches!(
        name,
        "bardwidth"
            | "bardwidth-bin"
            | "steam"
            | "steamwebhelper"
            | "epicgameslauncher"
            | "epicwebhelper"
            | "galaxyclient"
            | "explorer"
            | "dwm"
            | "shellexperiencehost"
            | "startmenuexperiencehost"
            | "plasmashell"
            | "gnome-shell"
    ) || name.contains("crashreport")
        || name.contains("uninstall")
}

fn minecraft_title(title: &str) -> bool {
    let title = title.trim().to_ascii_lowercase();
    let Some(suffix) = title.strip_prefix("minecraft") else {
        return false;
    };
    suffix.is_empty()
        || suffix.starts_with(':')
        || suffix
            .trim_start()
            .chars()
            .next()
            .is_some_and(|ch| ch.is_ascii_digit())
}

fn league_matchmaking_client(name: &str) -> bool {
    matches!(
        name.strip_suffix(".exe").unwrap_or(name),
        "leagueclient" | "leagueclientux" | "leagueclientuxrender"
    )
}

#[cfg(windows)]
fn normalized_install_path(path: &std::path::Path) -> PathBuf {
    let path = path.to_string_lossy().replace('/', "\\").to_lowercase();
    if let Some(unc) = path.strip_prefix(r"\\?\unc\") {
        PathBuf::from(format!(r"\\{unc}"))
    } else {
        PathBuf::from(path.strip_prefix(r"\\?\").unwrap_or(&path))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TargetMode {
    #[default]
    Automatic,
    Fullscreen,
    Selected,
    Any,
}

/// Accept pasted paths and bare program names, preserving the user's order.
pub fn normalize_targets(input: &str) -> Vec<String> {
    let mut targets = Vec::new();
    for item in input.split([';', ',', '\r', '\n']) {
        let path = item.trim().trim_matches('"');
        let name = path
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or_default()
            .trim()
            .to_lowercase();
        let stem = name.strip_suffix(".exe").unwrap_or(&name).trim();
        if stem.is_empty()
            || stem.ends_with('.')
            || stem.contains(['<', '>', ':', '"', '|', '?', '*'])
        {
            continue;
        }
        #[cfg(windows)]
        let exe = format!("{stem}.exe");
        #[cfg(not(windows))]
        let exe = name;
        if !targets.contains(&exe) {
            targets.push(exe);
        }
    }
    targets
}

/// Use screen-space client bounds. A maximized window with a title bar or
/// taskbar still has a gap, while a borderless game covers the whole monitor.
#[cfg(any(windows, target_os = "linux", test))]
fn covers_monitor(client: [i32; 4], monitor: [i32; 4], dpi: u32) -> bool {
    let margin = (2 * dpi.clamp(96, 768)).div_ceil(96) as i32;
    let [left, top, right, bottom] = monitor;
    client[0] <= left + margin
        && client[1] <= top + margin
        && client[2] >= right - margin
        && client[3] >= bottom - margin
}

/// Keep glyph proportions close to the game at a fixed OCR pixel budget.
/// The fixed sizes also bound the capture surfaces cached by XRender.
#[cfg(any(windows, target_os = "linux", test))]
pub(crate) fn text_sample_size(width: u32, height: u32) -> [u16; 2] {
    let (width, height) = (u64::from(width), u64::from(height));
    if width * 4 < height * 3 {
        [216, 384]
    } else if width * 6 < height * 7 {
        [288, 288]
    } else if width * 2 < height * 3 {
        [332, 248]
    } else if width * 10 > height * 29 {
        [544, 152]
    } else if width * 10 > height * 21 {
        [448, 184]
    } else {
        [384, 216]
    }
}

/// Read small matchmaking labels from the original client pixels.
/// Resizing a previously reduced full-screen sample cannot recover these glyphs.
#[cfg(any(windows, target_os = "linux", test))]
pub(crate) fn text_sample_geometry(
    width: u32,
    height: u32,
    region: TextRegion,
) -> ([u32; 4], [u16; 2]) {
    if region == TextRegion::Full {
        return ([0, 0, width, height], text_sample_size(width, height));
    }
    let viewport = region.viewport();
    let left = u64::from(width) * u64::from(viewport[0]) / 1_000;
    let top = u64::from(height) * u64::from(viewport[1]) / 1_000;
    let right = (u64::from(width) * u64::from(viewport[2]) / 1_000).max(left + 1);
    let bottom = (u64::from(height) * u64::from(viewport[3]) / 1_000).max(top + 1);
    let [w, h] = [right - left, bottom - top];
    let scale = (640.0 / w as f64).min(216.0 / h as f64).min(1.0);
    let size = [
        (w as f64 * scale).round().max(1.0) as u16,
        (h as f64 * scale).round().max(1.0) as u16,
    ];
    ([left as u32, top as u32, w as u32, h as u32], size)
}

/// Reject empty captures and sparse bright artifacts from unavailable surfaces.
#[cfg(any(windows, target_os = "linux", test))]
fn has_visible_pixels(pixel_count: usize, brightness: impl Iterator<Item = u8>) -> bool {
    let required = (pixel_count / 512).max(4);
    brightness
        .filter(|&value| value >= 8)
        .take(required)
        .count()
        == required
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Intensity {
    Low,
    #[default]
    Balanced,
    High,
}

#[derive(Default)]
struct Motion {
    previous: Option<Frame>,
    last_frame: Option<Instant>,
    activity: f32,
    level: Intensity,
    pending: Intensity,
    consecutive: u8,
}

impl Motion {
    fn sample(&mut self, now: Instant, frame: Option<Frame>) -> Option<Intensity> {
        if self
            .last_frame
            .is_some_and(|last| now.duration_since(last) >= BRIEF_CAPTURE_GAP)
        {
            *self = Self::default();
        }
        if let Some(frame) = frame {
            self.last_frame = Some(now);
            return Some(self.observe(frame));
        }
        // Keep the prior level through a short interruption. Never compare
        // pixels on opposite sides of a blackout or count it as quiet gameplay.
        self.previous = None;
        self.consecutive = 0;
        None
    }

    fn observe(&mut self, frame: Frame) -> Intensity {
        let Some(previous) = self.previous.replace(frame) else {
            return self.level;
        };

        // If most of the window brightens or darkens together, ignore the
        // shared lighting change. Differences in moving objects still count.
        let mut brighter = 0;
        let mut darker = 0;
        let mut total = 0;
        for (&current, prior) in frame.iter().zip(previous) {
            let delta = i32::from(current) - i32::from(prior);
            brighter += usize::from(delta > 8);
            darker += usize::from(delta < -8);
            total += delta;
        }
        let lighting = if brighter.max(darker) >= frame.len() * 3 / 4 {
            total / frame.len() as i32
        } else {
            0
        };
        // Ignore slight changes and cap each pixel's influence.
        let change: u32 = frame
            .iter()
            .zip(previous)
            .map(|(&current, prior)| {
                (i32::from(current) - i32::from(prior) - lighting)
                    .unsigned_abs()
                    .saturating_sub(8)
                    .min(32)
            })
            .sum();
        let raw = change as f32 / (frame.len() * 32) as f32;
        self.activity += 0.4 * (raw - self.activity);

        // Entering a new level needs more evidence than staying there. Require
        // current motion too, so a single flash cannot start an energetic track.
        let candidate = match self.level {
            Intensity::High if self.activity >= 0.18 => Intensity::High,
            _ if self.activity >= 0.30 && raw >= 0.20 => Intensity::High,
            Intensity::Low if self.activity <= 0.10 || raw < 0.06 => Intensity::Low,
            _ if self.activity < 0.05 => Intensity::Low,
            _ => Intensity::Balanced,
        };
        if candidate == self.level || self.pending != candidate {
            self.consecutive = 0;
            self.pending = candidate;
        }
        if candidate != self.level {
            self.consecutive += 1;
            let rising = candidate == Intensity::High || self.level == Intensity::Low;
            let required = if rising { 3 } else { 10 };
            if self.consecutive >= required {
                self.level = candidate;
                self.consecutive = 0;
            }
        }
        self.level
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Window {
    pub(crate) handle: usize,
    pub(crate) pid: u32,
}

struct Executable {
    name: String,
    path: Option<PathBuf>,
    launch_directory: Option<PathBuf>,
}

#[cfg(test)]
impl From<&str> for Executable {
    fn from(name: &str) -> Self {
        Self {
            name: name.into(),
            path: None,
            launch_directory: None,
        }
    }
}

#[derive(PartialEq, Eq)]
struct GameContext {
    name: String,
    source: &'static str,
    genre: GameGenre,
    tags: Option<TagProfile>,
    requires_gameplay_cue: bool,
}

impl GameContext {
    fn new(name: &str, source: &'static str, genre: GameGenre, game_title: Option<&str>) -> Self {
        let tags = game_title
            .and_then(game_titles::app_id)
            .and_then(steam_catalog::bundled_profile);
        Self {
            name: name.to_owned(),
            source,
            genre,
            tags,
            requires_gameplay_cue: false,
        }
    }

    fn display(&self) -> &str {
        if self.name.is_empty() {
            self.source
        } else {
            &self.name
        }
    }
}

#[derive(Default)]
pub struct GameSensor {
    #[cfg(target_os = "linux")]
    wayland: wayland::WaylandCapture,
    #[cfg(target_os = "linux")]
    shared_sequence: Option<(u64, u64)>,
    excluded_games: Vec<DetectedGame>,
    detected_games: Vec<DetectedGame>,
    java: crate::game_process::JavaDirectory,
    monitor: Option<String>,
    monitors: Vec<Monitor>,
    monitors_updated: Option<Instant>,
    window: Option<Window>,
    name: Option<String>,
    name_key: Option<String>,
    image_path: Option<PathBuf>,
    launch_directory: Option<PathBuf>,
    steam: SteamLibrary,
    steam_marker: Option<u32>,
    steam_fullscreen: bool,
    steam_id: Option<u32>,
    steam_tags: Option<TagProfile>,
    steam_tags_current: bool,
    stores: StoreLookup,
    installed_game: Option<GameContext>,
    active_title: Option<GameContext>,
    content_epoch: u64,
    executable_genre: GameGenre,
    title: Option<String>,
    title_genre: GameGenre,
    last_title_poll: Option<Instant>,
    desktop_title: Option<String>,
    last_desktop_title_poll: Option<Instant>,
    on_target: bool,
    sampling_allowed: bool,
    last_poll: Option<Instant>,
    last_text_capture: Option<Instant>,
    motion: Motion,
    capture: platform::Capture,
    visual_sampling: bool,
    visual_sample: Option<RgbImage>,
    capture_state: CaptureState,
}

impl GameSensor {
    pub fn set_monitor(&mut self, id: Option<String>) {
        if self.monitor != id {
            self.monitor = id;
            self.on_target = false;
            self.sampling_allowed = false;
            self.motion = Motion::default();
            self.visual_sample = None;
            self.last_poll = None;
            self.desktop_title = None;
            self.last_desktop_title_poll = None;
            self.content_changed();
        }
    }

    pub fn monitors(&mut self, refresh: bool) -> Vec<Monitor> {
        if refresh
            || self
                .monitors_updated
                .is_none_or(|updated| updated.elapsed() >= MONITOR_REFRESH)
        {
            self.monitors = platform::monitors();
            self.monitors_updated = Some(Instant::now());
        }
        self.monitors.clone()
    }

    fn window_on_monitor(&self, window: Window) -> bool {
        platform::window_bounds(window).is_some_and(|bounds| {
            on_selected_monitor(bounds, &self.monitors, self.monitor.as_deref())
        })
    }

    /// Open the desktop chooser only after an explicit user action.
    pub(crate) fn share_screen(&mut self, restore_token: Option<String>) {
        #[cfg(target_os = "linux")]
        {
            self.wayland.start(restore_token);
            self.focus(None, |_| None);
            self.shared_sequence = None;
            self.content_changed();
            self.on_target = false;
            self.sampling_allowed = false;
            self.visual_sample = None;
            self.last_poll = None;
        }
        #[cfg(not(target_os = "linux"))]
        let _ = restore_token;
    }

    pub(crate) fn stop_screen_share(&mut self) {
        #[cfg(target_os = "linux")]
        {
            self.wayland.stop();
            self.focus(None, |_| None);
            self.shared_sequence = None;
            self.content_changed();
            self.on_target = false;
            self.sampling_allowed = false;
            self.visual_sample = None;
            self.last_poll = None;
        }
    }

    pub(crate) fn screen_share_status(&self) -> ScreenShareStatus {
        #[cfg(target_os = "linux")]
        return self.wayland.status();
        #[cfg(not(target_os = "linux"))]
        ScreenShareStatus {
            message: "Desktop portal screen sharing is not supported on this platform.".into(),
            ..ScreenShareStatus::default()
        }
    }

    #[cfg(test)]
    pub(crate) fn set_excluded_targets(&mut self, targets: Vec<String>) {
        self.set_excluded_games(
            targets
                .into_iter()
                .map(|name| DetectedGame {
                    id: format!("legacy:{}", name.to_lowercase()),
                    name: name.clone(),
                    executables: vec![name.to_lowercase()],
                    install_paths: Vec::new(),
                })
                .collect(),
        );
    }

    pub(crate) fn set_excluded_games(&mut self, games: Vec<DetectedGame>) {
        self.excluded_games = games;
        if self.excluded() {
            self.on_target = false;
            self.sampling_allowed = false;
            self.visual_sample = None;
            self.motion = Motion::default();
            self.desktop_title = None;
            self.last_desktop_title_poll = None;
        }
    }

    pub(crate) fn set_detected_games(&mut self, games: Vec<DetectedGame>) {
        if self.detected_games != games {
            self.detected_games = games;
            self.refresh_store();
        }
    }

    fn install_match(&self, game: &DetectedGame) -> Option<usize> {
        let shared_runtime = self
            .name_key
            .as_deref()
            .is_some_and(crate::installed_games::is_shared_runtime);
        self.launch_directory
            .iter()
            .chain(self.image_path.iter().filter(|_| !shared_runtime))
            .flat_map(|path| {
                game.install_paths.iter().filter_map(move |root| {
                    if !root.is_absolute() {
                        return None;
                    }
                    #[cfg(windows)]
                    let (path, root) =
                        (normalized_install_path(path), normalized_install_path(root));
                    path.starts_with(root.as_path())
                        .then_some(root.as_os_str().len())
                })
            })
            .max()
    }

    fn excluded(&self) -> bool {
        if self.launch_directory.is_none()
            && self
                .name_key
                .as_deref()
                .is_some_and(crate::installed_games::is_shared_runtime)
            && self.title.as_deref().is_some_and(minecraft_title)
            && self
                .excluded_games
                .iter()
                .any(|game| game.id.starts_with("minecraft:java:"))
        {
            return true;
        }
        self.excluded_games.iter().any(|game| {
            let steam_id = game
                .id
                .strip_prefix("steam:")
                .and_then(|id| id.parse::<u32>().ok());
            if let (Some(removed), Some(current)) = (steam_id, self.steam_id) {
                return removed == current;
            }
            let path_match = self.install_match(game).is_some();
            path_match
                || (game.install_paths.is_empty()
                    && steam_id.is_none()
                    && self.steam_id.is_none()
                    && self.name_key.as_ref().is_some_and(|name| {
                        if crate::installed_games::is_shared_runtime(name) {
                            return false;
                        }
                        game.executables
                            .iter()
                            .any(|excluded| name.eq_ignore_ascii_case(excluded))
                    }))
        })
    }

    /// An explicit Play request can use a visible game behind the player.
    /// The ordinary poll remains restricted to foreground capture.
    pub(crate) fn start_context(
        &mut self,
        mode: TargetMode,
        targets: &[String],
    ) -> Option<StartContext> {
        #[cfg(target_os = "linux")]
        if self.wayland.selected() {
            let frame = self.wayland.frame()?;
            let image = image::imageops::resize(
                &*frame.image,
                crate::cue::FRAME_WIDTH,
                crate::cue::FRAME_HEIGHT,
                image::imageops::FilterType::Triangle,
            );
            return Some(StartContext {
                genre: GameGenre::Auto,
                tags: None,
                scene: crate::auto_cues::detect(GameGenre::Auto, &image),
                name: frame.label.to_owned(),
                desktop: None,
            });
        }
        self.monitors(false);
        let candidates = platform::start_candidates()
            .into_iter()
            .filter(|candidate| self.window_on_monitor(candidate.window))
            .collect();
        self.start_context_from(mode, targets, candidates)
    }

    fn start_context_from(
        &mut self,
        mode: TargetMode,
        targets: &[String],
        candidates: Vec<StartCandidate>,
    ) -> Option<StartContext> {
        let mut probe = Self {
            steam: std::mem::take(&mut self.steam),
            stores: std::mem::take(&mut self.stores),
            excluded_games: self.excluded_games.clone(),
            detected_games: self.detected_games.clone(),
            java: std::mem::take(&mut self.java),
            ..Self::default()
        };
        probe.steam.poll();
        let mut result = None;
        let mut desktop_fallback = None;
        for candidate in candidates.into_iter().take(MAX_START_WINDOWS) {
            if candidate.window.pid == std::process::id() {
                continue;
            }
            probe.focus(Some(candidate.window), |_| candidate.image);
            if probe.excluded() || probe.name_key.as_deref().is_some_and(start_helper) {
                continue;
            }
            probe.observe_title(candidate.title);
            probe.refresh_java();
            let title_eligible = candidate.fullscreen
                && probe.image_path.is_none()
                && probe.launch_directory.is_none()
                && !probe.is_title_host();
            probe.steam_id = probe.steam.app_id(
                probe.image_path.as_deref(),
                probe.launch_directory.as_deref(),
                candidate.steam_id,
                probe.title.as_deref().filter(|_| title_eligible),
            );
            probe.steam_tags = probe.steam_id.and_then(steam_catalog::bundled_profile);
            probe.refresh_store();
            if probe.excluded() {
                continue;
            }
            let listed = probe.name_key.as_ref().is_some_and(|name| {
                targets
                    .iter()
                    .any(|target| name.eq_ignore_ascii_case(target))
            });
            let desktop = probe.classify_desktop_context(probe.title.as_deref(), None);
            if desktop.kind == ContextKind::Desktop && !listed {
                if mode != TargetMode::Selected
                    && (mode != TargetMode::Fullscreen || candidate.fullscreen)
                {
                    let context = StartContext {
                        genre: GameGenre::Auto,
                        tags: None,
                        scene: None,
                        name: desktop.activity.to_owned(),
                        desktop: Some(desktop),
                    };
                    if candidate.foreground || mode == TargetMode::Any {
                        result = Some(context);
                        break;
                    }
                    // Keep the existing visible-game priority behind the player.
                    if desktop_fallback.is_none() {
                        desktop_fallback = Some(context);
                    }
                }
                continue;
            }
            let identified = probe.steam_id.is_some()
                || probe.installed_game.is_some()
                || probe.active_title.is_some()
                || probe.executable_genre != GameGenre::Auto
                || listed;
            if !candidate.foreground && mode != TargetMode::Any && !identified {
                continue;
            }
            if !probe.select(mode, targets, candidate.fullscreen, false) {
                continue;
            }
            let tags = probe.tag_profile().map(|(tags, _)| tags).or_else(|| {
                (!probe.is_title_host())
                    .then_some(probe.title.as_deref())
                    .flatten()
                    .and_then(game_titles::app_id)
                    .and_then(steam_catalog::bundled_profile)
            });
            let genre = tags.map_or_else(
                || {
                    let title = probe.title_genre();
                    if title == GameGenre::Auto {
                        probe.executable_genre
                    } else {
                        title
                    }
                },
                |tags| tags.genre,
            );
            // An occluded window can identify a game, but its clipped pixels
            // must never be treated as a complete gameplay frame.
            let scene = candidate
                .foreground
                .then(|| probe.capture.sample(candidate.window, true).1)
                .flatten()
                .and_then(|image| crate::auto_cues::detect(genre, &image));
            result = Some(StartContext {
                genre,
                tags,
                scene,
                name: probe.display_name().unwrap_or("Visible game").to_owned(),
                desktop: None,
            });
            break;
        }
        self.steam = probe.steam;
        self.stores = probe.stores;
        self.java = probe.java;
        result.or(desktop_fallback)
    }

    /// The base selection applies even when the display blocks pixel capture.
    pub fn on_target(&self) -> bool {
        self.on_target
    }

    pub fn executable(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// Expose a local activity estimate without widening the selected capture target.
    pub(crate) fn desktop_context(&self) -> DesktopContext {
        self.desktop_context_at(Instant::now())
    }

    fn desktop_context_at(&self, now: Instant) -> DesktopContext {
        if self
            .last_poll
            .is_none_or(|last| now.saturating_duration_since(last) > Duration::from_secs(2))
        {
            return DesktopContext::unavailable();
        }
        if self.excluded() {
            return DesktopContext::excluded();
        }
        let pixels =
            self.motion
                .previous
                .as_ref()
                .filter(|_| {
                    self.sampling_allowed
                        && self.capture_state != CaptureState::Missing
                        && self.motion.last_frame.is_some_and(|last| {
                            now.saturating_duration_since(last) < BRIEF_CAPTURE_GAP
                        })
                })
                .map(|frame| frame.as_slice());
        #[cfg(target_os = "linux")]
        if self.window == Some(SHARED_WINDOW) {
            return if self.capture_state == CaptureState::Missing {
                DesktopContext::unavailable()
            } else {
                DesktopContext::shared(pixels)
            };
        }
        if self.window.is_none() {
            return if self.monitors.is_empty() {
                DesktopContext::unavailable()
            } else {
                DesktopContext::idle()
            };
        }
        self.classify_desktop_context(self.desktop_title.as_deref(), pixels)
    }

    fn classify_desktop_context(
        &self,
        title: Option<&str>,
        pixels: Option<&[u8]>,
    ) -> DesktopContext {
        let recognized_game = self.steam_id.is_some()
            || self.installed_game.is_some()
            || self.executable_genre != GameGenre::Auto
            || self.active_title.as_ref().is_some_and(|context| {
                context.genre != GameGenre::Auto || !context.name.is_empty()
            });
        let mut context =
            desktop_context::classify(self.name.as_deref(), title, recognized_game, pixels);
        // A generic stream can still become gameplay when its own HUD is recognized.
        if context.kind == ContextKind::Desktop
            && self.active_title.as_ref().is_some_and(|host| {
                host.requires_gameplay_cue && host.genre == GameGenre::Auto && host.name.is_empty()
            })
        {
            context.kind = ContextKind::Unknown;
        }
        context
    }

    pub fn display_name(&self) -> Option<&str> {
        #[cfg(target_os = "linux")]
        if self.window == Some(SHARED_WINDOW) {
            return Some(self.title.as_deref().unwrap_or("Shared screen"));
        }
        self.installed_game
            .as_ref()
            .or(self.active_title.as_ref())
            .map(GameContext::display)
            .or(self.name.as_deref())
            .or(self.title.as_deref())
            .or(self.window.map(|_| "Active window"))
    }

    /// Keep a real window identity even when the operating system withholds its executable.
    pub(crate) fn sampled_window(&self) -> Option<Window> {
        self.window.filter(|_| self.sampling_allowed)
    }

    /// Read the current title on demand for profiles that share an executable.
    pub fn foreground_title(&self) -> Option<String> {
        #[cfg(target_os = "linux")]
        if self.window == Some(SHARED_WINDOW) {
            return self.title.clone();
        }
        platform::title(self.window?)
    }

    pub fn title_genre(&self) -> GameGenre {
        self.installed_game
            .as_ref()
            .or(self.active_title.as_ref())
            .map_or(self.title_genre, |context| context.genre)
    }

    pub(crate) fn tag_profile(&self) -> Option<(TagProfile, &'static str)> {
        if let Some(tags) = self.steam_tags {
            return Some((tags, "Steam tags and motion"));
        }
        let context = self
            .installed_game
            .as_ref()
            .or(self.active_title.as_ref())?;
        context.tags.map(|tags| (tags, "Game tags and motion"))
    }

    pub(crate) fn requires_gameplay_cue(&self) -> bool {
        self.active_title
            .as_ref()
            .is_some_and(|context| context.requires_gameplay_cue)
    }

    pub(crate) fn content_epoch(&self) -> u64 {
        self.content_epoch
    }

    pub fn activity(&self) -> f32 {
        self.motion.activity
    }

    /// Enable full client-area RGB samples for a trained visual profile.
    pub fn set_visual_sampling(&mut self, enabled: bool) {
        if self.visual_sampling != enabled {
            self.visual_sampling = enabled;
            self.visual_sample = None;
            if !enabled {
                self.capture.clear_visual();
            }
        }
    }

    /// Return the current poll's sample once. Missing, black and stale frames return None.
    pub fn take_visual_sample(&mut self) -> Option<RgbImage> {
        self.visual_sample.take()
    }

    pub(crate) fn capture_state(&self) -> CaptureState {
        self.capture_state
    }

    pub(crate) fn initial_text_region(&self) -> TextRegion {
        if self
            .name_key
            .as_deref()
            .is_some_and(league_matchmaking_client)
        {
            TextRegion::QueueTop
        } else {
            TextRegion::Full
        }
    }

    /// Capture a larger client-area sample for text recognition after an eligible poll.
    pub(crate) fn capture_text_region(&mut self, region: TextRegion) -> TextCapture {
        if !self.sampling_allowed {
            return TextCapture::Unavailable;
        }
        let Some(window) = self.window else {
            return TextCapture::Unavailable;
        };
        let now = Instant::now();
        if self
            .last_text_capture
            .is_some_and(|last| now.saturating_duration_since(last) < TEXT_INTERVAL)
        {
            return TextCapture::Deferred;
        }
        self.last_text_capture = Some(now);
        #[cfg(target_os = "linux")]
        if window == SHARED_WINDOW {
            return self
                .wayland
                .frame()
                .and_then(|frame| {
                    Some(TextFrame {
                        image: frame.text_image(region)?.as_ref().clone(),
                        captured: frame.captured,
                        viewport: region.viewport(),
                    })
                })
                .map_or(TextCapture::Unavailable, TextCapture::Frame);
        }
        if !self.window_on_monitor(window) {
            return TextCapture::Unavailable;
        }
        self.capture
            .text_sample(window, region)
            .map_or(TextCapture::Unavailable, |image| {
                TextCapture::Frame(TextFrame {
                    image,
                    captured: now,
                    viewport: region.viewport(),
                })
            })
    }

    #[cfg(test)]
    fn capture_text_sample(&mut self) -> Option<RgbImage> {
        match self.capture_text_region(TextRegion::Full) {
            TextCapture::Frame(frame) => Some(frame.image),
            TextCapture::Deferred | TextCapture::Unavailable => None,
        }
    }

    fn focus(&mut self, window: Option<Window>, lookup: impl FnOnce(u32) -> Option<Executable>) {
        if window == self.window {
            return;
        }
        let pid = window.map(|w| w.pid);
        if pid != self.window.map(|w| w.pid) || (cfg!(target_os = "linux") && pid == Some(0)) {
            let image = pid.and_then(lookup).map(|mut image| {
                // Resolve aliases once per focus change so removed install roots
                // match process paths without repeated filesystem work per frame.
                for path in [&mut image.path, &mut image.launch_directory]
                    .into_iter()
                    .flatten()
                {
                    if let Ok(resolved) = path.canonicalize() {
                        *path = resolved;
                    }
                }
                image
            });
            (self.name, self.image_path, self.launch_directory) = image
                .map(|image| (Some(image.name), image.path, image.launch_directory))
                .unwrap_or_default();
            self.name_key = self.name.as_ref().map(|name| name.to_lowercase());
            self.executable_genre = self
                .name
                .as_deref()
                .map_or(GameGenre::Auto, GameGenre::infer);
        }
        self.window = window;
        self.steam_marker = None;
        self.steam_fullscreen = false;
        self.steam_id = None;
        self.steam_tags = None;
        self.steam_tags_current = false;
        self.installed_game = None;
        self.active_title = None;
        self.title = None;
        self.title_genre = GameGenre::Auto;
        self.last_title_poll = None;
        self.desktop_title = None;
        self.last_desktop_title_poll = None;
        self.last_text_capture = None;
        self.motion = Motion::default();
    }

    fn is_title_host(&self) -> bool {
        self.name_key.as_deref().is_some_and(|name| {
            game_emulators::is_emulator(name)
                || game_media::title_candidate(name)
                || crate::installed_games::is_shared_runtime(name)
                || league_matchmaking_client(name)
        })
    }

    fn observe_title(&mut self, title: Option<String>) -> bool {
        if self.title == title {
            return false;
        }
        self.title = title;
        let text = self.title.as_deref().unwrap_or_default();
        self.title_genre = GameGenre::infer_title(text);
        let name = self.name_key.as_deref().unwrap_or_default();
        let context = if league_matchmaking_client(name)
            && text.trim().eq_ignore_ascii_case("League of Legends")
        {
            let mut context =
                GameContext::new("League of Legends", "League client", GameGenre::Moba, None);
            // An animated client background is not evidence of an active match.
            context.requires_gameplay_cue = true;
            Some(context)
        } else if crate::installed_games::is_shared_runtime(name) && minecraft_title(text) {
            Some(GameContext::new(
                "Minecraft: Java Edition",
                "Minecraft",
                GameGenre::Sandbox,
                Some("Minecraft"),
            ))
        } else if let Some(emulator) = game_emulators::game_window(name, text) {
            let game_title = emulator.game_title;
            Some(GameContext::new(
                game_title.unwrap_or_default(),
                "Emulator",
                game_title.map_or(GameGenre::Auto, GameGenre::infer_title),
                game_title,
            ))
        } else {
            game_media::classify(name, text).map(|media| {
                let mut context = GameContext::new(
                    media.game_title.unwrap_or_default(),
                    media.source.label(),
                    media.genre,
                    media.game_title,
                );
                context.requires_gameplay_cue =
                    media.evidence == game_media::MediaEvidence::HudRequired;
                context
            })
        };
        // A browser or emulator can change content while retaining the same window handle.
        if context != self.active_title {
            self.content_changed();
        }
        self.active_title = context;
        true
    }

    fn content_changed(&mut self) {
        self.content_epoch = self.content_epoch.wrapping_add(1);
        self.last_text_capture = None;
        self.motion = Motion::default();
    }

    fn refresh_title_genre(&mut self, now: Instant) -> bool {
        if self.window.is_none()
            || self
                .last_title_poll
                .is_some_and(|last| now.saturating_duration_since(last) < TITLE_INTERVAL)
        {
            return false;
        }
        self.last_title_poll = Some(now);
        let title = self
            .foreground_title()
            .filter(|title| !title.trim().is_empty());
        self.observe_title(title)
    }

    fn refresh_desktop_title(
        &mut self,
        now: Instant,
        read_title: impl FnOnce(Window) -> Option<String>,
    ) {
        let Some(window) = self.window.filter(|_| !self.excluded()) else {
            self.desktop_title = None;
            self.last_desktop_title_poll = None;
            return;
        };
        if self
            .last_desktop_title_poll
            .is_some_and(|last| now.saturating_duration_since(last) < TITLE_INTERVAL)
        {
            return;
        }
        self.last_desktop_title_poll = Some(now);
        // Keep general desktop metadata separate from game-title inference.
        let title = if self.last_title_poll == Some(now) {
            self.title.clone()
        } else {
            read_title(window)
        };
        self.desktop_title = title
            .filter(|title| !title.trim().is_empty())
            .map(|title| title.chars().take(512).collect());
    }

    fn refresh_store(&mut self) {
        if let Some(game) = self
            .detected_games
            .iter()
            .filter_map(|game| {
                self.install_match(game)
                    .map(|specificity| (specificity, game))
            })
            .max_by_key(|(specificity, _)| *specificity)
            .map(|(_, game)| game)
        {
            if self
                .installed_game
                .as_ref()
                .is_none_or(|context| context.name != game.name)
            {
                self.installed_game = Some(GameContext::new(
                    &game.name,
                    "Installed game",
                    GameGenre::infer_title(&game.name),
                    Some(&game.name),
                ));
                self.content_changed();
            }
            return;
        }
        let path = self
            .image_path
            .as_deref()
            .or(self.launch_directory.as_deref())
            .filter(|_| self.steam_id.is_none());
        let game = self.stores.lookup(path);
        let source = game.map(|game| match game.source {
            StoreSource::Epic => "Epic Games",
            StoreSource::Gog => "GOG",
        });
        // A successful lookup is borrowed from the cache, so steady-state polling
        // does not clone titles or repeat catalog work.
        if game.is_some_and(|game| {
            self.installed_game
                .as_ref()
                .is_some_and(|context| context.name == game.title && Some(context.source) == source)
        }) || (game.is_none() && self.installed_game.is_none())
        {
            return;
        }
        self.installed_game = game.zip(source).map(|(game, source)| {
            GameContext::new(
                &game.title,
                source,
                GameGenre::infer_title(&game.title),
                Some(&game.title),
            )
        });
        self.content_changed();
    }

    fn refresh_java(&mut self) {
        if !self
            .name_key
            .as_deref()
            .is_some_and(crate::installed_games::is_shared_runtime)
        {
            self.java.clear();
            return;
        }
        if let Some(window) = self.window
            && let Some(directory) = self.java.poll(window.pid)
            && self.launch_directory.as_ref() != Some(&directory)
        {
            self.launch_directory = Some(directory);
            self.content_changed();
        }
    }

    fn refresh_steam(&mut self, changed: bool, fullscreen: bool, now: Instant) {
        let index_updated = self.steam.poll();
        let Some(window) = self.window else { return };
        let fullscreen_changed =
            std::mem::replace(&mut self.steam_fullscreen, fullscreen) != fullscreen;
        // A known process path wins over a fullscreen title shared by several stores.
        let title_eligible = fullscreen
            && self.image_path.is_none()
            && self.launch_directory.is_none()
            && !self.is_title_host();
        let title_changed = title_eligible && self.refresh_title_genre(now);
        if changed || index_updated || fullscreen_changed || title_changed {
            if changed {
                self.steam_marker = platform::steam_app_id(window);
            }
            let id = self.steam.app_id(
                self.image_path.as_deref(),
                self.launch_directory.as_deref(),
                self.steam_marker,
                self.title.as_deref().filter(|_| title_eligible),
            );
            if id != self.steam_id {
                self.steam_id = id;
                self.steam_tags = id.and_then(steam_catalog::bundled_profile);
                self.steam_tags_current = false;
                self.content_changed();
            }
        }
        if let Some(id) = self.steam_id
            && (!self.steam_tags_current || index_updated)
            && let Some(ids) = self.steam.tags_for(id)
        {
            if let Some(profile) = steam_catalog::profile_for(id, ids.iter().copied()) {
                self.steam_tags = Some(profile);
            }
            self.steam_tags_current = true;
        }
    }

    fn select(
        &mut self,
        mode: TargetMode,
        targets: &[String],
        fullscreen: bool,
        follow: bool,
    ) -> bool {
        let listed = || {
            self.name_key.as_ref().is_some_and(|name| {
                targets
                    .iter()
                    .any(|target| name.eq_ignore_ascii_case(target))
                    || (league_matchmaking_client(name)
                        && self.active_title.as_ref().is_some_and(|context| {
                            context.name == "League of Legends" && context.requires_gameplay_cue
                        })
                        && targets.iter().any(|target| {
                            target.eq_ignore_ascii_case("league of legends.exe")
                                || target.eq_ignore_ascii_case("league of legends")
                        }))
            })
        };
        let allowed = self.window.is_some() && !self.excluded();
        self.on_target = allowed
            && match mode {
                TargetMode::Automatic => {
                    fullscreen
                        || listed()
                        || self.steam_id.is_some()
                        || self.installed_game.is_some()
                        || self.executable_genre != GameGenre::Auto
                        || self.active_title.is_some()
                }
                TargetMode::Fullscreen => fullscreen,
                TargetMode::Selected => listed(),
                TargetMode::Any => true,
            };
        self.sampling_allowed = self.on_target || (follow && allowed);
        if !self.sampling_allowed {
            self.motion = Motion::default();
        }
        self.sampling_allowed
    }

    /// The playback worker enables follow after a target has been seen.
    pub fn poll(
        &mut self,
        enabled: bool,
        mode: TargetMode,
        targets: &[String],
        follow: bool,
    ) -> Option<Intensity> {
        self.visual_sample = None;
        self.capture_state = CaptureState::Missing;
        if !enabled {
            if self.last_poll.is_some() {
                *self = Self {
                    #[cfg(target_os = "linux")]
                    wayland: std::mem::take(&mut self.wayland),
                    excluded_games: std::mem::take(&mut self.excluded_games),
                    detected_games: std::mem::take(&mut self.detected_games),
                    java: std::mem::take(&mut self.java),
                    monitor: self.monitor.take(),
                    monitors: std::mem::take(&mut self.monitors),
                    monitors_updated: self.monitors_updated,
                    steam: std::mem::take(&mut self.steam),
                    stores: std::mem::take(&mut self.stores),
                    content_epoch: self.content_epoch.wrapping_add(1),
                    ..Self::default()
                };
            }
            return None;
        }
        let now = Instant::now();
        if let Some(last) = self.last_poll {
            let gap = now.duration_since(last);
            if gap < INTERVAL {
                self.capture_state = CaptureState::Throttled;
                return self.motion.previous.as_ref().map(|_| self.motion.level);
            }
            if gap > Duration::from_secs(2) {
                *self = Self {
                    #[cfg(target_os = "linux")]
                    wayland: std::mem::take(&mut self.wayland),
                    excluded_games: std::mem::take(&mut self.excluded_games),
                    detected_games: std::mem::take(&mut self.detected_games),
                    java: std::mem::take(&mut self.java),
                    monitor: self.monitor.take(),
                    monitors: std::mem::take(&mut self.monitors),
                    monitors_updated: self.monitors_updated,
                    visual_sampling: self.visual_sampling,
                    steam: std::mem::take(&mut self.steam),
                    stores: std::mem::take(&mut self.stores),
                    content_epoch: self.content_epoch.wrapping_add(1),
                    ..Self::default()
                };
            }
        }
        self.last_poll = Some(now);

        #[cfg(target_os = "linux")]
        if self.wayland.selected() {
            return self.poll_shared(now);
        }

        self.monitors(false);
        let foreground = platform::foreground().filter(|window| self.window_on_monitor(*window));
        let changed = foreground != self.window;
        self.focus(foreground, platform::executable);
        if self.is_title_host() && self.executable_genre == GameGenre::Auto {
            self.refresh_title_genre(now);
        }
        self.refresh_java();
        let fullscreen = matches!(mode, TargetMode::Automatic | TargetMode::Fullscreen)
            && self.window.is_some_and(platform::fullscreen);
        self.refresh_steam(changed, fullscreen, now);
        self.refresh_store();
        self.refresh_desktop_title(now, platform::title);
        if !self.select(mode, targets, fullscreen, follow) {
            return None;
        }
        if (self.on_target || self.name.is_none()) && self.executable_genre == GameGenre::Auto {
            self.refresh_title_genre(now);
        }
        let (frame, visual) = self.capture.sample(self.window?, self.visual_sampling);
        if frame.is_some() || visual.is_some() {
            self.capture_state = CaptureState::Fresh;
        }
        self.visual_sample = visual;
        self.motion.sample(now, frame)
    }

    #[cfg(target_os = "linux")]
    fn poll_shared(&mut self, now: Instant) -> Option<Intensity> {
        self.focus(Some(SHARED_WINDOW), |_| None);
        self.name = Some("desktop-portal".into());
        self.name_key = None;
        self.on_target = self.wayland.status().active;
        let Some(frame) = self.wayland.frame() else {
            self.sampling_allowed = false;
            return self.motion.sample(now, None);
        };
        self.title = Some(frame.label.into());
        self.sampling_allowed = true;
        let sequence = (frame.generation, frame.sequence);
        if self.shared_sequence == Some(sequence) {
            self.capture_state = CaptureState::Throttled;
            return self.motion.previous.as_ref().map(|_| self.motion.level);
        }
        self.capture_state = CaptureState::Fresh;
        self.shared_sequence = Some(sequence);
        let small = image::imageops::resize(
            &*frame.image,
            WIDTH as u32,
            HEIGHT as u32,
            image::imageops::FilterType::Triangle,
        );
        let mut motion = [0; WIDTH * HEIGHT];
        for (sample, pixel) in motion.iter_mut().zip(small.pixels()) {
            *sample =
                ((u32::from(pixel[0]) * 77 + u32::from(pixel[1]) * 150 + u32::from(pixel[2]) * 29)
                    >> 8) as u8;
        }
        if self.visual_sampling {
            self.visual_sample = Some(image::imageops::resize(
                &*frame.image,
                crate::cue::FRAME_WIDTH,
                crate::cue::FRAME_HEIGHT,
                image::imageops::FilterType::Triangle,
            ));
        }
        self.motion.sample(now, Some(motion))
    }
}

#[cfg(windows)]
mod platform {
    use super::{
        Executable, Frame, HEIGHT, MAX_START_WINDOWS, Monitor, PathBuf, RgbImage, StartCandidate,
        TextRegion, WIDTH, Window, covers_monitor, exposed_start_area, has_visible_pixels,
        text_sample_geometry,
    };
    use crate::cue::{FRAME_HEIGHT, FRAME_WIDTH};
    use std::{mem, ptr, ptr::NonNull};
    use windows_sys::Win32::{
        Foundation::{CloseHandle, HWND, LPARAM, POINT, RECT},
        Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute},
        Graphics::Gdi::{
            BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLACKNESS, COLORONCOLOR, ClientToScreen,
            CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject,
            EnumDisplayMonitors, GdiFlush, GetDC, GetMonitorInfoW, HALFTONE, HBITMAP, HDC, HGDIOBJ,
            HMONITOR, MONITOR_DEFAULTTONULL, MONITORINFO, MONITORINFOEXW, MonitorFromWindow,
            PatBlt, ReleaseDC, SRCCOPY, SelectObject, SetBrushOrgEx, SetStretchBltMode, StretchBlt,
        },
        System::Threading::{
            OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
        },
        UI::HiDpi::{
            DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForWindow,
            SetThreadDpiAwarenessContext,
        },
        UI::WindowsAndMessaging::{
            GW_HWNDNEXT, GW_HWNDPREV, GWL_EXSTYLE, GetClientRect, GetDesktopWindow,
            GetForegroundWindow, GetShellWindow, GetWindow, GetWindowLongPtrW, GetWindowRect,
            GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
            MONITORINFOF_PRIMARY, WS_EX_TOOLWINDOW,
        },
    };

    pub(super) fn foreground() -> Option<Window> {
        // These borrowed handles are validated again at the sampling boundary.
        unsafe {
            let hwnd = GetForegroundWindow();
            if hwnd.is_null()
                || hwnd == GetDesktopWindow()
                || hwnd == GetShellWindow()
                || IsWindowVisible(hwnd) == 0
                || IsIconic(hwnd) != 0
            {
                return None;
            }
            let mut pid = 0;
            GetWindowThreadProcessId(hwnd, &mut pid);
            if pid == 0 || pid == std::process::id() {
                return None;
            }
            Some(Window {
                handle: hwnd as usize,
                pid,
            })
        }
    }

    pub(super) fn monitors() -> Vec<Monitor> {
        unsafe extern "system" fn collect(
            handle: HMONITOR,
            _: HDC,
            _: *mut RECT,
            context: LPARAM,
        ) -> i32 {
            let outputs = unsafe { &mut *(context as *mut Vec<Monitor>) };
            if outputs.len() >= 32 {
                return 1;
            }
            let mut info: MONITORINFOEXW = unsafe { mem::zeroed() };
            info.monitorInfo.cbSize = mem::size_of::<MONITORINFOEXW>() as u32;
            if unsafe { GetMonitorInfoW(handle, &mut info.monitorInfo) } == 0 {
                return 1;
            }
            let bounds = info.monitorInfo.rcMonitor;
            if bounds.right <= bounds.left || bounds.bottom <= bounds.top {
                return 1;
            }
            let length = info
                .szDevice
                .iter()
                .position(|&value| value == 0)
                .unwrap_or(32);
            let id = String::from_utf16_lossy(&info.szDevice[..length]);
            let number = id
                .rsplit("DISPLAY")
                .next()
                .filter(|value| value.bytes().all(|c| c.is_ascii_digit()))
                .unwrap_or("?");
            let primary = info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0;
            outputs.push(Monitor {
                label: format!(
                    "Display {number} · {} × {} px{}",
                    bounds.right - bounds.left,
                    bounds.bottom - bounds.top,
                    if primary { " · Main" } else { "" }
                ),
                id,
                primary,
                bounds: [bounds.left, bounds.top, bounds.right, bounds.bottom],
            });
            1
        }
        let mut outputs: Vec<Monitor> = Vec::new();
        unsafe {
            let previous = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            EnumDisplayMonitors(
                ptr::null_mut(),
                ptr::null(),
                Some(collect),
                (&mut outputs as *mut Vec<Monitor>) as LPARAM,
            );
            if !previous.is_null() {
                SetThreadDpiAwarenessContext(previous);
            }
        }
        outputs.sort_by(|left, right| left.id.cmp(&right.id));
        outputs.dedup_by(|left, right| left.id == right.id);
        outputs
    }

    pub(super) fn window_bounds(window: Window) -> Option<[i32; 4]> {
        let mut bounds: RECT = unsafe { mem::zeroed() };
        let mut pid = 0;
        unsafe {
            let previous = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let valid = GetWindowThreadProcessId(window.handle as HWND, &mut pid) != 0
                && pid == window.pid
                && GetWindowRect(window.handle as HWND, &mut bounds) != 0;
            if !previous.is_null() {
                SetThreadDpiAwarenessContext(previous);
            }
            valid.then_some([bounds.left, bounds.top, bounds.right, bounds.bottom])
        }
    }

    fn start_bounds(hwnd: HWND) -> Option<[i32; 4]> {
        let mut bounds: RECT = unsafe { mem::zeroed() };
        let mut cloaked: u32 = 0;
        let mut monitor: MONITORINFO = unsafe { mem::zeroed() };
        monitor.cbSize = mem::size_of::<MONITORINFO>() as u32;
        // Only regular, visible windows on the current virtual desktop contribute.
        unsafe {
            if hwnd.is_null()
                || hwnd == GetDesktopWindow()
                || hwnd == GetShellWindow()
                || IsWindowVisible(hwnd) == 0
                || IsIconic(hwnd) != 0
                || GetWindowRect(hwnd, &mut bounds) == 0
                || DwmGetWindowAttribute(
                    hwnd,
                    DWMWA_CLOAKED as u32,
                    (&mut cloaked as *mut u32).cast(),
                    mem::size_of::<u32>() as u32,
                ) < 0
                || cloaked != 0
                || GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONULL), &mut monitor)
                    == 0
            {
                return None;
            }
        }
        let screen = monitor.rcMonitor;
        Some([
            bounds.left.max(screen.left),
            bounds.top.max(screen.top),
            bounds.right.min(screen.right),
            bounds.bottom.min(screen.bottom),
        ])
    }

    fn start_candidate(hwnd: HWND, foreground: bool) -> Option<StartCandidate> {
        let mut pid = 0;
        // Identity and title reads are bounded and never change focus.
        unsafe {
            if GetWindowThreadProcessId(hwnd, &mut pid) == 0
                || pid == 0
                || pid == std::process::id()
                || GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW != 0
            {
                return None;
            }
        }
        let window = Window {
            handle: hwnd as usize,
            pid,
        };
        let mut text = [0_u16; 513];
        let length = unsafe { GetWindowTextW(hwnd, text.as_mut_ptr(), text.len() as i32) };
        Some(StartCandidate {
            window,
            image: executable(pid),
            title: (length > 0).then(|| String::from_utf16_lossy(&text[..length as usize])),
            steam_id: None,
            fullscreen: fullscreen(window),
            foreground,
        })
    }

    pub(super) fn start_candidates() -> Vec<StartCandidate> {
        // Use one coordinate system when subtracting windows on mixed-DPI monitors.
        unsafe {
            let previous = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let result = start_candidates_at_dpi();
            if !previous.is_null() {
                SetThreadDpiAwarenessContext(previous);
            }
            result
        }
    }

    fn start_candidates_at_dpi() -> Vec<StartCandidate> {
        // Pixel capture still uses the normal foreground checks. This list only
        // reads the identities of windows with a visible area behind Bardwidth.
        unsafe {
            let foreground = GetForegroundWindow();
            let Some(bounds) = start_bounds(foreground) else {
                return Vec::new();
            };
            let mut pid = 0;
            GetWindowThreadProcessId(foreground, &mut pid);
            if pid != std::process::id() {
                return start_candidate(foreground, true).into_iter().collect();
            }
            let mut occluders = vec![bounds];
            let mut above = GetWindow(foreground, GW_HWNDPREV);
            for _ in 0..MAX_START_WINDOWS {
                if above.is_null() {
                    break;
                }
                if let Some(bounds) = start_bounds(above) {
                    occluders.push(bounds);
                }
                above = GetWindow(above, GW_HWNDPREV);
            }
            let mut candidates = Vec::new();
            let mut behind = GetWindow(foreground, GW_HWNDNEXT);
            for _ in 0..MAX_START_WINDOWS {
                if behind.is_null() {
                    break;
                }
                if let Some(bounds) = start_bounds(behind) {
                    if exposed_start_area(bounds, &occluders)
                        && let Some(candidate) = start_candidate(behind, false)
                    {
                        candidates.push(candidate);
                    }
                    occluders.push(bounds);
                }
                behind = GetWindow(behind, GW_HWNDNEXT);
            }
            if GetForegroundWindow() != foreground {
                candidates.clear();
            }
            candidates
        }
    }

    pub(super) fn title(window: Window) -> Option<String> {
        let hwnd = window.handle as HWND;
        // Include space for the terminator and keep reads bounded.
        let mut title = [0_u16; 513];
        let len = unsafe {
            if GetForegroundWindow() != hwnd {
                return None;
            }
            let len = GetWindowTextW(hwnd, title.as_mut_ptr(), title.len() as i32);
            if GetForegroundWindow() != hwnd {
                return None;
            }
            len
        };
        (len > 0).then(|| String::from_utf16_lossy(&title[..len as usize]))
    }

    pub(super) fn fullscreen(window: Window) -> bool {
        // Query both rectangles in the same coordinate space, including
        // on secondary monitors that use a different scale factor.
        unsafe {
            let previous = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let result = covers_current_monitor(window.handle as HWND);
            if !previous.is_null() {
                SetThreadDpiAwarenessContext(previous);
            }
            result
        }
    }

    fn covers_current_monitor(hwnd: HWND) -> bool {
        unsafe {
            let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONULL);
            let mut info: MONITORINFO = mem::zeroed();
            info.cbSize = mem::size_of::<MONITORINFO>() as u32;
            let mut client: RECT = mem::zeroed();
            if monitor.is_null()
                || GetMonitorInfoW(monitor, &mut info) == 0
                || GetClientRect(hwnd, &mut client) == 0
            {
                return false;
            }
            let mut start = POINT {
                x: client.left,
                y: client.top,
            };
            let mut end = POINT {
                x: client.right,
                y: client.bottom,
            };
            if ClientToScreen(hwnd, &mut start) == 0 || ClientToScreen(hwnd, &mut end) == 0 {
                return false;
            }
            let bounds = info.rcMonitor;
            covers_monitor(
                [
                    start.x.min(end.x),
                    start.y.min(end.y),
                    start.x.max(end.x),
                    start.y.max(end.y),
                ],
                [bounds.left, bounds.top, bounds.right, bounds.bottom],
                GetDpiForWindow(hwnd),
            )
        }
    }

    pub(super) fn executable(pid: u32) -> Option<Executable> {
        let mut path = vec![0u16; 32768];
        let mut len = path.len() as u32;
        // Query only the image name when focus changes.
        unsafe {
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if process.is_null() {
                return None;
            }
            let ok = QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut len);
            CloseHandle(process);
            if ok == 0 {
                return None;
            }
        }
        use std::os::windows::ffi::OsStringExt;
        let path = PathBuf::from(std::ffi::OsString::from_wide(&path[..len as usize]));
        let name = path.file_name()?.to_string_lossy().into_owned();
        Some(Executable {
            name,
            path: Some(path),
            launch_directory: None,
        })
    }

    pub(super) fn steam_app_id(_window: Window) -> Option<u32> {
        // Process images are matched against the user's installed Steam libraries.
        None
    }

    struct ClientDc {
        hwnd: HWND,
        handle: HDC,
    }

    impl ClientDc {
        fn open(hwnd: HWND) -> Option<Self> {
            // GetDC borrows the window's client-area device context on this thread.
            let handle = unsafe { GetDC(hwnd) };
            (!handle.is_null()).then(|| Self { hwnd, handle })
        }
    }

    impl Drop for ClientDc {
        fn drop(&mut self) {
            // Pair each non-null GetDC with ReleaseDC on the same thread.
            unsafe { ReleaseDC(self.hwnd, self.handle) };
        }
    }

    struct Surface {
        dest: HDC,
        bitmap: HBITMAP,
        previous: HGDIOBJ,
        bits: NonNull<u32>,
        width: u32,
        height: u32,
    }

    impl Surface {
        fn new(src: HDC, width: u32, height: u32, average: bool) -> Option<Self> {
            // These fixed, small buffers are owned by the playback worker's GDI context.
            unsafe {
                let dest = CreateCompatibleDC(src);
                if dest.is_null() {
                    return None;
                }
                let mode = if average { HALFTONE } else { COLORONCOLOR };
                if SetStretchBltMode(dest, mode) == 0
                    || (average && SetBrushOrgEx(dest, 0, 0, ptr::null_mut()) == 0)
                {
                    DeleteDC(dest);
                    return None;
                }
                let mut info: BITMAPINFO = mem::zeroed();
                info.bmiHeader.biSize = mem::size_of::<BITMAPINFOHEADER>() as u32;
                info.bmiHeader.biWidth = width as i32;
                info.bmiHeader.biHeight = -(height as i32);
                info.bmiHeader.biPlanes = 1;
                info.bmiHeader.biBitCount = 32;
                info.bmiHeader.biCompression = BI_RGB;
                let mut raw = ptr::null_mut();
                let bitmap =
                    CreateDIBSection(dest, &info, DIB_RGB_COLORS, &mut raw, ptr::null_mut(), 0);
                let Some(bits) = NonNull::new(raw.cast()) else {
                    if !bitmap.is_null() {
                        DeleteObject(bitmap);
                    }
                    DeleteDC(dest);
                    return None;
                };
                if bitmap.is_null() {
                    DeleteDC(dest);
                    return None;
                }
                let previous = SelectObject(dest, bitmap);
                if previous.is_null() {
                    DeleteObject(bitmap);
                    DeleteDC(dest);
                    return None;
                }
                Some(Self {
                    dest,
                    bitmap,
                    previous,
                    bits,
                    width,
                    height,
                })
            }
        }

        fn read(&mut self, src: HDC, area: [i32; 4]) -> Option<&[u32]> {
            let [left, top, width, height] = area;
            // GdiFlush finishes the write to the selected top-down DIB before borrowing
            // its pixels. The mutable borrow prevents another write during the read.
            unsafe {
                // Clear any pixels the driver leaves untouched in a clipped copy.
                if PatBlt(
                    self.dest,
                    0,
                    0,
                    self.width as i32,
                    self.height as i32,
                    BLACKNESS,
                ) == 0
                    || StretchBlt(
                        self.dest,
                        0,
                        0,
                        self.width as i32,
                        self.height as i32,
                        src,
                        left,
                        top,
                        width,
                        height,
                        SRCCOPY,
                    ) == 0
                    || GdiFlush() == 0
                {
                    return None;
                }
                Some(std::slice::from_raw_parts(
                    self.bits.as_ptr(),
                    (self.width * self.height) as usize,
                ))
            }
        }
    }

    impl Drop for Surface {
        fn drop(&mut self) {
            // The bitmap must be deselected before deleting it.
            unsafe {
                SelectObject(self.dest, self.previous);
                DeleteObject(self.bitmap);
                DeleteDC(self.dest);
            }
        }
    }

    #[derive(Default)]
    pub(super) struct Capture {
        window: Option<Window>,
        motion: Option<Surface>,
        visual: Option<Surface>,
        text: Option<Surface>,
    }

    impl Capture {
        pub(super) fn clear_visual(&mut self) {
            self.visual = None;
        }

        pub(super) fn sample(
            &mut self,
            window: Window,
            visual_sampling: bool,
        ) -> (Option<Frame>, Option<RgbImage>) {
            let hwnd = window.handle as HWND;
            self.focus(window);
            let Some([client_width, client_height]) = Self::client_size(window) else {
                return (None, None);
            };
            let Some(src) = ClientDc::open(hwnd) else {
                return (None, None);
            };
            let width = (client_width / 2).min(640);
            let height = (client_height / 2).min(360);
            let center = [
                (client_width - width) / 2,
                (client_height - height) / 2,
                width,
                height,
            ];
            let motion = Self::pixels(
                &mut self.motion,
                src.handle,
                WIDTH as u32,
                HEIGHT as u32,
                false,
                center,
            )
            .filter(|pixels| Self::has_content(pixels))
            .map(|pixels| {
                std::array::from_fn(|i| {
                    let [b, g, r, _] = pixels[i].to_le_bytes();
                    ((29 * b as u32 + 150 * g as u32 + 77 * r as u32) >> 8) as u8
                })
            });
            let visual = if visual_sampling {
                Self::rgb(
                    &mut self.visual,
                    src.handle,
                    FRAME_WIDTH,
                    FRAME_HEIGHT,
                    [0, 0, client_width, client_height],
                )
            } else {
                None
            };
            // Discard both samples if focus or dimensions changed during the copy.
            if Self::client_size(window) != Some([client_width, client_height]) {
                return (None, None);
            }
            (motion, visual)
        }

        pub(super) fn text_sample(
            &mut self,
            window: Window,
            region: TextRegion,
        ) -> Option<RgbImage> {
            let hwnd = window.handle as HWND;
            self.focus(window);
            let bounds = Self::client_size(window)?;
            let (area, [width, height]) =
                text_sample_geometry(bounds[0] as u32, bounds[1] as u32, region);
            let src = ClientDc::open(hwnd)?;
            let image = Self::rgb(
                &mut self.text,
                src.handle,
                width.into(),
                height.into(),
                area.map(|value| value as i32),
            )?;
            (Self::client_size(window) == Some(bounds)).then_some(image)
        }

        fn focus(&mut self, window: Window) {
            // Recreate the buffers when a different window comes to the foreground.
            if self.window != Some(window) {
                *self = Self {
                    window: Some(window),
                    ..Self::default()
                };
            }
        }

        fn client_size(window: Window) -> Option<[i32; 2]> {
            let hwnd = window.handle as HWND;
            let mut rect: RECT = unsafe { mem::zeroed() };
            let mut pid = 0;
            // Check the process as well as the handle, which Windows can reuse.
            let visible = unsafe {
                GetForegroundWindow() == hwnd
                    && IsWindowVisible(hwnd) != 0
                    && IsIconic(hwnd) == 0
                    && GetWindowThreadProcessId(hwnd, &mut pid) != 0
                    && pid == window.pid
                    && GetClientRect(hwnd, &mut rect) != 0
            };
            (visible && rect.right >= 320 && rect.bottom >= 180)
                .then_some([rect.right, rect.bottom])
        }

        fn rgb(
            surface: &mut Option<Surface>,
            src: HDC,
            width: u32,
            height: u32,
            bounds: [i32; 4],
        ) -> Option<RgbImage> {
            let pixels = Self::pixels(surface, src, width, height, true, bounds)
                .filter(|pixels| Self::has_content(pixels))?;
            let mut rgb = Vec::with_capacity(pixels.len() * 3);
            for &pixel in pixels {
                let [b, g, r, _] = pixel.to_le_bytes();
                rgb.extend_from_slice(&[r, g, b]);
            }
            RgbImage::from_raw(width, height, rgb)
        }

        fn has_content(pixels: &[u32]) -> bool {
            has_visible_pixels(
                pixels.len(),
                pixels.iter().map(|pixel| {
                    let [b, g, r, _] = pixel.to_le_bytes();
                    r.max(g).max(b)
                }),
            )
        }

        fn pixels(
            surface: &mut Option<Surface>,
            src: HDC,
            width: u32,
            height: u32,
            average: bool,
            bounds: [i32; 4],
        ) -> Option<&[u32]> {
            if surface
                .as_ref()
                .is_none_or(|buffer| buffer.width != width || buffer.height != height)
            {
                *surface = Surface::new(src, width, height, average);
            }
            surface.as_mut()?.read(src, bounds)
        }
    }
}

#[cfg(target_os = "linux")]
#[path = "game_linux.rs"]
mod platform;

#[cfg(not(any(windows, target_os = "linux")))]
mod platform {
    use super::{Executable, Frame, Monitor, RgbImage, StartCandidate, TextRegion, Window};

    #[derive(Default)]
    pub(super) struct Capture {}

    pub(super) fn foreground() -> Option<Window> {
        None
    }
    pub(super) fn monitors() -> Vec<Monitor> {
        Vec::new()
    }
    pub(super) fn window_bounds(_: Window) -> Option<[i32; 4]> {
        None
    }
    pub(super) fn start_candidates() -> Vec<StartCandidate> {
        Vec::new()
    }
    pub(super) fn title(_: Window) -> Option<String> {
        None
    }
    pub(super) fn executable(_: u32) -> Option<Executable> {
        None
    }
    pub(super) fn steam_app_id(_: Window) -> Option<u32> {
        None
    }
    pub(super) fn fullscreen(_: Window) -> bool {
        false
    }
    impl Capture {
        pub(super) fn clear_visual(&mut self) {}

        pub(super) fn sample(&mut self, _: Window, _: bool) -> (Option<Frame>, Option<RgbImage>) {
            (None, None)
        }

        pub(super) fn text_sample(&mut self, _: Window, _: TextRegion) -> Option<RgbImage> {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capture_defaults_to_primary_and_disconnected_choices_fall_back_to_primary() {
        let displays = [
            Monitor {
                id: "left".into(),
                label: "Left".into(),
                primary: false,
                bounds: [-2560, -360, 0, 1080],
            },
            Monitor {
                id: "main".into(),
                label: "Main".into(),
                primary: true,
                bounds: [0, 0, 1920, 1080],
            },
        ];
        assert_eq!(
            selected_monitor(&displays, None).map(|display| display.id.as_str()),
            Some("main")
        );
        assert_eq!(
            selected_monitor(&displays, Some("left")).map(|display| display.id.as_str()),
            Some("left")
        );
        assert_eq!(
            selected_monitor(&displays, Some("disconnected")).map(|display| display.id.as_str()),
            Some("main")
        );
        assert!(on_selected_monitor([100, 20, 1500, 900], &displays, None));
        assert!(!on_selected_monitor(
            [-2000, -100, -500, 900],
            &displays,
            None
        ));
        assert!(on_selected_monitor(
            [-2000, -100, -500, 900],
            &displays,
            Some("left")
        ));
        assert!(!on_selected_monitor([5000, 0, 6000, 800], &displays, None));
        assert!(!on_selected_monitor([0, 0, 1920, 1080], &[], None));
        assert!(on_selected_monitor([-100, 10, 1600, 1000], &displays, None));
        assert!(!on_selected_monitor(
            [-100, 10, 1600, 1000],
            &displays,
            Some("left")
        ));
    }

    #[test]
    fn changing_monitor_invalidates_old_scene_samples() {
        let mut sensor = GameSensor {
            on_target: true,
            sampling_allowed: true,
            visual_sample: Some(RgbImage::new(32, 18)),
            ..Default::default()
        };
        let epoch = sensor.content_epoch();
        sensor.set_monitor(Some("second".into()));
        assert_ne!(sensor.content_epoch(), epoch);
        assert!(!sensor.on_target());
        assert!(sensor.take_visual_sample().is_none());
        let epoch = sensor.content_epoch();
        sensor.set_monitor(Some("second".into()));
        assert_eq!(sensor.content_epoch(), epoch);
    }

    #[test]
    fn desktop_context_reads_non_target_metadata_without_changing_game_selection() {
        let now = Instant::now();
        let mut sensor = GameSensor::default();
        sensor.focus(Some(Window { handle: 1, pid: 2 }), |_| {
            Some("WINWORD.EXE".into())
        });
        sensor.last_poll = Some(now);
        let epoch = sensor.content_epoch();
        sensor.refresh_desktop_title(now, |_| Some("League of Legends.docx - Word".into()));
        assert!(!sensor.select(TargetMode::Automatic, &[], false, false));
        let context = sensor.desktop_context_at(now);
        assert_eq!(context.activity, "Document work");
        assert_eq!(context.energy, 0);
        assert!(context.provisional);
        assert_eq!(sensor.title_genre(), GameGenre::Auto);
        assert_eq!(sensor.content_epoch(), epoch);
        assert!(sensor.title.is_none());
        assert!(sensor.active_title.is_none());
        assert!(sensor.sampled_window().is_none());
    }

    #[test]
    fn desktop_titles_are_bounded_throttled_and_cleared_on_focus_change() {
        let now = Instant::now();
        let mut sensor = GameSensor::default();
        sensor.focus(Some(Window { handle: 1, pid: 2 }), |_| {
            Some("notepad.exe".into())
        });
        sensor.last_poll = Some(now);
        sensor.refresh_desktop_title(now, |_| Some("a".repeat(2_000)));
        assert_eq!(sensor.desktop_title.as_ref().unwrap().chars().count(), 512);
        sensor.refresh_desktop_title(now + Duration::from_millis(900), |_| {
            panic!("Desktop metadata must not poll faster than once a second")
        });
        sensor.refresh_desktop_title(now + TITLE_INTERVAL, |_| Some("Notes.txt".into()));
        assert_eq!(sensor.desktop_title.as_deref(), Some("Notes.txt"));
        sensor.focus(Some(Window { handle: 2, pid: 3 }), |_| {
            Some("firefox".into())
        });
        assert!(sensor.desktop_title.is_none());
        assert!(sensor.last_desktop_title_poll.is_none());
        assert_eq!(sensor.desktop_context_at(now).activity, "Browsing");
    }

    #[test]
    fn desktop_context_never_inspects_excluded_or_old_screen_pixels() {
        let now = Instant::now();
        let mut sensor = GameSensor::default();
        sensor.focus(Some(Window { handle: 1, pid: 2 }), |_| {
            Some("racer.exe".into())
        });
        sensor.last_poll = Some(now);
        sensor.set_excluded_targets(vec!["racer.exe".into()]);
        sensor.refresh_desktop_title(now, |_| {
            panic!("An excluded game supplies no desktop title")
        });
        assert!(sensor.desktop_title.is_none());
        assert_eq!(
            sensor.desktop_context_at(now).activity,
            "Game excluded from sync"
        );
        sensor.set_excluded_targets(Vec::new());
        sensor.focus(Some(Window { handle: 2, pid: 3 }), |_| {
            Some("notepad".into())
        });
        sensor.sampling_allowed = true;
        sensor.capture_state = CaptureState::Fresh;
        sensor.motion.sample(now, Some(solid(245)));
        assert_eq!(
            sensor.desktop_context_at(now).activity,
            "Blank or minimal screen"
        );
        sensor.capture_state = CaptureState::Missing;
        assert_eq!(sensor.desktop_context_at(now).activity, "Text editing");
        sensor.capture_state = CaptureState::Throttled;
        assert_eq!(
            sensor.desktop_context_at(now + BRIEF_CAPTURE_GAP).activity,
            "Text editing"
        );
        assert_eq!(
            sensor
                .desktop_context_at(now + Duration::from_secs(3))
                .source,
            "Screen details unavailable"
        );
        sensor.set_monitor(Some("second".into()));
        assert_eq!(
            sensor.desktop_context_at(now).source,
            "Screen details unavailable"
        );
    }

    #[test]
    fn desktop_context_does_not_equate_fullscreen_apps_with_games() {
        let now = Instant::now();
        let mut sensor = GameSensor::default();
        sensor.focus(Some(Window { handle: 1, pid: 2 }), |_| {
            Some("firefox".into())
        });
        sensor.last_poll = Some(now);
        sensor.refresh_desktop_title(now, |_| {
            Some("Notes - Google Docs - Mozilla Firefox".into())
        });
        assert!(sensor.select(TargetMode::Automatic, &[], true, false));
        assert_eq!(sensor.desktop_context_at(now).activity, "Document work");
        sensor.focus(Some(Window { handle: 2, pid: 3 }), |_| {
            Some("dota2.exe".into())
        });
        sensor.last_poll = Some(now);
        assert_eq!(
            sensor.desktop_context_at(now).activity,
            "Gameplay · reading cues"
        );
    }

    #[test]
    fn windowed_and_borderless_league_are_eligible_without_visual_cues() {
        let mut sensor = GameSensor::default();
        for fullscreen in [false, true] {
            let context = sensor
                .start_context_from(
                    TargetMode::Automatic,
                    &[],
                    vec![StartCandidate {
                        window: Window { handle: 1, pid: 42 },
                        image: Some("League of Legends.exe".into()),
                        title: Some("League of Legends".into()),
                        steam_id: None,
                        fullscreen,
                        foreground: false,
                    }],
                )
                .unwrap();
            assert_eq!(context.genre, GameGenre::Moba);
            assert!(context.scene.is_none());
        }
        assert!(covers_monitor([0, 0, 2560, 1440], [0, 0, 2560, 1440], 144));
    }

    #[test]
    fn generic_streams_allow_hud_capture_without_guessing_a_game_from_a_channel() {
        let mut sensor = GameSensor::default();
        sensor.focus(Some(Window { handle: 1, pid: 55 }), |_| {
            Some("firefox".into())
        });
        sensor.observe_title(Some("Counter-Strike 2 - Twitch - Mozilla Firefox".into()));
        assert!(sensor.select(TargetMode::Automatic, &[], false, false));
        assert!(sensor.requires_gameplay_cue());
        assert_eq!(sensor.title_genre(), GameGenre::Auto);
        assert!(sensor.tag_profile().is_none());
        assert_eq!(sensor.display_name(), Some("Twitch stream"));
        assert_eq!(
            sensor
                .classify_desktop_context(sensor.title.as_deref(), None)
                .kind,
            ContextKind::Unknown
        );
        sensor.focus(Some(Window { handle: 2, pid: 56 }), |_| {
            Some("League of Legends.exe".into())
        });
        assert!(!sensor.requires_gameplay_cue());
    }

    #[test]
    fn minecraft_instances_use_game_directories_instead_of_the_shared_java_runtime() {
        let root = std::env::temp_dir().join("bardwidth-minecraft-context-fixture");
        let vanilla = root.join(".minecraft");
        let modded = root.join("CurseForge/Instances/Pack");
        let mut sensor = GameSensor::default();
        sensor.set_excluded_games(vec![DetectedGame {
            id: "minecraft:java:vanilla".into(),
            name: "Minecraft: Java Edition".into(),
            executables: vec!["javaw.exe".into()],
            install_paths: vec![vanilla.clone()],
        }]);
        sensor.set_detected_games(vec![DetectedGame {
            id: "minecraft:java:pack".into(),
            name: "Minecraft: Pack (CurseForge)".into(),
            executables: vec!["javaw.exe".into()],
            install_paths: vec![modded.clone()],
        }]);
        for (pid, directory, allowed) in [(1, modded, true), (2, vanilla.clone(), false)] {
            sensor.focus(
                Some(Window {
                    handle: pid as usize,
                    pid,
                }),
                |_| {
                    Some(Executable {
                        name: "javaw.exe".into(),
                        path: Some(vanilla.join("runtime/bin/javaw.exe")),
                        launch_directory: Some(directory),
                    })
                },
            );
            sensor.observe_title(Some("Minecraft 1.21".into()));
            sensor.refresh_store();
            assert_eq!(
                sensor.select(TargetMode::Automatic, &[], false, false),
                allowed
            );
            if allowed {
                assert_eq!(sensor.display_name(), Some("Minecraft: Pack (CurseForge)"));
                assert_eq!(sensor.title_genre(), GameGenre::Sandbox);
            }
        }
        sensor.focus(Some(Window { handle: 3, pid: 3 }), |_| {
            Some(Executable {
                name: "javaw.exe".into(),
                path: Some(vanilla.join("runtime/bin/javaw.exe")),
                launch_directory: None,
            })
        });
        sensor.observe_title(Some("Database Administrator".into()));
        sensor.refresh_store();
        assert!(!sensor.select(TargetMode::Automatic, &[], false, false));
        assert!(!minecraft_title("Minecraft server manager"));
    }

    fn solid(level: u8) -> Frame {
        [level; WIDTH * HEIGHT]
    }

    fn patterned(moved: bool) -> Frame {
        std::array::from_fn(|i| {
            let x = i % WIDTH;
            if (x < WIDTH / 2) == moved { 170 } else { 40 }
        })
    }

    #[test]
    fn startup_context_requires_a_visible_part_of_a_full_size_window() {
        let game = [0, 0, 1920, 1080];
        assert!(exposed_start_area(game, &[[400, 200, 1500, 900]]));
        assert!(!exposed_start_area(game, &[game]));
        assert!(!exposed_start_area(
            game,
            &[[0, 0, 960, 1080], [960, 0, 1920, 1080]]
        ));
        assert!(!exposed_start_area(game, &[[0, 0, 1850, 1080]]));
        assert!(!exposed_start_area([0, 0, 200, 100], &[]));
        assert!(exposed_start_area(game, &[[1920, 0, 2500, 1080]]));
    }

    #[test]
    fn startup_desktop_context_does_not_infer_a_game_from_a_document_title() {
        let mut sensor = GameSensor::default();
        for fullscreen in [false, true] {
            let context = sensor
                .start_context_from(
                    TargetMode::Automatic,
                    &[],
                    vec![StartCandidate {
                        window: Window { handle: 1, pid: 2 },
                        image: Some("winword.exe".into()),
                        title: Some("League of Legends.docx - Word".into()),
                        steam_id: None,
                        fullscreen,
                        foreground: true,
                    }],
                )
                .unwrap();
            let desktop = context.desktop.unwrap();
            assert_eq!(desktop.kind, ContextKind::Desktop);
            assert_eq!(desktop.activity, "Document work");
            assert_eq!(context.genre, GameGenre::Auto);
            assert!(context.scene.is_none());
            assert!(context.tags.is_none());
        }
    }

    #[test]
    fn startup_desktop_fallback_preserves_visible_game_priority_behind_the_player() {
        let mut sensor = GameSensor::default();
        let document = || StartCandidate {
            window: Window { handle: 1, pid: 2 },
            image: Some("notepad.exe".into()),
            title: Some("Notes.txt - Notepad".into()),
            steam_id: None,
            fullscreen: false,
            foreground: false,
        };
        let game = || StartCandidate {
            window: Window { handle: 2, pid: 3 },
            image: Some("dota2.exe".into()),
            title: Some("Dota 2".into()),
            steam_id: None,
            fullscreen: false,
            foreground: false,
        };
        let context = sensor
            .start_context_from(TargetMode::Automatic, &[], vec![document(), game()])
            .unwrap();
        assert!(context.desktop.is_none());
        assert_eq!(context.genre, GameGenre::Moba);
        let context = sensor
            .start_context_from(TargetMode::Automatic, &[], vec![document()])
            .unwrap();
        assert_eq!(context.desktop.unwrap().activity, "Text editing");
        let context = sensor
            .start_context_from(TargetMode::Any, &[], vec![document(), game()])
            .unwrap();
        assert_eq!(context.desktop.unwrap().activity, "Text editing");
    }

    #[test]
    fn startup_desktop_estimates_preserve_explicit_targets_and_exclusions() {
        let mut sensor = GameSensor::default();
        let document = || StartCandidate {
            window: Window { handle: 1, pid: 2 },
            image: Some("notepad.exe".into()),
            title: Some("Notes.txt - Notepad".into()),
            steam_id: None,
            fullscreen: true,
            foreground: false,
        };
        assert!(
            sensor
                .start_context_from(TargetMode::Selected, &[], vec![document()])
                .is_none()
        );
        let context = sensor
            .start_context_from(
                TargetMode::Selected,
                &["notepad.exe".into()],
                vec![document()],
            )
            .unwrap();
        assert!(context.desktop.is_none());
        sensor.set_excluded_targets(vec!["notepad.exe".into()]);
        assert!(
            sensor
                .start_context_from(TargetMode::Automatic, &[], vec![document()])
                .is_none()
        );
    }

    #[test]
    fn excluded_games_stay_excluded_in_every_mode_and_after_sensor_resets() {
        let mut sensor = GameSensor::default();
        sensor.set_excluded_targets(vec!["RACER.EXE".into()]);
        let game = Window { handle: 1, pid: 27 };
        sensor.focus(Some(game), |_| Some("racer.exe".into()));
        for mode in [
            TargetMode::Automatic,
            TargetMode::Selected,
            TargetMode::Fullscreen,
            TargetMode::Any,
        ] {
            assert!(!sensor.select(mode, &["racer.exe".into()], true, true));
            assert!(!sensor.on_target());
            assert_eq!(sensor.sampled_window(), None);
        }
        sensor.last_poll = Some(Instant::now());
        sensor.poll(false, TargetMode::Any, &[], true);
        sensor.focus(Some(game), |_| Some("racer.exe".into()));
        assert!(!sensor.select(TargetMode::Any, &[], true, true));
        sensor.last_poll = Some(Instant::now() - Duration::from_secs(3));
        sensor.poll(true, TargetMode::Any, &[], true);
        sensor.focus(Some(game), |_| Some("racer.exe".into()));
        assert!(!sensor.select(TargetMode::Any, &[], true, true));
        sensor.set_excluded_targets(Vec::new());
        assert!(sensor.select(TargetMode::Any, &[], true, true));
    }

    #[test]
    fn startup_skips_own_helpers_unidentified_apps_and_removed_games() {
        let candidate = |pid, exe: &str| StartCandidate {
            window: Window {
                handle: pid as usize,
                pid,
            },
            image: Some(exe.into()),
            title: Some("Counter-Strike 2".into()),
            steam_id: None,
            fullscreen: true,
            foreground: false,
        };
        let mut sensor = GameSensor::default();
        sensor.set_excluded_targets(vec!["removed.exe".into()]);
        let candidates = vec![
            candidate(std::process::id(), "game.exe"),
            candidate(9, "steamwebhelper.exe"),
            candidate(10, "spreadsheet.exe"),
            candidate(11, "removed.exe"),
            candidate(12, "League of Legends.exe"),
        ];
        let context = sensor
            .start_context_from(TargetMode::Automatic, &[], candidates)
            .unwrap();
        assert_eq!(context.name, "League of Legends.exe");
        assert!(sensor.window.is_none());
        assert!(context.scene.is_none());
        assert!(
            sensor
                .start_context_from(
                    TargetMode::Selected,
                    &["removed.exe".into()],
                    vec![candidate(11, "removed.exe")]
                )
                .is_none()
        );
        assert!(
            sensor
                .start_context_from(
                    TargetMode::Automatic,
                    &[],
                    vec![candidate(10, "spreadsheet.exe")]
                )
                .is_none()
        );
        assert!(
            sensor
                .start_context_from(TargetMode::Any, &[], vec![candidate(10, "spreadsheet.exe")])
                .is_some()
        );
    }

    #[test]
    fn removing_one_install_does_not_disable_another_game_with_the_same_executable() {
        let root = std::env::temp_dir().join("bardwidth-exclusion-fixture");
        let removed = root.join("Removed Game");
        let kept = root.join("Kept Game");
        let mut sensor = GameSensor::default();
        sensor.set_excluded_games(vec![DetectedGame {
            id: "steam:100".into(),
            name: "Removed Game".into(),
            executables: vec!["game.exe".into()],
            install_paths: vec![removed.clone()],
        }]);
        let image = |path| Executable {
            name: "game.exe".into(),
            path: Some(path),
            launch_directory: None,
        };
        sensor.focus(Some(Window { handle: 1, pid: 55 }), |_| {
            Some(image(kept.join("game.exe")))
        });
        assert!(sensor.select(TargetMode::Any, &[], true, true));
        sensor.focus(Some(Window { handle: 2, pid: 56 }), |_| {
            Some(image(removed.join("bin/game.exe")))
        });
        assert!(!sensor.select(TargetMode::Any, &[], true, true));
        sensor.focus(Some(Window { handle: 3, pid: 57 }), |_| {
            Some(image(root.join("Removed Game 2/game.exe")))
        });
        assert!(sensor.select(TargetMode::Any, &[], true, true));
        sensor.steam_id = Some(100);
        assert!(!sensor.select(TargetMode::Any, &[], true, true));
        sensor.steam_id = Some(200);
        assert!(sensor.select(TargetMode::Any, &[], true, true));
    }

    #[test]
    fn ignores_a_flash_but_reacts_to_sustained_movement() {
        let mut motion = Motion::default();
        for _ in 0..12 {
            motion.observe(solid(20));
        }
        assert_eq!(motion.level, Intensity::Low);
        for level in [255, 20, 20, 20] {
            assert_eq!(motion.observe(solid(level)), Intensity::Low);
        }
        for moved in [true, false, true, false] {
            motion.observe(patterned(moved));
        }
        assert_eq!(motion.level, Intensity::High);
        for _ in 0..8 {
            assert_eq!(motion.observe(solid(40)), Intensity::High);
        }
        for _ in 0..16 {
            motion.observe(solid(40));
        }
        assert_eq!(motion.level, Intensity::Low);
    }

    #[test]
    fn moderate_movement_stays_balanced() {
        let mut motion = Motion::default();
        for i in 0..20 {
            let frame = patterned(i % 2 == 0).map(|pixel| if pixel == 40 { 60 } else { 74 });
            assert_eq!(motion.observe(frame), Intensity::Balanced);
        }
    }

    #[test]
    fn global_lighting_does_not_look_like_camera_motion() {
        let mut motion = Motion::default();
        let base = patterned(true);
        for i in 0..20 {
            let brightness = if i % 2 == 0 { 36 } else { 0 };
            assert_ne!(
                motion.observe(base.map(|pixel| pixel + brightness)),
                Intensity::High
            );
        }
        assert_eq!(motion.activity, 0.);
    }

    #[test]
    fn missing_frames_do_not_look_like_quiet_gameplay_or_motion() {
        let now = Instant::now();
        let mut motion = Motion::default();
        for i in 0..5 {
            motion.sample(now + INTERVAL * i, Some(patterned(i % 2 == 0)));
        }
        assert_eq!(motion.level, Intensity::High);
        let activity = motion.activity;
        assert_eq!(motion.sample(now + INTERVAL * 5, None), None);
        assert_eq!(motion.level, Intensity::High);
        assert!(motion.previous.is_none());
        assert_eq!(
            motion.sample(now + INTERVAL * 6, Some(solid(100))),
            Some(Intensity::High)
        );
        assert_eq!(motion.activity, activity);
        assert_eq!(motion.sample(now + INTERVAL * 13, None), None);
        assert_eq!(motion.level, Intensity::Balanced);
    }

    #[test]
    fn text_capture_preserves_proportions_with_bounded_buffers() {
        for (width, height) in [
            (1920, 1080),
            (1440, 1080),
            (3440, 1440),
            (5120, 1440),
            (1080, 1920),
            (1440, 1440),
        ] {
            let [sample_width, sample_height] = text_sample_size(width, height);
            assert!(u32::from(sample_width) * u32::from(sample_height) <= 384 * 216);
            let aspect = width as f32 / height as f32;
            let captured = f32::from(sample_width) / f32::from(sample_height);
            assert!((1. - captured / aspect).abs() < 0.05);
        }
    }

    #[test]
    fn focused_text_capture_reads_original_corners_with_a_bounded_pixel_budget() {
        assert_eq!(
            text_sample_geometry(1440, 900, TextRegion::QueueBottom),
            ([720, 702, 720, 198], [640, 176]),
        );
        for (width, height) in [(640, 360), (1920, 1080), (3840, 2160), (1080, 1920)] {
            for region in [TextRegion::QueueBottom, TextRegion::QueueTop] {
                let ([left, top, w, h], [sample_w, sample_h]) =
                    text_sample_geometry(width, height, region);
                assert!(left + w <= width && top + h <= height);
                assert!(sample_w <= 640 && sample_h <= 216);
                assert!(u32::from(sample_w) <= w && u32::from(sample_h) <= h);
                let aspect = w as f32 / h as f32;
                let sampled = f32::from(sample_w) / f32::from(sample_h);
                assert!((1. - sampled / aspect).abs() < 0.02);
            }
        }
    }

    #[test]
    fn capture_gate_rejects_sparse_pixel_artifacts_and_keeps_a_dim_hud() {
        let mut pixels = [1; WIDTH * HEIGHT];
        pixels[5] = 255;
        assert!(!has_visible_pixels(pixels.len(), pixels.into_iter()));
        pixels[..10].fill(12);
        assert!(has_visible_pixels(pixels.len(), pixels.into_iter()));
    }

    #[test]
    fn normalizes_lists_paths_and_quoted_executable_names() {
        let input = r#""C:\Games\Racer.EXE"; racer, Arena 2
            D:/Games/Arena 2.EXE
            Test.Win64-Shipping.exe, .exe; ; "C:\Empty\", *.exe
            "ßeta.EXE"; ßETA"#;
        #[cfg(windows)]
        let expected = [
            "racer.exe",
            "arena 2.exe",
            "test.win64-shipping.exe",
            "ßeta.exe",
        ]
        .as_slice();
        #[cfg(not(windows))]
        let expected = [
            "racer.exe",
            "racer",
            "arena 2",
            "arena 2.exe",
            "test.win64-shipping.exe",
            "ßeta.exe",
            "ßeta",
        ]
        .as_slice();
        assert_eq!(normalize_targets(input), expected);
    }

    #[test]
    fn fullscreen_requires_client_coverage_on_each_edge_at_monitor_scale() {
        let left = [-2560, -360, 0, 1080];
        assert!(covers_monitor(left, left, 96));
        assert!(covers_monitor([-2561, -361, 1, 1081], left, 96));
        assert!(covers_monitor([-2557, -357, -3, 1077], left, 144));
        assert!(!covers_monitor([-2557, -357, -3, 1077], left, 96));
        assert!(!covers_monitor([-2560, -330, 0, 1080], left, 144));
        assert!(!covers_monitor([-2560, -360, 0, 1032], left, 144));
        assert!(!covers_monitor([0, 0, 1920, 1080], left, 144));
    }

    #[test]
    fn base_focus_is_separate_from_capture_and_following_another_app() {
        let mut sensor = GameSensor::default();
        let game = Window { handle: 1, pid: 8 };
        let targets = normalize_targets("Racer.exe; Other");
        sensor.focus(Some(game), |_| Some("Racer.EXE".into()));
        assert!(sensor.select(TargetMode::Selected, &targets, false, false));
        assert!(sensor.on_target());
        assert!(sensor.motion.previous.is_none());
        sensor.motion.observe(solid(40));
        sensor.focus(Some(game), |_| panic!("duplicate image query"));
        assert!(sensor.motion.previous.is_some());
        sensor.focus(Some(Window { handle: 2, ..game }), |_| {
            panic!("same process")
        });
        assert!(sensor.motion.previous.is_none());
        sensor.focus(Some(Window { handle: 3, pid: 9 }), |_| {
            Some("Browser.exe".into())
        });
        assert!(sensor.select(TargetMode::Selected, &targets, false, true));
        assert!(!sensor.on_target());
        assert_eq!(sensor.executable(), Some("Browser.exe"));
        assert!(!sensor.select(TargetMode::Selected, &targets, false, false));
        assert!(sensor.select(TargetMode::Any, &[], false, false));
        sensor.focus(None, |_| unreachable!());
        assert!(!sensor.select(TargetMode::Any, &[], false, true));
        assert!(!sensor.on_target());
        assert_eq!(sensor.sampled_window(), None);
        assert_eq!(sensor.display_name(), None);
    }

    #[test]
    fn leaving_fullscreen_and_disabling_reset_motion() {
        let mut sensor = GameSensor::default();
        let window = Window { handle: 1, pid: 1 };
        sensor.focus(Some(window), |_| None);
        assert!(sensor.select(TargetMode::Fullscreen, &[], true, false));
        assert!(sensor.on_target());
        assert_eq!(sensor.sampled_window(), Some(window));
        assert_eq!(sensor.executable(), None);
        assert_eq!(sensor.display_name(), Some("Active window"));
        sensor.motion.observe(solid(40));
        assert!(!sensor.select(TargetMode::Fullscreen, &[], false, false));
        assert!(!sensor.on_target());
        assert_eq!(sensor.sampled_window(), None);
        assert!(sensor.motion.previous.is_none());
        assert!(!sensor.select(TargetMode::Selected, &[], true, false));
        assert!(sensor.select(TargetMode::Any, &[], false, false));
        sensor.motion.observe(solid(40));
        sensor.last_poll = Some(Instant::now());
        assert_eq!(sensor.poll(false, TargetMode::Any, &[], true), None);
        assert!(sensor.motion.previous.is_none());
        assert!(!sensor.on_target());
    }

    #[test]
    fn visual_samples_are_consumed_once_and_expire_on_the_next_poll() {
        let mut sensor = GameSensor::default();
        sensor.set_visual_sampling(true);
        sensor.visual_sample = Some(RgbImage::new(1, 1));
        assert_eq!(sensor.take_visual_sample().unwrap().dimensions(), (1, 1));
        assert!(sensor.take_visual_sample().is_none());

        sensor.visual_sample = Some(RgbImage::new(1, 1));
        sensor.last_poll = Some(Instant::now());
        sensor.poll(true, TargetMode::Any, &[], false);
        assert!(sensor.visual_sampling);
        assert!(sensor.take_visual_sample().is_none());

        sensor.visual_sample = Some(RgbImage::new(1, 1));
        sensor.set_visual_sampling(false);
        assert!(sensor.take_visual_sample().is_none());
    }

    #[test]
    fn automatic_selects_known_games_and_resets_title_detection_with_focus() {
        let mut sensor = GameSensor::default();
        let mode = TargetMode::default();
        assert_eq!(mode, TargetMode::Automatic);
        let game = Window { handle: 1, pid: 7 };
        sensor.focus(Some(game), |_| Some("League of Legends.exe".into()));
        assert!(sensor.select(mode, &[], false, false));
        let emulator = Window { handle: 2, pid: 8 };
        sensor.focus(Some(emulator), |_| Some("Ryujinx.exe".into()));
        assert!(!sensor.select(mode, &[], false, false));
        sensor.observe_title(Some("Ryujinx - Pokémon Scarlet".into()));
        assert_eq!(sensor.title_genre(), GameGenre::TurnBased);
        assert!(sensor.select(mode, &[], false, false));
        sensor.focus(
            Some(Window {
                handle: 3,
                ..emulator
            }),
            |_| unreachable!(),
        );
        assert_eq!(sensor.title_genre(), GameGenre::Auto);
        assert!(!sensor.select(mode, &[], false, false));
        assert!(sensor.select(mode, &["ryujinx.exe".to_owned()], false, false));
        assert!(sensor.select(mode, &[], true, false));
    }

    #[test]
    fn league_client_is_followed_for_queue_text_without_treating_animation_as_gameplay() {
        let mut sensor = GameSensor::default();
        let client = Window {
            handle: 11,
            pid: 91,
        };
        sensor.focus(Some(client), |_| Some("LeagueClientUx.exe".into()));
        assert!(sensor.is_title_host());
        assert!(!sensor.select(TargetMode::Automatic, &[], false, false));
        sensor.observe_title(Some("League of Legends".into()));
        assert!(sensor.select(TargetMode::Automatic, &[], false, false));
        assert_eq!(sensor.title_genre(), GameGenre::Moba);
        assert!(sensor.requires_gameplay_cue());
        assert_eq!(sensor.display_name(), Some("League of Legends"));

        sensor.focus(
            Some(Window {
                handle: 12,
                pid: 92,
            }),
            |_| Some("League of Legends.exe".into()),
        );
        assert!(!sensor.requires_gameplay_cue());
        assert!(sensor.select(TargetMode::Automatic, &[], false, false));

        sensor.focus(
            Some(Window {
                handle: 13,
                pid: 93,
            }),
            |_| Some("RiotClientUx.exe".into()),
        );
        sensor.observe_title(Some("League of Legends".into()));
        assert!(!sensor.select(TargetMode::Automatic, &[], false, false));
    }

    #[test]
    fn selected_league_game_includes_recognized_matchmaking_clients_without_follow() {
        let targets =
            normalize_targets(r#""C:\Riot Games\League of Legends\Game\League of Legends.exe""#);
        let mut sensor = GameSensor::default();
        for (index, executable) in [
            "LeagueClient.exe",
            "LeagueClientUx.exe",
            "LeagueClientUxRender.exe",
            "leagueclientux",
        ]
        .into_iter()
        .enumerate()
        {
            sensor.focus(
                Some(Window {
                    handle: index + 1,
                    pid: index as u32 + 51,
                }),
                |_| Some(executable.into()),
            );
            assert!(!sensor.select(TargetMode::Selected, &targets, false, false));
            sensor.observe_title(Some("League of Legends".into()));
            assert!(sensor.select(TargetMode::Selected, &targets, false, false));
            assert!(sensor.on_target());
            assert!(sensor.requires_gameplay_cue());
            assert_eq!(sensor.initial_text_region(), TextRegion::QueueTop);
            assert!(!sensor.select(TargetMode::Selected, &["racer.exe".into()], false, false));
            assert!(!sensor.select(TargetMode::Fullscreen, &targets, false, false));
            sensor.observe_title(Some("League of Legends settings".into()));
            assert!(!sensor.select(TargetMode::Selected, &targets, false, false));
        }
        sensor.focus(Some(Window { handle: 9, pid: 61 }), |_| {
            Some("RiotClientUx.exe".into())
        });
        sensor.observe_title(Some("League of Legends".into()));
        assert!(!sensor.select(TargetMode::Selected, &targets, false, false));
    }

    #[test]
    fn selected_scanned_league_client_keeps_installation_exclusions() {
        let root = std::env::temp_dir().join("bardwidth-selected-league-fixture");
        let game = DetectedGame {
            id: "riot:league_of_legends".into(),
            name: "League of Legends".into(),
            executables: vec!["league of legends.exe".into()],
            install_paths: vec![root.clone()],
        };
        let targets = game.executables.clone();
        let mut sensor = GameSensor::default();
        sensor.set_detected_games(vec![game.clone()]);
        sensor.focus(Some(Window { handle: 1, pid: 41 }), |_| {
            Some(Executable {
                name: "LeagueClientUx.exe".into(),
                path: Some(root.join("LeagueClientUx.exe")),
                launch_directory: Some(root.clone()),
            })
        });
        sensor.observe_title(Some("League of Legends".into()));
        sensor.refresh_store();
        assert!(sensor.select(TargetMode::Selected, &targets, false, false));
        sensor.set_excluded_games(vec![game.clone()]);
        assert!(!sensor.select(TargetMode::Selected, &targets, false, false));
        assert!(!sensor.select(TargetMode::Selected, &targets, false, true));
        assert!(!sensor.on_target());

        let mut other_installation = game;
        other_installation.install_paths = vec![root.join("Other installation")];
        sensor.set_excluded_games(vec![other_installation]);
        assert!(sensor.select(TargetMode::Selected, &targets, false, false));
    }

    #[test]
    fn game_titles_do_not_make_desktop_apps_automatic_targets() {
        let mut sensor = GameSensor::default();
        let mode = TargetMode::Automatic;
        for (index, executable) in ["chrome.exe", "Discord.exe", "steamwebhelper"]
            .into_iter()
            .enumerate()
        {
            sensor.focus(
                Some(Window {
                    handle: index + 1,
                    pid: index as u32 + 1,
                }),
                |_| Some(executable.into()),
            );
            sensor.title_genre = GameGenre::infer_title("Sonic Racing CrossWorlds");
            assert_eq!(sensor.title_genre(), GameGenre::Racing);
            assert!(!sensor.select(mode, &[], false, false));
            assert!(sensor.select(mode, &[], false, true));
            assert!(!sensor.on_target());
            assert!(sensor.select(mode, &[executable.to_lowercase()], false, false));
        }
    }

    #[test]
    fn installed_title_fallback_rechecks_fullscreen_changes_on_the_same_window() {
        let now = Instant::now();
        let window = Window { handle: 1, pid: 8 };
        let mut sensor = GameSensor {
            steam: SteamLibrary::with_test_title("Counter-Strike 2", 730),
            ..Default::default()
        };
        sensor.focus(Some(window), |_| None);
        sensor.observe_title(Some("Counter-Strike 2".into()));
        sensor.last_title_poll = Some(now);
        sensor.refresh_steam(false, false, now);
        assert_eq!(sensor.steam_id, None);

        sensor.refresh_steam(false, true, now);
        assert_eq!(sensor.steam_id, Some(730));
        assert_eq!(sensor.window, Some(window));

        sensor.refresh_steam(false, false, now);
        assert_eq!(sensor.steam_id, None);
        assert!(!sensor.select(TargetMode::Automatic, &[], false, false));

        sensor.focus(Some(Window { handle: 2, pid: 9 }), |_| {
            Some("chrome.exe".into())
        });
        sensor.observe_title(Some("Counter-Strike 2".into()));
        sensor.last_title_poll = Some(now);
        sensor.refresh_steam(false, true, now);
        assert_eq!(sensor.steam_id, None);
    }

    #[test]
    fn steam_tool_markers_do_not_override_explicit_window_modes() {
        let now = Instant::now();
        let mut sensor = GameSensor {
            steam: SteamLibrary::with_test_title("Counter-Strike 2", 730),
            ..Default::default()
        };
        sensor.focus(Some(Window { handle: 1, pid: 8 }), |_| {
            Some("obs64.exe".into())
        });
        for id in [480, 769, 431_960, 1_325_860, 1_366_800, 1_905_180] {
            sensor.steam_marker = Some(id);
            sensor.refresh_steam(false, true, now);
            assert_eq!(sensor.steam_id, None);
            assert!(!sensor.select(TargetMode::Automatic, &[], false, false));
            assert!(sensor.select(TargetMode::Selected, &["obs64.exe".into()], false, false));
            assert!(sensor.select(TargetMode::Fullscreen, &[], true, false));
            sensor.refresh_steam(false, false, now);
        }
    }

    #[test]
    fn directly_installed_star_citizen_is_a_game_and_its_launcher_is_not() {
        for (exe, on_target) in [("StarCitizen.exe", true), ("RSI Launcher.exe", false)] {
            let mut sensor = GameSensor::default();
            sensor.focus(Some(Window { handle: 1, pid: 2 }), |_| Some(exe.into()));
            assert_eq!(
                sensor.select(TargetMode::Automatic, &[], false, false),
                on_target
            );
        }
    }

    #[test]
    fn a_game_change_inside_one_browser_window_resets_only_the_game_context() {
        let mut sensor = GameSensor::default();
        let window = Window { handle: 1, pid: 9 };
        sensor.focus(Some(window), |_| Some("chrome.exe".into()));
        sensor.observe_title(Some("Play Now! | Club Penguin Journey".into()));
        assert!(sensor.select(TargetMode::Automatic, &[], false, false));
        let active_epoch = sensor.content_epoch();
        assert_eq!(sensor.sampled_window(), Some(window));
        sensor.motion.observe(solid(40));

        sensor.observe_title(Some("Play Now! | Club Penguin Journey".into()));
        assert_eq!(sensor.content_epoch(), active_epoch);
        assert!(sensor.motion.previous.is_some());

        sensor.observe_title(Some("Club Penguin Journey Wiki".into()));
        assert_ne!(sensor.content_epoch(), active_epoch);
        assert!(sensor.motion.previous.is_none());
        assert!(!sensor.select(TargetMode::Automatic, &[], false, false));
        assert!(!sensor.on_target());
    }

    #[test]
    fn an_fps_counter_does_not_keep_resetting_the_emulator_context() {
        let mut sensor = GameSensor::default();
        sensor.focus(Some(Window { handle: 1, pid: 4 }), |_| {
            Some("melonds".into())
        });
        sensor.observe_title(Some("[59/60] melonDS 1.1".into()));
        assert!(sensor.select(TargetMode::Automatic, &[], false, false));
        let active_epoch = sensor.content_epoch();
        sensor.observe_title(Some("[60/60] melonDS 1.1".into()));
        assert_eq!(sensor.content_epoch(), active_epoch);
    }

    #[test]
    fn text_capture_is_on_demand_and_rate_limited() {
        let mut sensor = GameSensor::default();
        let game = Window { handle: 1, pid: 7 };
        sensor.focus(Some(game), |_| Some("Game.exe".into()));
        assert!(sensor.capture_text_sample().is_none());
        assert!(sensor.last_text_capture.is_none());
        sensor.select(TargetMode::Selected, &[], false, true);
        let _ = sensor.capture_text_sample();
        let submitted = sensor.last_text_capture.unwrap();
        assert!(sensor.capture_text_sample().is_none());
        assert_eq!(sensor.last_text_capture, Some(submitted));
    }
}
