//! Bardwidth 0.9.0 | Foreground motion and optional visual samples.

use crate::profile::GameGenre;
use image::RgbImage;
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

const INTERVAL: Duration = Duration::from_millis(250);
const TEXT_INTERVAL: Duration = Duration::from_millis(1_250);
const TITLE_INTERVAL: Duration = Duration::from_secs(1);
const WIDTH: usize = 64;
const HEIGHT: usize = 36;
type Frame = [u8; WIDTH * HEIGHT];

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
    activity: f32,
    level: Intensity,
    pending: Intensity,
    consecutive: u8,
}

impl Motion {
    fn observe(&mut self, frame: Frame) -> Intensity {
        let Some(previous) = self.previous.replace(frame) else {
            return self.level;
        };

        // Ignore slight changes in brightness and cap each pixel's influence.
        let change: u32 = frame
            .iter()
            .zip(previous)
            .map(|(a, b)| a.abs_diff(b).saturating_sub(8).min(32) as u32)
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

#[derive(Default)]
pub struct GameSensor {
    window: Option<Window>,
    name: Option<String>,
    name_key: Option<String>,
    executable_genre: GameGenre,
    title: Option<String>,
    title_genre: GameGenre,
    last_title_poll: Option<Instant>,
    on_target: bool,
    sampling_allowed: bool,
    last_poll: Option<Instant>,
    last_text_capture: Option<Instant>,
    motion: Motion,
    capture: platform::Capture,
    visual_sampling: bool,
    visual_sample: Option<RgbImage>,
}

impl GameSensor {
    /// The base selection applies even when the display blocks pixel capture.
    pub fn on_target(&self) -> bool {
        self.on_target
    }

    pub fn executable(&self) -> Option<&str> {
        self.name.as_deref()
    }

    pub fn display_name(&self) -> Option<&str> {
        self.name
            .as_deref()
            .or(self.title.as_deref())
            .or(self.window.map(|_| "Active window"))
    }

    /// Keep a real window identity even when the operating system withholds its executable.
    pub(crate) fn sampled_window(&self) -> Option<Window> {
        self.window.filter(|_| self.sampling_allowed)
    }

    /// Read the current title on demand for profiles that share an executable.
    pub fn foreground_title(&self) -> Option<String> {
        platform::title(self.window?)
    }

    pub fn title_genre(&self) -> GameGenre {
        self.title_genre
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

    /// Capture a larger client-area sample for text recognition after an eligible poll.
    pub fn capture_text_sample(&mut self) -> Option<RgbImage> {
        if !self.sampling_allowed {
            return None;
        }
        let window = self.window?;
        let now = Instant::now();
        if self
            .last_text_capture
            .is_some_and(|last| now.saturating_duration_since(last) < TEXT_INTERVAL)
        {
            return None;
        }
        self.last_text_capture = Some(now);
        self.capture.text_sample(window)
    }

    fn focus(&mut self, window: Option<Window>, lookup: impl FnOnce(u32) -> Option<String>) {
        if window == self.window {
            return;
        }
        let pid = window.map(|w| w.pid);
        if pid != self.window.map(|w| w.pid) || (cfg!(target_os = "linux") && pid == Some(0)) {
            self.name = pid.and_then(lookup);
            self.name_key = self.name.as_ref().map(|name| name.to_lowercase());
            self.executable_genre = self
                .name
                .as_deref()
                .map_or(GameGenre::Auto, GameGenre::infer);
        }
        self.window = window;
        self.title = None;
        self.title_genre = GameGenre::Auto;
        self.last_title_poll = None;
        self.last_text_capture = None;
        self.motion = Motion::default();
    }

    fn title_can_establish_game(&self) -> bool {
        let Some(name) = self.name_key.as_deref() else {
            return false;
        };
        let stem = name.strip_suffix(".exe").unwrap_or(name);
        // Titles alone can be browser tabs or library pages. Standalone emulators
        // are the windowed hosts where a title identifies the running game.
        matches!(
            stem,
            "cemu"
                | "citra"
                | "citra-qt"
                | "dolphin-emu"
                | "melonds"
                | "pcsx2"
                | "pcsx2-qt"
                | "retroarch"
                | "rpcs3"
                | "ryujinx"
                | "yuzu"
        ) || (cfg!(windows) && stem == "dolphin")
    }

    fn refresh_title_genre(&mut self, now: Instant) {
        if self.window.is_none()
            || self.executable_genre != GameGenre::Auto
            || self
                .last_title_poll
                .is_some_and(|last| now.saturating_duration_since(last) < TITLE_INTERVAL)
        {
            return;
        }
        self.last_title_poll = Some(now);
        self.title = self
            .foreground_title()
            .filter(|title| !title.trim().is_empty());
        self.title_genre = self
            .title
            .as_deref()
            .map_or(GameGenre::Auto, GameGenre::infer_title);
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
            })
        };
        self.on_target = self.window.is_some()
            && match mode {
                TargetMode::Automatic => {
                    fullscreen
                        || listed()
                        || self.executable_genre != GameGenre::Auto
                        || (self.title_can_establish_game() && self.title_genre != GameGenre::Auto)
                }
                TargetMode::Fullscreen => fullscreen,
                TargetMode::Selected => listed(),
                TargetMode::Any => true,
            };
        self.sampling_allowed = self.on_target || (follow && self.window.is_some());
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
        if !enabled {
            if self.last_poll.is_some() {
                *self = Self::default();
            }
            return None;
        }
        let now = Instant::now();
        if let Some(last) = self.last_poll {
            let gap = now.duration_since(last);
            if gap < INTERVAL {
                return self.motion.previous.as_ref().map(|_| self.motion.level);
            }
            if gap > Duration::from_secs(2) {
                *self = Self {
                    visual_sampling: self.visual_sampling,
                    ..Self::default()
                };
            }
        }
        self.last_poll = Some(now);

        self.focus(platform::foreground(), platform::executable);
        if mode == TargetMode::Automatic && self.title_can_establish_game() {
            self.refresh_title_genre(now);
        }
        let fullscreen = matches!(mode, TargetMode::Automatic | TargetMode::Fullscreen)
            && self.window.is_some_and(platform::fullscreen);
        if !self.select(mode, targets, fullscreen, follow) {
            return None;
        }
        if self.on_target || self.name.is_none() {
            self.refresh_title_genre(now);
        }
        let (frame, visual) = self.capture.sample(self.window?, self.visual_sampling);
        self.visual_sample = visual;
        match frame {
            Some(frame) => Some(self.motion.observe(frame)),
            None => {
                self.motion = Motion::default();
                None
            }
        }
    }
}

