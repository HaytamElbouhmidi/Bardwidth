//! Bardwidth v0.15.0 | WASAPI level meters and native desktop session events.

use super::Snapshot;
use ::windows::Win32::Devices::Properties::DEVPKEY_Device_FriendlyName;
use ::windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use ::windows::Win32::Media::Audio::Endpoints::{IAudioEndpointVolume, IAudioMeterInformation};
use ::windows::Win32::Media::Audio::{
    AudioSessionStateActive, DEVICE_STATE_ACTIVE, IAudioSessionControl2, IAudioSessionManager2,
    IAudioVolumeDuckNotification, IAudioVolumeDuckNotification_Impl, IMMDevice,
    IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator, eCommunications, eConsole,
    eRender,
};
use ::windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
    CoUninitialize, STGM_READ,
};
use ::windows::Win32::System::LibraryLoader::GetModuleHandleW;
use ::windows::Win32::System::Power::{
    HPOWERNOTIFY, RegisterSuspendResumeNotification, UnregisterSuspendResumeNotification,
};
use ::windows::Win32::System::RemoteDesktop::{
    WTS_CURRENT_SERVER_HANDLE, WTS_CURRENT_SESSION, WTS_SESSIONSTATE_LOCK, WTS_SESSIONSTATE_UNLOCK,
    WTSFreeMemory, WTSINFOEXW, WTSQuerySessionInformationW, WTSSessionInfoEx,
};
use ::windows::Win32::System::SystemInformation::GetTickCount;
use ::windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use ::windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DEVICE_NOTIFY_WINDOW_HANDLE, DefWindowProcW, DestroyWindow, DispatchMessageW,
    MSG, PBT_APMRESUMEAUTOMATIC, PBT_APMSUSPEND, PM_REMOVE, PeekMessageW, RegisterClassW,
    WINDOW_EX_STYLE, WINDOW_STYLE, WM_POWERBROADCAST, WNDCLASSW,
};
use ::windows::core::{BSTR, Interface, PCWSTR, PWSTR, Result as WinResult, implement, w};
use std::cell::Cell;
use std::sync::Arc;
use std::sync::atomic::{AtomicI32, Ordering::Relaxed};
use std::time::{Duration, Instant};

const PEAK_THRESHOLD: f32 = 0.000_03;
const ENDPOINT_REFRESH: Duration = Duration::from_secs(2);

struct ComApartment(bool);

impl ComApartment {
    fn new() -> Self {
        // A successful call, including S_FALSE, owns one matching uninitialization.
        Self(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).is_ok() })
    }
}

impl Drop for ComApartment {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() };
        }
    }
}

fn enumerator() -> WinResult<IMMDeviceEnumerator> {
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
}

fn endpoint_id(device: &IMMDevice) -> WinResult<String> {
    unsafe {
        let value = device.GetId()?;
        let result = value.to_string();
        CoTaskMemFree(Some(value.0.cast()));
        Ok(result?)
    }
}

fn endpoint_name(device: &IMMDevice) -> WinResult<String> {
    unsafe {
        let properties = device.OpenPropertyStore(STGM_READ)?;
        let value = properties.GetValue(&DEVPKEY_Device_FriendlyName as *const _ as *const _)?;
        Ok(BSTR::try_from(&value)?.to_string())
    }
}

pub(crate) fn output_endpoints() -> Result<Vec<(String, String)>, String> {
    let _apartment = ComApartment::new();
    let read = || -> WinResult<Vec<(String, String)>> {
        unsafe {
            let devices = enumerator()?.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
            let mut outputs = Vec::new();
            for index in 0..devices.GetCount()?.min(128) {
                let device = devices.Item(index)?;
                outputs.push((endpoint_id(&device)?, endpoint_name(&device)?));
            }
            Ok(outputs)
        }
    };
    read().map_err(|error| format!("Windows playback devices are unavailable. {error}"))
}

pub(crate) fn default_output_id() -> Option<String> {
    let _apartment = ComApartment::new();
    unsafe {
        enumerator()
            .ok()?
            .GetDefaultAudioEndpoint(eRender, eConsole)
            .ok()
            .and_then(|device| endpoint_id(&device).ok())
    }
}

#[implement(IAudioVolumeDuckNotification)]
struct DuckEvents {
    count: Arc<AtomicI32>,
}

#[allow(non_snake_case)]
impl IAudioVolumeDuckNotification_Impl for DuckEvents {
    fn OnVolumeDuckNotification(&self, _: &PCWSTR, count: u32) -> WinResult<()> {
        self.count.store(count.min(i32::MAX as u32) as i32, Relaxed);
        Ok(())
    }

    fn OnVolumeUnduckNotification(&self, _: &PCWSTR) -> WinResult<()> {
        self.count.store(0, Relaxed);
        Ok(())
    }
}

