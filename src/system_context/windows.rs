//! Bardwidth v0.23.0 | Scoped WASAPI meters, communications identities and desktop events.

use super::{AudioOutput, AudioScope, Snapshot, calls::Sessions, process::GameFamily};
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
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::time::{Duration, Instant};

const PEAK_THRESHOLD: f32 = 0.000_03;
const ENDPOINT_REFRESH: Duration = Duration::from_secs(2);
const MAX_GAME_METERS: usize = 16;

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
    sender: SyncSender<CallEvent>,
    lost: Arc<AtomicBool>,
}

enum CallEvent {
    Duck(Option<String>, u32),
    Unduck(Option<String>),
}

#[allow(non_snake_case)]
impl IAudioVolumeDuckNotification_Impl for DuckEvents {
    fn OnVolumeDuckNotification(&self, identity: &PCWSTR, count: u32) -> WinResult<()> {
        let identity = unsafe {
            (!identity.is_null())
                .then(|| identity.to_string().ok())
                .flatten()
        };
        if self
            .sender
            .try_send(CallEvent::Duck(identity, count))
            .is_err()
        {
            self.lost.store(true, Relaxed);
        }
        Ok(())
    }

    fn OnVolumeUnduckNotification(&self, identity: &PCWSTR) -> WinResult<()> {
        let identity = unsafe {
            (!identity.is_null())
                .then(|| identity.to_string().ok())
                .flatten()
        };
        if self.sender.try_send(CallEvent::Unduck(identity)).is_err() {
            self.lost.store(true, Relaxed);
        }
        Ok(())
    }
}

struct DuckRegistration {
    id: String,
    manager: IAudioSessionManager2,
    callback: IAudioVolumeDuckNotification,
    events: Receiver<CallEvent>,
    lost: Arc<AtomicBool>,
    sessions: Sessions,
}

impl DuckRegistration {
    fn new(device: &IMMDevice) -> WinResult<Self> {
        let (sender, events) = mpsc::sync_channel(64);
        let lost = Arc::new(AtomicBool::new(false));
        let callback: IAudioVolumeDuckNotification = DuckEvents {
            sender,
            lost: lost.clone(),
        }
        .into();
        unsafe {
            let manager: IAudioSessionManager2 = device.Activate(CLSCTX_ALL, None)?;
            manager.RegisterDuckNotification(PCWSTR::null(), &callback)?;
            Ok(Self {
                id: endpoint_id(device)?,
                manager,
                callback,
                events,
                lost,
                sessions: Sessions::default(),
            })
        }
    }

    fn drain(&mut self) {
        if self.lost.swap(false, Relaxed) {
            self.sessions.invalidate();
            while self.events.try_recv().is_ok() {}
            return;
        }
        for event in self.events.try_iter().take(64) {
            match event {
                CallEvent::Duck(identity, count) => self.sessions.duck(identity, count),
                CallEvent::Unduck(identity) => self.sessions.unduck(identity.as_deref()),
            }
        }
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
            let class = w!("BardwidthSystemContext016");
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
    id: String,
    name: String,
    manager: IAudioSessionManager2,
    volume: IAudioEndpointVolume,
}

fn disable_system_ducking(manager: &IAudioSessionManager2) {
    unsafe {
        let Ok(sessions) = manager.GetSessionEnumerator() else {
            return;
        };
        let Ok(count) = sessions.GetCount() else {
            return;
        };
        for index in 0..count.min(256) {
            if let Ok(session) = sessions
                .GetSession(index)
                .and_then(|session| session.cast::<IAudioSessionControl2>())
                && session.GetProcessId().ok() == Some(std::process::id())
            {
                let _ = session.SetDuckingPreference(true);
            }
        }
    }
}

pub(super) struct Native {
    endpoints: Vec<Endpoint>,
    duck: Option<DuckRegistration>,
    device_enumerator: Option<IMMDeviceEnumerator>,
    last_refresh: Option<Instant>,
    game: GameFamily,
    scope: AudioScope,
    output: AudioOutput,
    default_output: Option<String>,
    game_meters: Vec<IAudioMeterInformation>,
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
            game: GameFamily::default(),
            scope: AudioScope::default(),
            output: AudioOutput::default(),
            default_output: None,
            game_meters: Vec::new(),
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