#[cfg(windows)]
mod platform {
    use super::{Frame, HEIGHT, RgbImage, WIDTH, Window, covers_monitor};
    use crate::cue::{FRAME_HEIGHT, FRAME_WIDTH};
    use std::{mem, ptr, ptr::NonNull};
    use windows_sys::Win32::{
        Foundation::{CloseHandle, HWND, POINT, RECT},
        Graphics::Gdi::{
            BI_RGB, BITMAPINFO, BITMAPINFOHEADER, COLORONCOLOR, ClientToScreen, CreateCompatibleDC,
            CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, GdiFlush, GetDC,
            GetMonitorInfoW, HALFTONE, HBITMAP, HDC, HGDIOBJ, MONITOR_DEFAULTTONULL, MONITORINFO,
            MonitorFromWindow, ReleaseDC, SRCCOPY, SelectObject, SetBrushOrgEx, SetStretchBltMode,
            StretchBlt,
        },
        System::Threading::{
            OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
        },
        UI::HiDpi::{
            DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForWindow,
            SetThreadDpiAwarenessContext,
        },
        UI::WindowsAndMessaging::{
            GetClientRect, GetDesktopWindow, GetForegroundWindow, GetShellWindow, GetWindowTextW,
            GetWindowThreadProcessId, IsIconic, IsWindowVisible,
        },
    };