struct DuckRegistration {
    id: String,
    manager: IAudioSessionManager2,
    callback: IAudioVolumeDuckNotification,
    count: Arc<AtomicI32>,
}

impl DuckRegistration {
    fn new(device: &IMMDevice) -> WinResult<Self> {
        let count = Arc::new(AtomicI32::new(-1));
        let callback: IAudioVolumeDuckNotification = DuckEvents {
            count: count.clone(),
        }
        .into();
        unsafe {
            let manager: IAudioSessionManager2 = device.Activate(CLSCTX_ALL, None)?;
            manager.RegisterDuckNotification(PCWSTR::null(), &callback)?;
            Ok(Self {
                id: endpoint_id(device)?,
                manager,
                callback,
                count,
            })
        }
    }

    fn active(&self) -> Option<bool> {
        let count = self.count.load(Relaxed);
        (count >= 0).then_some(count > 0)
    }
}

impl Drop for DuckRegistration {
    fn drop(&mut self) {
        let _ = unsafe { self.manager.UnregisterDuckNotification(&self.callback) };
    }
}

#[derive(Clone, Copy, Default)]
struct PowerEvents {
    suspended: bool,
    suspend_generation: u64,
    resume_generation: u64,
}

thread_local! {
    static POWER: Cell<PowerEvents> = Cell::new(PowerEvents::default());
}

unsafe extern "system" fn window_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message == WM_POWERBROADCAST {
        POWER.with(|cell| {
            let mut events = cell.get();
            match wparam.0 as u32 {
                PBT_APMSUSPEND => {
                    events.suspended = true;
                    events.suspend_generation = events.suspend_generation.wrapping_add(1);
                }
                PBT_APMRESUMEAUTOMATIC => {
                    events.suspended = false;
                    events.resume_generation = events.resume_generation.wrapping_add(1);
                }
                _ => {}
            }
            cell.set(events);
        });
        return LRESULT(1);
    }
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

struct PowerWindow {
    window: HWND,
    registration: HPOWERNOTIFY,
}

impl PowerWindow {
    fn new() -> Option<Self> {
        unsafe {
            let instance = HINSTANCE(GetModuleHandleW(None).ok()?.0);
            let class = w!("BardwidthSystemContext015");
            let definition = WNDCLASSW {
                lpfnWndProc: Some(window_proc),
                hInstance: instance,
                lpszClassName: class,
                ..WNDCLASSW::default()
            };
            RegisterClassW(&definition);
            let window = CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                class,
                w!("Bardwidth system context"),
                WINDOW_STYLE::default(),
                0,
                0,
                0,
                0,
                None,
                None,
                instance,
                None,
            );
            if window.0 == 0 {
                return None;
            }
            match RegisterSuspendResumeNotification(window, DEVICE_NOTIFY_WINDOW_HANDLE) {
                Ok(registration) => Some(Self {
                    window,
                    registration,
                }),
                Err(_) => {
                    let _ = DestroyWindow(window);
                    None
                }
            }
        }
    }
}

impl Drop for PowerWindow {
    fn drop(&mut self) {
        unsafe {
            let _ = UnregisterSuspendResumeNotification(self.registration);
            let _ = DestroyWindow(self.window);
        }
    }
}

struct Endpoint {
    manager: IAudioSessionManager2,
    volume: IAudioEndpointVolume,
}

pub(super) struct Native {
    endpoints: Vec<Endpoint>,
    duck: Option<DuckRegistration>,
    device_enumerator: Option<IMMDeviceEnumerator>,
    last_refresh: Option<Instant>,
    game_process: Option<u32>,
    power: Option<PowerWindow>,
    _apartment: ComApartment,
}

impl Native {
    pub(super) fn new() -> Self {
        let apartment = ComApartment::new();
        Self {
            endpoints: Vec::new(),
            duck: None,
            device_enumerator: enumerator().ok(),
            last_refresh: None,
            game_process: None,
            power: PowerWindow::new(),
            _apartment: apartment,
        }
    }