    pub(super) fn configure(
        &mut self,
        process: Option<u32>,
        roots: &[PathBuf],
        scope: AudioScope,
        output: &AudioOutput,
    ) {
        self.game.set_target(process, roots);
        self.scope = scope;
        self.output = output.clone();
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
                let manager: IAudioSessionManager2 = device.Activate(CLSCTX_ALL, None)?;
                // Keep the app's own response independent of the selected observation scope.
                disable_system_ducking(&manager);
                endpoints.push(Endpoint {
                    id: endpoint_id(&device)?,
                    name: endpoint_name(&device)?,
                    manager,
                    volume: device.Activate(CLSCTX_ALL, None)?,
                });
            }
            self.endpoints = endpoints;
            self.default_output = enumerator
                .GetDefaultAudioEndpoint(eRender, eConsole)
                .ok()
                .and_then(|device| endpoint_id(&device).ok());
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
        if !self.game.available() {
            return None;
        }
        let selected = self.selected_endpoints()?;
        let mut complete = true;
        let mut audible = false;
        let calls = self.duck.as_ref().map(|duck| &duck.sessions);
        unsafe {
            for endpoint in selected {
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
                        match self.game.ownership(process) {
                            Some(true) => return Ok(false),
                            Some(false) => {}
                            None => return Err(::windows::core::Error::from_win32()),
                        }
                        if let Some(calls) = calls {
                            let identity = session.GetSessionInstanceIdentifier()?;
                            let value = identity.to_string();
                            CoTaskMemFree(Some(identity.0.cast()));
                            if calls.contains(&value?) {
                                return Ok(false);
                            }
                            if calls.unidentified() {
                                return Err(::windows::core::Error::from_win32());
                            }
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

    /// Find the level meters of the followed game on every output.
    fn refresh_game_meters(&mut self) {
        self.game_meters.clear();
        if !self.game.available() {
            return;
        }
        for endpoint in &self.endpoints {
            let Ok(sessions) = (unsafe { endpoint.manager.GetSessionEnumerator() }) else {
                continue;
            };
            let count = unsafe { sessions.GetCount() }.unwrap_or(0);
            for index in 0..count.min(256) {
                if self.game_meters.len() >= MAX_GAME_METERS {
                    return;
                }
                let read = || -> WinResult<Option<IAudioMeterInformation>> {
                    unsafe {
                        let session: IAudioSessionControl2 = sessions.GetSession(index)?.cast()?;
                        let process = session.GetProcessId()?;
                        if process == std::process::id()
                            || self.game.ownership(process) != Some(true)
                            || session.GetState()? != AudioSessionStateActive
                        {
                            return Ok(None);
                        }
                        Ok(Some(session.cast()?))
                    }
                };
                if let Ok(Some(meter)) = read() {
                    self.game_meters.push(meter);
                }
            }
        }
    }

    /// The current level of the followed game's own sound. Windows reports a peak, never audio.
    pub(super) fn game_level(&mut self) -> Option<f32> {
        self.game_meters
            .iter()
            .filter_map(|meter| unsafe { meter.GetPeakValue() }.ok())
            .filter(|peak| peak.is_finite())
            .reduce(f32::max)
    }

    fn selected_endpoints(&self) -> Option<Vec<&Endpoint>> {
        if self.scope == AudioScope::AnyOutput {
            return Some(self.endpoints.iter().collect());
        }
        let mut matching: Vec<_> = match &self.output {
            AudioOutput::Unavailable => return None,
            AudioOutput::SystemDefault => self
                .endpoints
                .iter()
                .filter(|endpoint| Some(&endpoint.id) == self.default_output.as_ref())
                .collect(),
            AudioOutput::Device(device) => {
                if let Some(id) = device.id.strip_prefix("wasapi:") {
                    self.endpoints
                        .iter()
                        .filter(|endpoint| endpoint.id == id)
                        .collect()
                } else {
                    self.endpoints
                        .iter()
                        .filter(|endpoint| endpoint.name == device.name)
                        .collect()
                }
            }
        };
        (matching.len() == 1).then(|| vec![matching.remove(0)])
    }

    pub(super) fn poll(&mut self) -> Snapshot {
        self.pump();
        let refreshed = self.refresh().is_ok();
        self.game.refresh(Instant::now());
        self.refresh_game_meters();
        if let Some(duck) = &mut self.duck {
            duck.drain();
        }
        let power = POWER.with(Cell::get);
        Snapshot {
            locked: session_locked(),
            suspended: self.power.as_ref().map(|_| power.suspended),
            idle_seconds: idle_seconds(),
            other_audio_active: refreshed.then(|| self.audible()).flatten(),
            communications_active: self.duck.as_ref().and_then(|duck| duck.sessions.active()),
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
