//! Bardwidth v0.16.0 | Local controller activity for optional inactivity pauses.

use super::Snapshot;
use std::time::{Duration, Instant};

#[derive(Default)]
struct Activity {
    last_active: Option<Instant>,
}

impl Activity {
    fn apply(&mut self, active: bool, now: Instant, keyboard_idle: Option<u64>) -> Option<u64> {
        if active {
            self.last_active = Some(now);
        }
        let controller_idle = self
            .last_active
            .map(|last| now.saturating_duration_since(last).as_secs());
        match (keyboard_idle, controller_idle) {
            (Some(keyboard), Some(controller)) => Some(keyboard.min(controller)),
            // Recent controller input proves activity even when desktop idle reporting is unavailable.
            (None, Some(controller)) if controller < 2 => Some(controller),
            (keyboard, _) => keyboard,
        }
    }
}

pub(super) struct Watcher {
    activity: Activity,
    platform: Platform,
}

impl Watcher {
    pub(super) fn new() -> Self {
        Self {
            activity: Activity::default(),
            platform: Platform::default(),
        }
    }

    pub(super) fn observe(&mut self, snapshot: &mut Snapshot, now: Instant) {
        let (active, status) = self.platform.observe(now);
        snapshot.idle_seconds = self.activity.apply(active, now, snapshot.idle_seconds);
        snapshot.controller_status = status;
    }
}

#[cfg(windows)]
#[derive(Default)]
struct Platform {
    connected: [bool; 4],
    last_probe: Option<Instant>,
}

#[cfg(windows)]
impl Platform {
    fn observe(&mut self, now: Instant) -> (bool, String) {
        use windows_sys::Win32::UI::Input::XboxController::{
            XINPUT_GAMEPAD_LEFT_THUMB_DEADZONE, XINPUT_GAMEPAD_RIGHT_THUMB_DEADZONE,
            XINPUT_GAMEPAD_TRIGGER_THRESHOLD, XINPUT_STATE, XInputGetState,
        };
        let probe = self
            .last_probe
            .is_none_or(|last| now.saturating_duration_since(last) >= Duration::from_secs(3));
        if probe {
            self.last_probe = Some(now);
        }
        let mut active = false;
        for (index, connected) in self.connected.iter_mut().enumerate() {
            if !probe && !*connected {
                continue;
            }
            let mut state: XINPUT_STATE = unsafe { std::mem::zeroed() };
            *connected = unsafe { XInputGetState(index as u32, &mut state) == 0 };
            if !*connected {
                continue;
            }
            let gamepad = state.Gamepad;
            active |= gamepad.wButtons != 0
                || gamepad.bLeftTrigger > XINPUT_GAMEPAD_TRIGGER_THRESHOLD as u8
                || gamepad.bRightTrigger > XINPUT_GAMEPAD_TRIGGER_THRESHOLD as u8
                || stick_active(
                    gamepad.sThumbLX,
                    gamepad.sThumbLY,
                    i32::from(XINPUT_GAMEPAD_LEFT_THUMB_DEADZONE),
                )
                || stick_active(
                    gamepad.sThumbRX,
                    gamepad.sThumbRY,
                    i32::from(XINPUT_GAMEPAD_RIGHT_THUMB_DEADZONE),
                );
        }
        let connected = self.connected.iter().filter(|value| **value).count();
        (
            active,
            if connected > 0 {
                format!("Controller activity uses {connected} connected XInput controller(s).")
            } else {
                "No XInput controller detected. Other controller APIs cannot prevent an idle pause."
                    .into()
            },
        )
    }
}

#[cfg(any(windows, test))]
fn stick_active(x: i16, y: i16, deadzone: i32) -> bool {
    let x = i64::from(x);
    let y = i64::from(y);
    x * x + y * y > i64::from(deadzone) * i64::from(deadzone)
}

#[cfg(target_os = "linux")]
#[derive(Default)]
struct Platform {
    devices: std::collections::HashMap<std::path::PathBuf, Joystick>,
    last_scan: Option<Instant>,
    unavailable: bool,
}

#[cfg(target_os = "linux")]
struct Joystick {
    file: std::fs::File,
    state: JoystickState,
}

#[cfg(any(target_os = "linux", test))]
#[derive(Default)]
struct JoystickState {
    buttons: [bool; 32],
    axes: [Option<(i16, i16)>; 32],
}

#[cfg(any(target_os = "linux", test))]
impl JoystickState {
    fn event(&mut self, bytes: [u8; 8]) -> bool {
        let value = i16::from_ne_bytes([bytes[4], bytes[5]]);
        let initial = bytes[6] & 0x80 != 0;
        let kind = bytes[6] & 0x7f;
        let index = usize::from(bytes[7]);
        if index >= 32 {
            return false;
        }
        match kind {
            1 => {
                self.buttons[index] = value != 0;
                !initial && value != 0
            }
            2 => {
                let (baseline, previous) = self.axes[index].unwrap_or((value, value));
                self.axes[index] = Some((baseline, value));
                !initial && (i32::from(value) - i32::from(previous)).abs() > 4096
            }
            _ => false,
        }
    }