    pub(super) fn pump(&mut self) {
        unsafe {
            let mut message = MSG::default();
            for _ in 0..64 {
                if !PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                    break;
                }
                DispatchMessageW(&message);
            }
        }
    }

    pub(super) fn set_game_process(&mut self, process: Option<u32>) {
        self.game_process = process;
    }

    fn refresh(&mut self) -> WinResult<()> {
        if self
            .last_refresh
            .is_some_and(|last| last.elapsed() < ENDPOINT_REFRESH)
        {
            return Ok(());
        }
        self.last_refresh = Some(Instant::now());
        if self.device_enumerator.is_none() {
            self.device_enumerator = enumerator().ok();
        }
        let Some(enumerator) = &self.device_enumerator else {
            return Err(::windows::core::Error::from_win32());
        };
        unsafe {
            let devices = enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
            let mut endpoints = Vec::new();
            for index in 0..devices.GetCount()?.min(128) {
                let device = devices.Item(index)?;
                endpoints.push(Endpoint {
                    manager: device.Activate(CLSCTX_ALL, None)?,
                    volume: device.Activate(CLSCTX_ALL, None)?,
                });
            }
            self.endpoints = endpoints;
            match enumerator.GetDefaultAudioEndpoint(eRender, eCommunications) {
                Ok(device) => {
                    let id = endpoint_id(&device)?;
                    if self.duck.as_ref().is_none_or(|duck| duck.id != id) {
                        self.duck = DuckRegistration::new(&device).ok();
                    }
                }
                Err(_) => self.duck = None,
            }
        }
        Ok(())
    }

    fn audible(&self) -> Option<bool> {
        let mut complete = true;
        let mut audible = false;
        unsafe {
            for endpoint in &self.endpoints {
                let audible_output = endpoint.volume.GetMute().and_then(|muted| {
                    endpoint
                        .volume
                        .GetMasterVolumeLevelScalar()
                        .map(|level| !muted.as_bool() && level > 0.0)
                });
                match audible_output {
                    Ok(false) => continue,
                    Err(_) => {
                        complete = false;
                        continue;
                    }
                    Ok(true) => {}
                }
                let Ok(sessions) = endpoint.manager.GetSessionEnumerator() else {
                    complete = false;
                    continue;
                };
                let Ok(count) = sessions.GetCount() else {
                    complete = false;
                    continue;
                };
                if count > 256 {
                    complete = false;
                }
                for index in 0..count.min(256) {
                    let read = || -> WinResult<bool> {
                        let session: IAudioSessionControl2 = sessions.GetSession(index)?.cast()?;
                        let process = session.GetProcessId()?;
                        if process == std::process::id() {
                            // The app applies its own independent, user-configured duck envelope.
                            let _ = session.SetDuckingPreference(true);
                            return Ok(false);
                        }
                        if self.game_process == Some(process) {
                            return Ok(false);
                        }
                        if session.GetState()? != AudioSessionStateActive {
                            return Ok(false);
                        }
                        let volume: ISimpleAudioVolume = session.cast()?;
                        if volume.GetMute()?.as_bool() || volume.GetMasterVolume()? == 0.0 {
                            return Ok(false);
                        }
                        let meter: IAudioMeterInformation = session.cast()?;
                        let peak = meter.GetPeakValue()?;
                        Ok(peak.is_finite() && peak > PEAK_THRESHOLD)
                    };
                    match read() {
                        Ok(true) => audible = true,
                        Ok(false) => {}
                        Err(_) => complete = false,
                    }
                }
            }
        }
        if audible {
            Some(true)
        } else {
            complete.then_some(false)
        }
    }

    pub(super) fn poll(&mut self) -> Snapshot {
        self.pump();
        let refreshed = self.refresh().is_ok();
        let power = POWER.with(Cell::get);
        Snapshot {
            locked: session_locked(),
            suspended: self.power.as_ref().map(|_| power.suspended),
            idle_seconds: idle_seconds(),
            other_audio_active: refreshed.then(|| self.audible()).flatten(),
            communications_active: self.duck.as_ref().and_then(DuckRegistration::active),
            suspend_generation: power.suspend_generation,
            resume_generation: power.resume_generation,
            status: if refreshed {
                "Windows audio level meters and desktop session signals. Calls are confirmed by OS communications events.".into()
            } else {
                "Windows audio observation is unavailable. Desktop session signals remain separate."
                    .into()
            },
            ..Snapshot::default()
        }
    }
}

fn idle_seconds() -> Option<u64> {
    let mut input = LASTINPUTINFO {
        cbSize: size_of::<LASTINPUTINFO>() as u32,
        ..LASTINPUTINFO::default()
    };
    unsafe {
        GetLastInputInfo(&mut input)
            .as_bool()
            .then(|| u64::from(GetTickCount().wrapping_sub(input.dwTime)) / 1000)
    }
}

fn session_locked() -> Option<bool> {
    unsafe {
        let mut pointer = PWSTR::null();
        let mut bytes = 0;
        WTSQuerySessionInformationW(
            WTS_CURRENT_SERVER_HANDLE,
            WTS_CURRENT_SESSION,
            WTSSessionInfoEx,
            &mut pointer,
            &mut bytes,
        )
        .ok()?;
        let result = if bytes as usize >= size_of::<WTSINFOEXW>() && !pointer.is_null() {
            let info = &*pointer.0.cast::<WTSINFOEXW>();
            match (info.Level, info.Data.WTSInfoExLevel1.SessionFlags as u32) {
                (1, WTS_SESSIONSTATE_LOCK) => Some(true),
                (1, WTS_SESSIONSTATE_UNLOCK) => Some(false),
                _ => None,
            }
        } else {
            None
        };
        WTSFreeMemory(pointer.0.cast());
        result
    }
}
