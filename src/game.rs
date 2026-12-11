//! Bardwidth 0.1.0 · Foreground motion, sampled at most four times a second.

use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

const INTERVAL: Duration = Duration::from_millis(250);
const WIDTH: usize = 64;
const HEIGHT: usize = 36;
type Frame = [u8; WIDTH * HEIGHT];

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

#[derive(Clone, Copy, PartialEq, Eq)]
struct Window {
    handle: usize,
    pid: u32,
}

#[derive(Default)]
pub struct GameSensor {
    target: String,
    window: Option<Window>,
    name: Option<String>,
    last_poll: Option<Instant>,
    motion: Motion,
}

fn executable_stem(name: &str) -> &str {
    let name = name.trim().rsplit(['/', '\\']).next().unwrap_or_default();
    match name.rsplit_once('.') {
        Some((stem, ext)) if ext.eq_ignore_ascii_case("exe") => stem,
        _ => name,
    }
}

impl GameSensor {
    /// Leave blank to follow any eligible foreground application.
    pub fn set_target(&mut self, name: &str) {
        let target = executable_stem(name);
        if !self.target.eq_ignore_ascii_case(target) {
            self.target = target.to_owned();
            self.reset();
        }
    }

    pub fn foreground(&self) -> Option<&str> {
        self.name.as_deref()
    }

    pub fn activity(&self) -> f32 {
        self.motion.activity
    }

    fn reset(&mut self) {
        self.window = None;
        self.name = None;
        self.motion = Motion::default();
    }

    /// Returns no signal for an unreadable, unmatched or inactive window.
    pub fn poll(&mut self, enabled: bool) -> Option<Intensity> {
        if !enabled {
            if self.last_poll.take().is_some() {
                self.reset();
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
                self.reset();
            }
        }
        self.last_poll = Some(now);

        let current = platform::foreground();
        if self.window != current {
            self.reset();
            self.window = current;
            self.name = current.and_then(|window| platform::executable(window.pid));
        }
        let window = current?;
        let name = self.name.as_deref()?;
        if !self.target.is_empty() && !self.target.eq_ignore_ascii_case(executable_stem(name)) {
            return None;
        }
        let Some(frame) = platform::capture(window) else {
            self.motion = Motion::default();
            return None;
        };
        Some(self.motion.observe(frame))
    }
}

#[cfg(windows)]
mod platform {
    use super::{Frame, HEIGHT, WIDTH, Window};
    use std::{mem, ptr};
    use windows_sys::Win32::{
        Foundation::{CloseHandle, HWND, RECT},
        Graphics::Gdi::{
            BI_RGB, BITMAPINFO, BITMAPINFOHEADER, COLORONCOLOR, CreateCompatibleDC,
            CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, GdiFlush, GetDC, ReleaseDC,
            SRCCOPY, SelectObject, SetStretchBltMode, StretchBlt,
        },
        System::Threading::{
            OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
        },
        UI::WindowsAndMessaging::{
            GetClientRect, GetDesktopWindow, GetForegroundWindow, GetShellWindow,
            GetWindowThreadProcessId, IsIconic, IsWindowVisible,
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

    pub(super) fn capture(window: Window) -> Option<Frame> {
        // Each DC and bitmap stays on this thread for the duration of the call.
        unsafe {
            let hwnd = window.handle as HWND;
            let mut rect: RECT = mem::zeroed();
            if GetClientRect(hwnd, &mut rect) == 0 || rect.right < 320 || rect.bottom < 180 {
                return None;
            }
            let src = GetDC(hwnd);
            if src.is_null() {
                return None;
            }
            let dest = CreateCompatibleDC(src);
            if dest.is_null() {
                ReleaseDC(hwnd, src);
                return None;
            }

            let mut info: BITMAPINFO = mem::zeroed();
            info.bmiHeader.biSize = mem::size_of::<BITMAPINFOHEADER>() as u32;
            info.bmiHeader.biWidth = WIDTH as i32;
            info.bmiHeader.biHeight = -(HEIGHT as i32);
            info.bmiHeader.biPlanes = 1;
            info.bmiHeader.biBitCount = 32;
            info.bmiHeader.biCompression = BI_RGB;
            let mut bits = ptr::null_mut();
            let bitmap =
                CreateDIBSection(src, &info, DIB_RGB_COLORS, &mut bits, ptr::null_mut(), 0);
            let mut frame = None;
            if !bitmap.is_null() {
                let previous = SelectObject(dest, bitmap);
                if !previous.is_null() {
                    let width = (rect.right / 2).min(640);
                    let height = (rect.bottom / 2).min(360);
                    if !bits.is_null()
                        && SetStretchBltMode(dest, COLORONCOLOR) != 0
                        && GetForegroundWindow() == hwnd
                        && StretchBlt(
                            dest,
                            0,
                            0,
                            WIDTH as i32,
                            HEIGHT as i32,
                            src,
                            (rect.right - width) / 2,
                            (rect.bottom - height) / 2,
                            width,
                            height,
                            SRCCOPY,
                        ) != 0
                        && GdiFlush() != 0
                    {
                        // The 32-bit DIB has WIDTH * 4 bytes per aligned row.
                        let pixels = std::slice::from_raw_parts(bits.cast::<u32>(), WIDTH * HEIGHT);
                        let gray: Frame = std::array::from_fn(|i| {
                            let [b, g, r, _] = pixels[i].to_le_bytes();
                            ((29 * b as u32 + 150 * g as u32 + 77 * r as u32) >> 8) as u8
                        });
                        // Some exclusive fullscreen surfaces return only black.
                        if gray.iter().any(|&pixel| pixel > 3) {
                            frame = Some(gray);
                        }
                    }
                    SelectObject(dest, previous);
                }
                DeleteObject(bitmap);
            }
            DeleteDC(dest);
            ReleaseDC(hwnd, src);
            frame
        }
    }
}

#[cfg(not(windows))]
mod platform {
    use super::{Frame, Window};

    pub(super) fn foreground() -> Option<Window> {
        None
    }
    pub(super) fn executable(_: u32) -> Option<String> {
        None
    }
    pub(super) fn capture(_: Window) -> Option<Frame> {
        None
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
    fn changing_targets_or_disabling_discards_the_previous_frame() {
        let mut sensor = GameSensor::default();
        sensor.set_target(r"C:\Games\Racer.EXE");
        sensor.motion.observe(solid(40));
        sensor.set_target("racer");
        assert!(sensor.motion.previous.is_some());
        sensor.set_target("other.exe");
        assert!(sensor.motion.previous.is_none());
        sensor.motion.observe(solid(40));
        sensor.last_poll = Some(Instant::now());
        assert_eq!(sensor.poll(false), None);
        assert!(sensor.motion.previous.is_none());
    }
}