    fn held(&self) -> bool {
        self.buttons.iter().any(|button| *button)
            || self
                .axes
                .iter()
                .flatten()
                .any(|(baseline, value)| (i32::from(*value) - i32::from(*baseline)).abs() > 8192)
    }
}

#[cfg(target_os = "linux")]
impl Platform {
    fn scan(&mut self, now: Instant) {
        use std::os::unix::fs::{FileTypeExt, OpenOptionsExt};
        if self
            .last_scan
            .is_some_and(|last| now.saturating_duration_since(last) < Duration::from_secs(3))
        {
            return;
        }
        self.last_scan = Some(now);
        self.unavailable = false;
        let Ok(entries) = std::fs::read_dir("/dev/input") else {
            self.unavailable = true;
            self.devices.clear();
            return;
        };
        let paths: std::collections::HashSet<_> = entries
            .filter_map(Result::ok)
            .take(256)
            .filter_map(|entry| {
                let name = entry.file_name();
                let suffix = name.to_str()?.strip_prefix("js")?;
                (!suffix.is_empty() && suffix.bytes().all(|byte| byte.is_ascii_digit()))
                    .then(|| entry.path())
            })
            .take(16)
            .collect();
        self.devices.retain(|path, _| paths.contains(path));
        for path in paths {
            if self.devices.contains_key(&path) {
                continue;
            }
            let file = std::fs::OpenOptions::new()
                .read(true)
                .custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW)
                .open(&path);
            match file {
                Ok(file)
                    if file
                        .metadata()
                        .is_ok_and(|meta| meta.file_type().is_char_device()) =>
                {
                    self.devices.insert(
                        path,
                        Joystick {
                            file,
                            state: JoystickState::default(),
                        },
                    );
                }
                _ => self.unavailable = true,
            }
        }
    }

    fn observe(&mut self, now: Instant) -> (bool, String) {
        use std::io::Read;
        self.scan(now);
        let mut active = false;
        self.devices.retain(|_, joystick| {
            let mut bytes = [0_u8; 512];
            for _ in 0..4 {
                match joystick.file.read(&mut bytes) {
                    Ok(0) => return false,
                    Ok(count) if count % 8 == 0 => {
                        for event in bytes[..count].as_chunks::<8>().0 {
                            active |= joystick.state.event(*event);
                        }
                    }
                    Ok(_) => return false,
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => break,
                    Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(_) => return false,
                }
            }
            active |= joystick.state.held();
            true
        });
        let status = if self.devices.is_empty() {
            if self.unavailable {
                "Controller activity is unavailable. Desktop idle timing may omit controller input."
                    .into()
            } else {
                "No readable Linux joystick detected. Unsupported controllers cannot prevent an idle pause.".into()
            }
        } else {
            format!(
                "Controller activity uses {} readable Linux joystick device(s).",
                self.devices.len()
            )
        };
        (active, status)
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
#[derive(Default)]
struct Platform;

#[cfg(not(any(windows, target_os = "linux")))]
impl Platform {
    fn observe(&mut self, _: Instant) -> (bool, String) {
        (
            false,
            "Controller activity is unavailable on this platform.".into(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn controller_activity_delays_inactivity_without_fabricating_desktop_idle() {
        let now = Instant::now();
        let mut activity = Activity::default();
        assert_eq!(activity.apply(false, now, Some(300)), Some(300));
        assert_eq!(activity.apply(true, now, Some(300)), Some(0));
        assert_eq!(
            activity.apply(false, now + Duration::from_secs(10), Some(310)),
            Some(10)
        );
        assert_eq!(
            activity.apply(false, now + Duration::from_secs(10), None),
            None
        );
        assert_eq!(
            activity.apply(true, now + Duration::from_secs(11), None),
            Some(0)
        );
    }

    #[test]
    fn xinput_dead_zone_rejects_drift_but_accepts_meaningful_diagonal_input() {
        assert!(!stick_active(100, -100, 7849));
        assert!(!stick_active(7849, 0, 7849));
        assert!(stick_active(6000, 6000, 7849));
        assert!(stick_active(i16::MIN, i16::MAX, 8689));
    }

    fn event(value: i16, kind: u8, index: u8) -> [u8; 8] {
        let bytes = value.to_ne_bytes();
        [0, 0, 0, 0, bytes[0], bytes[1], kind, index]
    }

    #[test]
    fn joystick_initial_trigger_rest_and_drift_do_not_fake_activity() {
        let mut joystick = JoystickState::default();
        assert!(!joystick.event(event(i16::MIN, 0x82, 2)));
        assert!(!joystick.event(event(0, 0x82, 0)));
        assert!(!joystick.event(event(500, 2, 0)));
        assert!(!joystick.held());
        assert!(joystick.event(event(16000, 2, 0)));
        assert!(joystick.held());
        assert!(joystick.event(event(0, 2, 0)));
        assert!(!joystick.held());
        assert!(joystick.event(event(1, 1, 0)));
        assert!(joystick.held());
        assert!(!joystick.event(event(0, 1, 0)));
        assert!(!joystick.held());
    }
}