    const TEXT_WIDTH: u32 = 384;
    const TEXT_HEIGHT: u32 = 216;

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

    pub(super) fn executable(pid: u32) -> Option<String> {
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
        let full = String::from_utf16_lossy(&path[..len as usize]);
        full.rsplit('\\').next().map(str::to_owned)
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
                if StretchBlt(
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
            let Some([client_width, client_height]) = Self::client_size(hwnd) else {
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
            .map(|pixels| {
                std::array::from_fn(|i| {
                    let [b, g, r, _] = pixels[i].to_le_bytes();
                    ((29 * b as u32 + 150 * g as u32 + 77 * r as u32) >> 8) as u8
                })
            })
            // Some exclusive fullscreen surfaces return only black.
            .filter(|gray: &Frame| gray.iter().any(|&pixel| pixel > 3));
            let visual = if visual_sampling {
                Self::rgb(
                    &mut self.visual,
                    src.handle,
                    FRAME_WIDTH,
                    FRAME_HEIGHT,
                    [client_width, client_height],
                )
            } else {
                None
            };
            // Discard a sample if the foreground changed while the copy was in progress.
            if unsafe { GetForegroundWindow() } != hwnd {
                return (None, None);
            }
            (motion, visual)
        }

        pub(super) fn text_sample(&mut self, window: Window) -> Option<RgbImage> {
            let hwnd = window.handle as HWND;
            self.focus(window);
            let bounds = Self::client_size(hwnd)?;
            let src = ClientDc::open(hwnd)?;
            let image = Self::rgb(&mut self.text, src.handle, TEXT_WIDTH, TEXT_HEIGHT, bounds)?;
            (unsafe { GetForegroundWindow() } == hwnd).then_some(image)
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

        fn client_size(hwnd: HWND) -> Option<[i32; 2]> {
            let mut rect: RECT = unsafe { mem::zeroed() };
            let visible =
                unsafe { GetForegroundWindow() == hwnd && GetClientRect(hwnd, &mut rect) != 0 };
            (visible && rect.right >= 320 && rect.bottom >= 180)
                .then_some([rect.right, rect.bottom])
        }

        fn rgb(
            surface: &mut Option<Surface>,
            src: HDC,
            width: u32,
            height: u32,
            client_size: [i32; 2],
        ) -> Option<RgbImage> {
            let [client_width, client_height] = client_size;
            let bounds = [0, 0, client_width, client_height];
            let pixels = Self::pixels(surface, src, width, height, true, bounds)
                .filter(|pixels| pixels.iter().any(|&pixel| pixel & 0x00fc_fcfc != 0))?;
            let mut rgb = Vec::with_capacity(pixels.len() * 3);
            for &pixel in pixels {
                let [b, g, r, _] = pixel.to_le_bytes();
                rgb.extend_from_slice(&[r, g, b]);
            }
            RgbImage::from_raw(width, height, rgb)
        }

        fn pixels(
            surface: &mut Option<Surface>,
            src: HDC,
            width: u32,
            height: u32,
            average: bool,
            bounds: [i32; 4],
        ) -> Option<&[u32]> {
            if surface.is_none() {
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
    use super::{Frame, RgbImage, Window};

    #[derive(Default)]
    pub(super) struct Capture {}

    pub(super) fn foreground() -> Option<Window> {
        None
    }
    pub(super) fn title(_: Window) -> Option<String> {
        None
    }
    pub(super) fn executable(_: u32) -> Option<String> {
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

        pub(super) fn text_sample(&mut self, _: Window) -> Option<RgbImage> {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(level: u8) -> Frame {
        [level; WIDTH * HEIGHT]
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
        for level in [170, 40, 170, 40] {
            motion.observe(solid(level));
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
            let frame = solid(if i % 2 == 0 { 60 } else { 74 });
            assert_eq!(motion.observe(frame), Intensity::Balanced);
        }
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
        sensor.title_genre = GameGenre::TurnBased;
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
