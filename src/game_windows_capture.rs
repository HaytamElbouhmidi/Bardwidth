//! Bardwidth v0.20.1 | Bounded compositor capture for visible Windows game clients.

use super::Window;
use image::{GenericImageView, Rgb, RgbImage, imageops::FilterType};
use std::time::{Duration, Instant};

const MAX_EDGE: u32 = 8_192;
const MAX_STAGING_PIXELS: u64 = 16_777_216;
const MAX_MAPPED_BYTES: usize = 128 * 1_024 * 1_024;
const MAX_OUTPUT_PIXELS: u64 = 1_280 * 768;
const CONTINUOUS_POLL_GAP: Duration = Duration::from_millis(500);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Counts {
    pub(super) attempts: u64,
    pub(super) new_frames: u64,
    pub(super) unchanged_checks: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Rotation {
    Identity,
    Clockwise90,
    HalfTurn,
    Clockwise270,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Key {
    pub(super) window: Window,
    pub(super) monitor: [i32; 4],
    pub(super) client: [i32; 4],
    pub(super) foreground: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Observation {
    NewFrame,
    Unchanged,
}

#[derive(Default)]
struct Verification {
    accepted: Option<(Key, Instant)>,
    pending: Option<(Key, Instant, Observation)>,
}

impl Verification {
    fn can_reobserve(&self, key: Key, now: Instant) -> bool {
        self.accepted.is_some_and(|(old_key, checked)| {
            old_key == key
                && now
                    .checked_duration_since(checked)
                    .is_some_and(|age| age <= CONTINUOUS_POLL_GAP)
        })
    }

    fn prepare(&mut self, key: Key, now: Instant, observation: Observation) -> bool {
        self.pending = None;
        if observation == Observation::Unchanged && !self.can_reobserve(key, now) {
            return false;
        }
        self.pending = Some((key, now, observation));
        true
    }

    fn confirm(&mut self, key: Key, now: Instant) -> Option<Observation> {
        let (before, started, observation) = self.pending.take()?;
        if key != before
            || now
                .checked_duration_since(started)
                .is_none_or(|age| age > CONTINUOUS_POLL_GAP)
        {
            self.accepted = None;
            return None;
        }
        self.accepted = Some((key, now));
        Some(observation)
    }

    fn clear(&mut self) {
        *self = Self::default();
    }
}

#[derive(Clone, Copy)]
pub(super) struct Request {
    pub(super) area: [u32; 4],
    pub(super) size: [u32; 2],
    pub(super) average: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg(windows)]
pub(super) enum Failure {
    NoFrame,
    Restricted,
    Unavailable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Geometry {
    raw: [u32; 2],
    crop: [u32; 4],
    client: [u32; 2],
    rotation: Rotation,
}

impl Geometry {
    fn from_mode(
        monitor: [i32; 4],
        client: [i32; 4],
        display: [u32; 2],
        rotation: Rotation,
    ) -> Option<Self> {
        // ModeDesc follows the oriented desktop. The acquired surface does not.
        let raw = match rotation {
            Rotation::Identity | Rotation::HalfTurn => display,
            Rotation::Clockwise90 | Rotation::Clockwise270 => [display[1], display[0]],
        };
        Self::new(monitor, client, raw, rotation)
    }

    fn new(monitor: [i32; 4], client: [i32; 4], raw: [u32; 2], rotation: Rotation) -> Option<Self> {
        let [ml, mt, mr, mb] = monitor.map(i64::from);
        let [cl, ct, cr, cb] = client.map(i64::from);
        if ml >= mr || mt >= mb || cl < ml || ct < mt || cr > mr || cb > mb || cl >= cr || ct >= cb
        {
            return None;
        }
        let desktop = [u32::try_from(mr - ml).ok()?, u32::try_from(mb - mt).ok()?];
        let expected = match rotation {
            Rotation::Identity | Rotation::HalfTurn => desktop,
            Rotation::Clockwise90 | Rotation::Clockwise270 => [desktop[1], desktop[0]],
        };
        if raw != expected || raw.contains(&0) || raw.iter().any(|&edge| edge > MAX_EDGE) {
            return None;
        }
        let [left, top, right, bottom] = [cl - ml, ct - mt, cr - ml, cb - mt].map(|v| v as u32);
        let [width, height] = [right - left, bottom - top];
        if u64::from(width) * u64::from(height) > MAX_STAGING_PIXELS {
            return None;
        }
        let crop = match rotation {
            Rotation::Identity => [left, top, right, bottom],
            Rotation::Clockwise90 => [top, desktop[0] - right, bottom, desktop[0] - left],
            Rotation::HalfTurn => [
                desktop[0] - right,
                desktop[1] - bottom,
                desktop[0] - left,
                desktop[1] - top,
            ],
            Rotation::Clockwise270 => [desktop[1] - bottom, left, desktop[1] - top, right],
        };
        Some(Self {
            raw,
            crop,
            client: [width, height],
            rotation,
        })
    }

    fn staging_size(self) -> [u32; 2] {
        [self.crop[2] - self.crop[0], self.crop[3] - self.crop[1]]
    }

    fn raw_point(self, x: u32, y: u32) -> (u32, u32) {
        match self.rotation {
            Rotation::Identity => (x, y),
            Rotation::Clockwise90 => (y, self.client[0] - 1 - x),
            Rotation::HalfTurn => (self.client[0] - 1 - x, self.client[1] - 1 - y),
            Rotation::Clockwise270 => (self.client[1] - 1 - y, x),
        }
    }

    fn request_valid(self, request: Request) -> bool {
        let [x, y, width, height] = request.area;
        width > 0
            && height > 0
            && x.checked_add(width)
                .is_some_and(|right| right <= self.client[0])
            && y.checked_add(height)
                .is_some_and(|bottom| bottom <= self.client[1])
            && !request.size.contains(&0)
            && request.size.iter().all(|&edge| edge <= 1_280)
            && u64::from(request.size[0]) * u64::from(request.size[1]) <= MAX_OUTPUT_PIXELS
    }
}

fn mapped_length(size: [u32; 2], pitch: usize) -> Option<usize> {
    if size.contains(&0) || size.iter().any(|&edge| edge > MAX_EDGE) {
        return None;
    }
    let row = usize::try_from(size[0]).ok()?.checked_mul(4)?;
    if pitch < row || u64::from(size[0]) * u64::from(size[1]) > MAX_STAGING_PIXELS {
        return None;
    }
    let length = pitch.checked_mul(size[1] as usize - 1)?.checked_add(row)?;
    (length <= MAX_MAPPED_BYTES).then_some(length)
}

struct Pixels<'a> {
    bytes: &'a [u8],
    pitch: usize,
    geometry: Geometry,
    area: [u32; 4],
}

impl GenericImageView for Pixels<'_> {
    type Pixel = Rgb<u8>;

    fn dimensions(&self) -> (u32, u32) {
        (self.area[2], self.area[3])
    }

    fn get_pixel(&self, x: u32, y: u32) -> Rgb<u8> {
        assert!(x < self.area[2] && y < self.area[3]);
        let (raw_x, raw_y) = self.geometry.raw_point(self.area[0] + x, self.area[1] + y);
        let offset = raw_y as usize * self.pitch + raw_x as usize * 4;
        Rgb([
            self.bytes[offset + 2],
            self.bytes[offset + 1],
            self.bytes[offset],
        ])
    }
}

fn sample_pixels(
    bytes: &[u8],
    pitch: usize,
    geometry: Geometry,
    requests: &[Request],
) -> Option<Vec<RgbImage>> {
    let length = mapped_length(geometry.staging_size(), pitch)?;
    if bytes.len() < length
        || requests.is_empty()
        || requests.len() > 2
        || requests
            .iter()
            .any(|&request| !geometry.request_valid(request))
    {
        return None;
    }
    Some(
        requests
            .iter()
            .map(|request| {
                let pixels = Pixels {
                    bytes,
                    pitch,
                    geometry,
                    area: request.area,
                };
                image::imageops::resize(
                    &pixels,
                    request.size[0],
                    request.size[1],
                    if request.average {
                        FilterType::Triangle
                    } else {
                        FilterType::Nearest
                    },
                )
            })
            .collect(),
    )
}

#[cfg(windows)]
pub(super) use native::Capture;

#[cfg(windows)]
mod native {
    use super::*;
    use windows::{
        Win32::{
            Foundation::{E_ACCESSDENIED, HMODULE},
            Graphics::{
                Direct3D::D3D_DRIVER_TYPE_UNKNOWN,
                Direct3D11::{
                    D3D11_BOX, D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                    D3D11_MAP_FLAG_DO_NOT_WAIT, D3D11_MAP_READ, D3D11_MAPPED_SUBRESOURCE,
                    D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING,
                    D3D11CreateDevice, ID3D11DeviceContext, ID3D11Texture2D,
                },
                Dxgi::{
                    Common::{
                        DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_MODE_ROTATION_IDENTITY,
                        DXGI_MODE_ROTATION_ROTATE90, DXGI_MODE_ROTATION_ROTATE180,
                        DXGI_MODE_ROTATION_ROTATE270, DXGI_MODE_ROTATION_UNSPECIFIED,
                        DXGI_SAMPLE_DESC,
                    },
                    CreateDXGIFactory1, DXGI_ERROR_ACCESS_DENIED, DXGI_ERROR_WAIT_TIMEOUT,
                    DXGI_ERROR_WAS_STILL_DRAWING, DXGI_OUTDUPL_FRAME_INFO, DXGI_OUTPUT_DESC,
                    IDXGIFactory1, IDXGIOutput1, IDXGIOutputDuplication,
                },
            },
        },
        core::{Error, Interface},
    };

    const RETRY_DELAY: Duration = Duration::from_secs(1);
    const MAP_BUDGET: Duration = Duration::from_millis(8);

    fn failure(error: Error) -> Failure {
        match error.code() {
            DXGI_ERROR_WAIT_TIMEOUT | DXGI_ERROR_WAS_STILL_DRAWING => Failure::NoFrame,
            E_ACCESSDENIED | DXGI_ERROR_ACCESS_DENIED => Failure::Restricted,
            _ => Failure::Unavailable,
        }
    }

    struct Acquired<'a>(Option<&'a IDXGIOutputDuplication>);

    impl Acquired<'_> {
        fn release(mut self) -> Result<(), Failure> {
            unsafe { self.0.take().ok_or(Failure::Unavailable)?.ReleaseFrame() }.map_err(failure)
        }
    }

    impl Drop for Acquired<'_> {
        fn drop(&mut self) {
            if let Some(duplication) = self.0.take() {
                let _ = unsafe { duplication.ReleaseFrame() };
            }
        }
    }

    struct Mapped<'a> {
        context: &'a ID3D11DeviceContext,
        texture: &'a ID3D11Texture2D,
        data: D3D11_MAPPED_SUBRESOURCE,
    }

    impl Drop for Mapped<'_> {
        fn drop(&mut self) {
            unsafe { self.context.Unmap(self.texture, 0) };
        }
    }

    fn read_staging(
        context: &ID3D11DeviceContext,
        texture: &ID3D11Texture2D,
        geometry: Geometry,
        requests: &[Request],
    ) -> Result<Vec<RgbImage>, Failure> {
        let deadline = Instant::now() + MAP_BUDGET;
        let mut data = D3D11_MAPPED_SUBRESOURCE::default();
        loop {
            match unsafe {
                context.Map(
                    texture,
                    0,
                    D3D11_MAP_READ,
                    D3D11_MAP_FLAG_DO_NOT_WAIT.0 as u32,
                    Some(&mut data),
                )
            } {
                Ok(()) => break,
                Err(error)
                    if error.code() == DXGI_ERROR_WAS_STILL_DRAWING
                        && Instant::now() < deadline =>
                {
                    std::thread::yield_now()
                }
                Err(error) => return Err(failure(error)),
            }
        }
        let mapped = Mapped {
            context,
            texture,
            data,
        };
        let length = mapped_length(geometry.staging_size(), mapped.data.RowPitch as usize)
            .ok_or(Failure::Unavailable)?;
        if mapped.data.pData.is_null() {
            return Err(Failure::Unavailable);
        }
        // The mapped staging texture owns every referenced row until this guard unmaps it.
        let bytes = unsafe { std::slice::from_raw_parts(mapped.data.pData.cast::<u8>(), length) };
        sample_pixels(bytes, mapped.data.RowPitch as usize, geometry, requests)
            .ok_or(Failure::Unavailable)
    }

    struct Session {
        context: ID3D11DeviceContext,
        duplication: IDXGIOutputDuplication,
        geometry: Geometry,
        staging: ID3D11Texture2D,
        copied: bool,
        copy_accepted: bool,
        copied_at: Option<Instant>,
        last_present: i64,
    }

    impl Session {
        fn open(key: Key) -> Result<Self, Failure> {
            let factory: IDXGIFactory1 = unsafe { CreateDXGIFactory1() }.map_err(failure)?;
            for adapter_index in 0..16 {
                let Ok(adapter) = (unsafe { factory.EnumAdapters1(adapter_index) }) else {
                    break;
                };
                for output_index in 0..32 {
                    let Ok(output) = (unsafe { adapter.EnumOutputs(output_index) }) else {
                        break;
                    };
                    let mut desc = DXGI_OUTPUT_DESC::default();
                    unsafe { output.GetDesc(&mut desc) }.map_err(failure)?;
                    let bounds = desc.DesktopCoordinates;
                    if !desc.AttachedToDesktop.as_bool()
                        || [bounds.left, bounds.top, bounds.right, bounds.bottom] != key.monitor
                    {
                        continue;
                    }
                    let rotation = match desc.Rotation {
                        DXGI_MODE_ROTATION_UNSPECIFIED | DXGI_MODE_ROTATION_IDENTITY => {
                            Rotation::Identity
                        }
                        DXGI_MODE_ROTATION_ROTATE90 => Rotation::Clockwise90,
                        DXGI_MODE_ROTATION_ROTATE180 => Rotation::HalfTurn,
                        DXGI_MODE_ROTATION_ROTATE270 => Rotation::Clockwise270,
                        _ => return Err(Failure::Unavailable),
                    };
                    let mut device = None;
                    let mut context = None;
                    unsafe {
                        D3D11CreateDevice(
                            &adapter,
                            D3D_DRIVER_TYPE_UNKNOWN,
                            HMODULE::default(),
                            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                            None,
                            D3D11_SDK_VERSION,
                            Some(&mut device),
                            None,
                            Some(&mut context),
                        )
                    }
                    .map_err(failure)?;
                    let device = device.ok_or(Failure::Unavailable)?;
                    let context = context.ok_or(Failure::Unavailable)?;
                    let output: IDXGIOutput1 = output.cast().map_err(failure)?;
                    let duplication =
                        unsafe { output.DuplicateOutput(&device) }.map_err(failure)?;
                    let mut duplicate_desc = Default::default();
                    unsafe { duplication.GetDesc(&mut duplicate_desc) };
                    if duplicate_desc.ModeDesc.Format != DXGI_FORMAT_B8G8R8A8_UNORM
                        || duplicate_desc.Rotation != desc.Rotation
                    {
                        return Err(Failure::Unavailable);
                    }
                    let geometry = Geometry::from_mode(
                        key.monitor,
                        key.client,
                        [
                            duplicate_desc.ModeDesc.Width,
                            duplicate_desc.ModeDesc.Height,
                        ],
                        rotation,
                    )
                    .ok_or(Failure::Unavailable)?;
                    let [width, height] = geometry.staging_size();
                    let description = D3D11_TEXTURE2D_DESC {
                        Width: width,
                        Height: height,
                        MipLevels: 1,
                        ArraySize: 1,
                        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                        SampleDesc: DXGI_SAMPLE_DESC {
                            Count: 1,
                            Quality: 0,
                        },
                        Usage: D3D11_USAGE_STAGING,
                        CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                        ..Default::default()
                    };
                    let mut staging = None;
                    unsafe { device.CreateTexture2D(&description, None, Some(&mut staging)) }
                        .map_err(failure)?;
                    return Ok(Self {
                        context,
                        duplication,
                        geometry,
                        staging: staging.ok_or(Failure::Unavailable)?,
                        copied: false,
                        copy_accepted: false,
                        copied_at: None,
                        last_present: 0,
                    });
                }
            }
            Err(Failure::Unavailable)
        }

        fn read(
            &mut self,
            allow_unchanged: bool,
            requests: &[Request],
        ) -> Result<(Vec<RgbImage>, Observation), Failure> {
            let mut info = DXGI_OUTDUPL_FRAME_INFO::default();
            let mut resource = None;
            let acquired = unsafe {
                self.duplication
                    .AcquireNextFrame(0, &mut info, &mut resource)
            };
            let lease = match acquired {
                Ok(()) => Some(Acquired(Some(&self.duplication))),
                Err(error) if error.code() == DXGI_ERROR_WAIT_TIMEOUT => None,
                Err(error) => return Err(failure(error)),
            };
            if lease.is_some() && info.ProtectedContentMaskedOut.as_bool() {
                return Err(Failure::Restricted);
            }
            let observation = if lease.is_some() && info.LastPresentTime > self.last_present {
                let texture: ID3D11Texture2D = resource
                    .ok_or(Failure::Unavailable)?
                    .cast()
                    .map_err(failure)?;
                let mut desc = D3D11_TEXTURE2D_DESC::default();
                unsafe { texture.GetDesc(&mut desc) };
                if [desc.Width, desc.Height] != self.geometry.raw
                    || desc.Format != DXGI_FORMAT_B8G8R8A8_UNORM
                    || desc.SampleDesc.Count != 1
                    || desc.ArraySize != 1
                    || desc.MipLevels != 1
                {
                    return Err(Failure::Unavailable);
                }
                let [left, top, right, bottom] = self.geometry.crop;
                let bounds = D3D11_BOX {
                    left,
                    top,
                    right,
                    bottom,
                    front: 0,
                    back: 1,
                };
                unsafe {
                    self.context.CopySubresourceRegion(
                        &self.staging,
                        0,
                        0,
                        0,
                        0,
                        &texture,
                        0,
                        Some(&bounds),
                    );
                    self.context.Flush();
                }
                self.copied = true;
                self.copy_accepted = false;
                self.copied_at = Some(Instant::now());
                self.last_present = info.LastPresentTime;
                Observation::NewFrame
            } else if self.copied
                && (allow_unchanged
                    || !self.copy_accepted
                        && self
                            .copied_at
                            .is_some_and(|time| time.elapsed() <= CONTINUOUS_POLL_GAP))
            {
                if lease.is_some()
                    && info.LastPresentTime != 0
                    && info.LastPresentTime != self.last_present
                {
                    return Err(Failure::Unavailable);
                }
                if self.copy_accepted {
                    Observation::Unchanged
                } else {
                    Observation::NewFrame
                }
            } else {
                return Err(Failure::NoFrame);
            };
            let images = read_staging(&self.context, &self.staging, self.geometry, requests)?;
            if let Some(lease) = lease {
                lease.release()?
            }
            Ok((images, observation))
        }
    }

    #[derive(Default)]
    pub(in crate::game) struct Capture {
        key: Option<Key>,
        session: Option<Session>,
        verification: Verification,
        retry: Option<(Instant, Failure)>,
        opened_at: Option<Instant>,
        counts: Counts,
    }

    impl Capture {
        pub(in crate::game) fn invalidate(&mut self) {
            self.key = None;
            self.session = None;
            self.verification.clear();
            self.retry = None;
            self.opened_at = None;
        }

        pub(in crate::game) fn read(
            &mut self,
            key: Key,
            requests: &[Request],
        ) -> Result<Vec<RgbImage>, Failure> {
            let now = Instant::now();
            if self.key != Some(key)
                || self.verification.accepted.is_some()
                    && !self.verification.can_reobserve(key, now)
                || self.verification.accepted.is_none()
                    && self.opened_at.is_some_and(|opened| {
                        now.saturating_duration_since(opened) > CONTINUOUS_POLL_GAP
                    })
            {
                self.invalidate();
                self.key = Some(key);
            }
            if let Some((after, error)) = self.retry {
                if now < after {
                    return Err(error);
                }
                self.retry = None;
            }
            if self.session.is_none() {
                match Session::open(key) {
                    Ok(session) => {
                        self.session = Some(session);
                        self.opened_at = Some(Instant::now());
                    }
                    Err(error) => {
                        self.retry = Some((Instant::now() + RETRY_DELAY, error));
                        return Err(error);
                    }
                }
            }
            self.counts.attempts = self.counts.attempts.saturating_add(1);
            let allow_unchanged = self.verification.can_reobserve(key, now);
            match self
                .session
                .as_mut()
                .ok_or(Failure::Unavailable)?
                .read(allow_unchanged, requests)
            {
                Ok((images, observation)) if self.verification.prepare(key, now, observation) => {
                    Ok(images)
                }
                Ok(_) => Err(Failure::NoFrame),
                Err(error) => {
                    self.verification.pending = None;
                    if error != Failure::NoFrame {
                        self.verification.clear();
                        self.session = None;
                        self.opened_at = None;
                        self.retry = Some((Instant::now() + RETRY_DELAY, error));
                    }
                    Err(error)
                }
            }
        }

        pub(in crate::game) fn confirm(&mut self, key: Key) -> bool {
            match self.verification.confirm(key, Instant::now()) {
                Some(Observation::NewFrame) => {
                    self.counts.new_frames = self.counts.new_frames.saturating_add(1)
                }
                Some(Observation::Unchanged) => {
                    self.counts.unchanged_checks = self.counts.unchanged_checks.saturating_add(1)
                }
                None => {
                    self.invalidate();
                    return false;
                }
            }
            if let Some(session) = self.session.as_mut() {
                session.copy_accepted = true
            }
            true
        }

        pub(in crate::game) fn take_counts(&mut self) -> Counts {
            std::mem::take(&mut self.counts)
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use windows::Win32::Graphics::{
            Direct3D::D3D_DRIVER_TYPE_WARP, Direct3D11::D3D11_USAGE_DEFAULT, Dxgi::IDXGIAdapter,
        };

        #[test]
        fn native_windows_staging_reads_two_distinct_gpu_copies() {
            // WARP validates native D3D11 copying and mapping without claiming a physical GPU.
            let mut device = None;
            let mut context = None;
            unsafe {
                D3D11CreateDevice(
                    None::<&IDXGIAdapter>,
                    D3D_DRIVER_TYPE_WARP,
                    HMODULE::default(),
                    D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                    None,
                    D3D11_SDK_VERSION,
                    Some(&mut device),
                    None,
                    Some(&mut context),
                )
            }
            .expect("Windows WARP device must be available for the native staging regression");
            let device = device.unwrap();
            let context = context.unwrap();
            let source_desc = D3D11_TEXTURE2D_DESC {
                Width: 8,
                Height: 6,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                Usage: D3D11_USAGE_DEFAULT,
                ..Default::default()
            };
            let mut source = None;
            unsafe { device.CreateTexture2D(&source_desc, None, Some(&mut source)) }.unwrap();
            let source = source.unwrap();
            let geometry =
                Geometry::new([0, 0, 8, 6], [1, 2, 6, 5], [8, 6], Rotation::Identity).unwrap();
            let stage_desc = D3D11_TEXTURE2D_DESC {
                Width: 5,
                Height: 3,
                Usage: D3D11_USAGE_STAGING,
                CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                ..source_desc
            };
            let mut stage = None;
            unsafe { device.CreateTexture2D(&stage_desc, None, Some(&mut stage)) }.unwrap();
            let stage = stage.unwrap();
            let bounds = D3D11_BOX {
                left: 1,
                top: 2,
                right: 6,
                bottom: 5,
                front: 0,
                back: 1,
            };
            let requests = [Request {
                area: [1, 0, 3, 3],
                size: [3, 3],
                average: false,
            }];
            for revision in [0_u8, 80] {
                let mut bytes = Vec::new();
                for y in 0..6_u8 {
                    for x in 0..8_u8 {
                        bytes.extend_from_slice(&[7, y * 20, x * 20 + revision, 255])
                    }
                }
                unsafe {
                    context.UpdateSubresource(&source, 0, None, bytes.as_ptr().cast(), 8 * 4, 0);
                    context.CopySubresourceRegion(&stage, 0, 0, 0, 0, &source, 0, Some(&bounds));
                    context.Flush();
                }
                let image = read_staging(&context, &stage, geometry, &requests)
                    .unwrap()
                    .remove(0);
                for y in 0..3 {
                    for x in 0..3 {
                        assert_eq!(
                            image.get_pixel(x, y).0,
                            [(x as u8 + 2) * 20 + revision, (y as u8 + 2) * 20, 7]
                        );
                    }
                }
            }
        }

        #[test]
        #[ignore = "requires an interactive Windows desktop with a hardware DXGI output"]
        fn native_windows_desktop_duplication_reads_presented_client() {
            use crate::game::{CaptureAccess, platform};
            use windows::Win32::{
                Foundation::{BOOL, HWND},
                Graphics::{
                    Direct3D::D3D_DRIVER_TYPE_HARDWARE,
                    Direct3D11::D3D11CreateDeviceAndSwapChain,
                    Dxgi::{
                        Common::DXGI_MODE_DESC, DXGI_SWAP_CHAIN_DESC,
                        DXGI_SWAP_EFFECT_FLIP_DISCARD, DXGI_USAGE_RENDER_TARGET_OUTPUT,
                    },
                },
            };
            use windows_sys::Win32::{
                Foundation::HWND as RawWindow,
                UI::{
                    HiDpi::{
                        DPI_AWARENESS_CONTEXT, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
                        SetThreadDpiAwarenessContext,
                    },
                    WindowsAndMessaging::{
                        CreateWindowExW, DestroyWindow, DispatchMessageW, HWND_TOPMOST, MSG,
                        PM_REMOVE, PeekMessageW, SW_SHOW, SWP_SHOWWINDOW, SetForegroundWindow,
                        SetWindowPos, ShowWindow, TranslateMessage, WS_POPUP, WS_VISIBLE,
                    },
                },
            };

            struct DesktopWindow {
                handle: RawWindow,
                dpi: DPI_AWARENESS_CONTEXT,
            }
            impl Drop for DesktopWindow {
                fn drop(&mut self) {
                    unsafe {
                        if !self.handle.is_null() {
                            DestroyWindow(self.handle);
                        }
                        SetThreadDpiAwarenessContext(self.dpi);
                    }
                }
            }
            fn messages() {
                let mut message: MSG = unsafe { std::mem::zeroed() };
                unsafe {
                    while PeekMessageW(&mut message, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                        TranslateMessage(&message);
                        DispatchMessageW(&message);
                    }
                }
            }

            let dpi =
                unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
            assert!(
                !dpi.is_null(),
                "Per-monitor physical coordinates are required"
            );
            let mut window = DesktopWindow {
                handle: std::ptr::null_mut(),
                dpi,
            };
            let monitor = platform::monitors()
                .into_iter()
                .find(|monitor| monitor.primary)
                .expect("An interactive primary display is required, this is not a skipped pass");
            assert!(monitor.bounds[2] - monitor.bounds[0] >= 800);
            assert!(monitor.bounds[3] - monitor.bounds[1] >= 600);
            let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
            let title: Vec<u16> = "Bardwidth v0.20.1 capture regression\0"
                .encode_utf16()
                .collect();
            window.handle = unsafe {
                CreateWindowExW(
                    0,
                    class.as_ptr(),
                    title.as_ptr(),
                    WS_POPUP | WS_VISIBLE,
                    monitor.bounds[0] + 80,
                    monitor.bounds[1] + 80,
                    640,
                    360,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null(),
                )
            };
            assert!(
                !window.handle.is_null(),
                "The owned test window must be created"
            );
            unsafe {
                ShowWindow(window.handle, SW_SHOW);
                assert_ne!(
                    SetWindowPos(
                        window.handle,
                        HWND_TOPMOST,
                        monitor.bounds[0] + 80,
                        monitor.bounds[1] + 80,
                        640,
                        360,
                        SWP_SHOWWINDOW,
                    ),
                    0
                );
                assert_ne!(SetForegroundWindow(window.handle), 0);
            }
            let identity = Window {
                handle: window.handle as usize,
                pid: std::process::id(),
            };
            let access = CaptureAccess {
                background: false,
                monitor: Some(monitor.bounds),
            };
            let desc = DXGI_SWAP_CHAIN_DESC {
                BufferDesc: DXGI_MODE_DESC {
                    Width: 640,
                    Height: 360,
                    Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    ..Default::default()
                },
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                OutputWindow: HWND(window.handle as isize),
                Windowed: BOOL(1),
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
                ..Default::default()
            };
            let mut device = None;
            let mut context = None;
            let mut swap = None;
            unsafe {
                D3D11CreateDeviceAndSwapChain(
                    None::<&IDXGIAdapter>,
                    D3D_DRIVER_TYPE_HARDWARE,
                    HMODULE::default(),
                    D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                    None,
                    D3D11_SDK_VERSION,
                    Some(&desc),
                    Some(&mut swap),
                    Some(&mut device),
                    None,
                    Some(&mut context),
                )
            }
            .expect("A hardware D3D11 presentation path is required, this is not a skipped pass");
            let device = device.unwrap();
            let context = context.unwrap();
            let swap = swap.unwrap();
            let buffer: ID3D11Texture2D = unsafe { swap.GetBuffer(0) }.unwrap();
            let mut target = None;
            unsafe { device.CreateRenderTargetView(&buffer, None, Some(&mut target)) }.unwrap();
            let target = target.unwrap();
            let mut capture = Capture::default();
            let requests = [Request {
                area: [0, 0, 640, 360],
                size: [64, 36],
                average: true,
            }];
            for expected in [[32_u8, 164, 64], [188, 48, 32]] {
                let color = [
                    f32::from(expected[0]) / 255.0,
                    f32::from(expected[1]) / 255.0,
                    f32::from(expected[2]) / 255.0,
                    1.0,
                ];
                unsafe {
                    context.ClearRenderTargetView(&target, &color);
                    swap.Present(1, 0).ok().unwrap();
                }
                let deadline = Instant::now() + Duration::from_secs(3);
                let mut matched = false;
                while Instant::now() < deadline {
                    messages();
                    let before = platform::window_view(identity).unwrap();
                    assert!(
                        before.permits_full(access),
                        "The owned client must remain visible"
                    );
                    let key = Key {
                        window: identity,
                        monitor: monitor.bounds,
                        client: before.bounds,
                        foreground: before.foreground,
                    };
                    match capture.read(key, &requests) {
                        Ok(images) => {
                            let after = platform::window_view(identity).unwrap();
                            assert_eq!(before.bounds, after.bounds);
                            assert!(after.permits_full(access));
                            assert!(capture.confirm(Key {
                                client: after.bounds,
                                foreground: after.foreground,
                                ..key
                            }));
                            matched = images[0].pixels().all(|pixel| {
                                pixel
                                    .0
                                    .iter()
                                    .zip(expected)
                                    .all(|(&value, expected)| value.abs_diff(expected) <= 4)
                            });
                            if matched {
                                break;
                            }
                        }
                        Err(Failure::NoFrame) => {}
                        Err(error) => panic!("Desktop Duplication is unavailable: {error:?}"),
                    }
                    std::thread::sleep(Duration::from_millis(10));
                }
                assert!(matched, "A fresh presented client color was not captured");
            }
            let counts = capture.take_counts();
            assert!(counts.new_frames >= 2);
            assert!(counts.attempts >= counts.new_frames);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key() -> Key {
        Key {
            window: Window { handle: 1, pid: 2 },
            monitor: [-1_920, 0, 0, 1_080],
            client: [-1_800, 60, -520, 780],
            foreground: true,
        }
    }

    #[test]
    fn compositor_client_crop_uses_physical_coordinates_on_negative_displays() {
        let geometry = Geometry::new(
            key().monitor,
            key().client,
            [1_920, 1_080],
            Rotation::Identity,
        )
        .unwrap();
        assert_eq!(geometry.crop, [120, 60, 1_400, 780]);
        assert_eq!(geometry.client, [1_280, 720]);
        assert!(
            Geometry::new(
                [0, 0, 1_920, 1_080],
                key().client,
                [1_920, 1_080],
                Rotation::Identity
            )
            .is_none()
        );
        assert!(
            Geometry::new(
                key().monitor,
                [-1_800, 60, 1, 780],
                [1_920, 1_080],
                Rotation::Identity
            )
            .is_none()
        );
        assert!(
            Geometry::new(
                [i32::MIN, 0, i32::MAX, 1_080],
                key().client,
                [1_920, 1_080],
                Rotation::Identity
            )
            .is_none()
        );
    }

    #[test]
    fn compositor_portrait_mode_metadata_derives_the_unrotated_surface() {
        let monitor = [-768, 0, 0, 1_024];
        let client = [-700, 100, -60, 900];
        for rotation in [Rotation::Clockwise90, Rotation::Clockwise270] {
            let geometry = Geometry::from_mode(monitor, client, [768, 1_024], rotation).unwrap();
            assert_eq!(geometry.raw, [1_024, 768]);
            assert_eq!(geometry.client, [640, 800]);
            assert_eq!(geometry.staging_size(), [800, 640]);
            assert!(Geometry::from_mode(monitor, client, [1_024, 768], rotation).is_none());
        }
    }

    #[test]
    fn compositor_rotation_maps_all_client_corners_inside_the_staging_crop() {
        for (rotation, raw, crop) in [
            (Rotation::Identity, [8, 6], [1, 2, 6, 5]),
            (Rotation::Clockwise90, [6, 8], [2, 2, 5, 7]),
            (Rotation::HalfTurn, [8, 6], [2, 1, 7, 4]),
            (Rotation::Clockwise270, [6, 8], [1, 1, 4, 6]),
        ] {
            let geometry =
                Geometry::new([10, 20, 18, 26], [11, 22, 16, 25], raw, rotation).unwrap();
            assert_eq!(geometry.raw, raw);
            assert_eq!(geometry.crop, crop);
            let [w, h] = geometry.staging_size();
            let mut points = std::collections::HashSet::new();
            for y in 0..3 {
                for x in 0..5 {
                    let point = geometry.raw_point(x, y);
                    assert!(point.0 < w && point.1 < h);
                    assert!(points.insert(point));
                }
            }
            assert_eq!(points.len(), 15);
        }
    }

    #[test]
    fn compositor_pixels_ignore_row_padding_and_restore_rgb_for_every_rotation() {
        for (rotation, values) in [
            (Rotation::Identity, [1, 2, 3, 4, 5, 6]),
            (Rotation::Clockwise90, [3, 6, 2, 5, 1, 4]),
            (Rotation::HalfTurn, [6, 5, 4, 3, 2, 1]),
            (Rotation::Clockwise270, [4, 1, 5, 2, 6, 3]),
        ] {
            let raw = if matches!(rotation, Rotation::Identity | Rotation::HalfTurn) {
                [3, 2]
            } else {
                [2, 3]
            };
            let geometry = Geometry::new([0, 0, 3, 2], [0, 0, 3, 2], raw, rotation).unwrap();
            let pitch = raw[0] as usize * 4 + 12;
            let mut bytes = vec![247; pitch * raw[1] as usize];
            for y in 0..raw[1] {
                for x in 0..raw[0] {
                    let at = y as usize * pitch + x as usize * 4;
                    bytes[at..at + 4].copy_from_slice(&[
                        7,
                        13,
                        values[(y * raw[0] + x) as usize],
                        255,
                    ]);
                }
            }
            let requests = [Request {
                area: [1, 0, 2, 2],
                size: [2, 2],
                average: false,
            }];
            let image = sample_pixels(&bytes, pitch, geometry, &requests)
                .unwrap()
                .remove(0);
            assert_eq!(image.as_raw(), &[2, 13, 7, 3, 13, 7, 5, 13, 7, 6, 13, 7]);
            assert!(sample_pixels(&bytes[..3], pitch, geometry, &requests).is_none());
        }
    }

    #[test]
    fn compositor_rejects_invalid_pitch_dimensions_and_unbounded_output() {
        assert!(mapped_length([2, 2], 7).is_none());
        assert!(mapped_length([2, 2], usize::MAX).is_none());
        assert!(mapped_length([0, 2], 8).is_none());
        assert!(mapped_length([8_193, 1], 8_193 * 4).is_none());
        assert!(mapped_length([8_192, 8_192], 8_192 * 4).is_none());
        let geometry =
            Geometry::new([0, 0, 4, 2], [0, 0, 4, 2], [4, 2], Rotation::Identity).unwrap();
        assert!(!geometry.request_valid(Request {
            area: [3, 0, 2, 1],
            size: [2, 1],
            average: true
        }));
        assert!(!geometry.request_valid(Request {
            area: [0, 0, 4, 2],
            size: [1_280, 1_280],
            average: true
        }));
        assert!(!geometry.request_valid(Request {
            area: [u32::MAX, 0, 4, 2],
            size: [4, 2],
            average: true
        }));
    }

    #[test]
    fn compositor_unchanged_observation_requires_continuous_verified_source() {
        let now = Instant::now();
        let mut verification = Verification::default();
        assert!(!verification.prepare(key(), now, Observation::Unchanged));
        assert!(verification.prepare(key(), now, Observation::NewFrame));
        assert_eq!(
            verification.confirm(key(), now),
            Some(Observation::NewFrame)
        );
        let later = now + Duration::from_millis(250);
        assert!(verification.prepare(key(), later, Observation::Unchanged));
        assert_eq!(
            verification.confirm(key(), later),
            Some(Observation::Unchanged)
        );
        assert!(!verification.prepare(
            key(),
            later + CONTINUOUS_POLL_GAP + Duration::from_nanos(1),
            Observation::Unchanged
        ));
        assert!(!verification.prepare(key(), now, Observation::Unchanged));
        verification.clear();
        assert!(!verification.prepare(key(), later, Observation::Unchanged));
    }

    #[test]
    fn compositor_cached_pixels_cannot_bridge_identity_display_focus_or_crop_changes() {
        let now = Instant::now();
        for changed in [
            Key {
                window: Window { handle: 1, pid: 3 },
                ..key()
            },
            Key {
                window: Window { handle: 4, pid: 2 },
                ..key()
            },
            Key {
                monitor: [0, 0, 1_920, 1_080],
                ..key()
            },
            Key {
                client: [-1_799, 60, -519, 780],
                ..key()
            },
            Key {
                foreground: false,
                ..key()
            },
        ] {
            let mut verification = Verification::default();
            assert!(verification.prepare(key(), now, Observation::NewFrame));
            assert_eq!(
                verification.confirm(key(), now),
                Some(Observation::NewFrame)
            );
            assert!(!verification.can_reobserve(changed, now));
            assert!(verification.prepare(key(), now, Observation::NewFrame));
            assert_eq!(verification.confirm(changed, now), None);
            assert!(!verification.can_reobserve(key(), now));
        }
    }
}
