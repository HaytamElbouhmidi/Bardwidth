//! Bardwidth 0.9.0 | Foreground sensing on X11 and XWayland.

use super::{Frame, HEIGHT, RgbImage, WIDTH, Window, covers_monitor};
use crate::cue::{FRAME_HEIGHT, FRAME_WIDTH};
use std::{
    cell::RefCell,
    fs::File,
    io::Read,
    path::PathBuf,
    time::{Duration, Instant},
};
use x11rb::{
    connection::Connection,
    protocol::{
        randr::ConnectionExt as _,
        render::{ConnectionExt as _, CreatePictureAux, PictOp, PictType, Transform},
        xproto::{
            Atom, AtomEnum, ConnectionExt as _, ImageFormat, ImageOrder, InputFocus, MapState,
            SubwindowMode,
        },
    },
    rust_connection::RustConnection,
};

const RECONNECT: Duration = Duration::from_secs(5);
const MONITOR_REFRESH: Duration = Duration::from_secs(2);
const MAX_PARENT_DEPTH: usize = 16;
const TEXT_SIZE: [u16; 2] = [384, 216];

x11rb::atom_manager! {
    Atoms: AtomCookies {
        _NET_ACTIVE_WINDOW,
        _NET_WM_PID,
        _NET_WM_STATE,
        _NET_WM_STATE_FULLSCREEN,
        _NET_WM_NAME,
        UTF8_STRING,
    }
}

thread_local! {
    static DISPLAY: RefCell<DisplaySlot> = RefCell::new(DisplaySlot::default());
}

#[derive(Default)]
struct DisplaySlot {
    display: Option<Display>,
    retry_at: Option<Instant>,
}

fn display<T>(connect: bool, action: impl FnOnce(&mut Display) -> Option<T>) -> Option<T> {
    DISPLAY.with(|slot| {
        let mut slot = slot.borrow_mut();
        if slot.display.is_none() && connect {
            let now = Instant::now();
            if slot.retry_at.is_some_and(|retry| now < retry) {
                return None;
            }
            slot.retry_at = Some(now + RECONNECT);
            slot.display = Display::connect();
        }
        let connection = slot.display.as_mut()?;
        let result = action(connection);
        if result.is_none() && connection.conn.poll_for_event().is_err() {
            slot.display = None;
            slot.retry_at = Some(Instant::now() + RECONNECT);
        }
        result
    })
}

#[derive(Clone, Copy)]
struct Active {
    window: Window,
    focus: u32,
    visual: u32,
}

struct Display {
    conn: RustConnection,
    root: u32,
    screen: usize,
    root_size: [i32; 2],
    monitors: Vec<[i32; 4]>,
    last_monitors: Option<Instant>,
    atoms: Atoms,
    active: Option<Active>,
    render: Option<Painter>,
    render_checked: bool,
}

impl Display {
    fn connect() -> Option<Self> {
        let (conn, screen) = RustConnection::connect(None).ok()?;
        let info = conn.setup().roots.get(screen)?;
        let root = info.root;
        let root_size = [
            i32::from(info.width_in_pixels),
            i32::from(info.height_in_pixels),
        ];
        let atoms = Atoms::new(&conn).ok()?.reply().ok()?;
        Some(Self {
            conn,
            root,
            screen,
            root_size,
            monitors: Vec::new(),
            last_monitors: None,
            atoms,
            active: None,
            render: None,
            render_checked: false,
        })
    }

    fn property32(&self, window: u32, property: Atom, kind: AtomEnum) -> Option<u32> {
        self.conn
            .get_property(false, window, property, kind, 0, 1)
            .ok()?
            .reply()
            .ok()?
            .value32()?
            .next()
    }

    fn keyboard_focus(&self) -> Option<u32> {
        let id = self.conn.get_input_focus().ok()?.reply().ok()?.focus;
        (id != x11rb::NONE
            && id != u32::from(u8::from(InputFocus::POINTER_ROOT))
            && id != self.root)
            .then_some(id)
    }

    fn parent(&self, window: u32) -> Option<u32> {
        let result = self.conn.query_tree(window).ok()?.reply().ok()?;
        (result.root == self.root && result.parent != x11rb::NONE).then_some(result.parent)
    }

    fn is_child_of(&self, mut child: u32, ancestor: u32) -> bool {
        for _ in 0..MAX_PARENT_DEPTH {
            if child == ancestor {
                return true;
            }
            let Some(parent) = self.parent(child) else {
                return false;
            };
            if parent == self.root {
                return false;
            }
            child = parent;
        }
        false
    }

    fn client_for_focus(&self, mut window: u32) -> u32 {
        let mut fallback = window;
        for _ in 0..MAX_PARENT_DEPTH {
            if self
                .property32(window, self.atoms._NET_WM_PID, AtomEnum::CARDINAL)
                .is_some()
                || self
                    .property_bytes(window, AtomEnum::WM_CLASS.into(), AtomEnum::STRING.into())
                    .is_some()
            {
                return window;
            }
            let Some(parent) = self.parent(window) else {
                break;
            };
            if parent == self.root {
                break;
            }
            fallback = parent;
            window = parent;
        }
        fallback
    }

    fn foreground(&mut self) -> Option<Window> {
        let previous = self.active.take();
        let focus = self.keyboard_focus()?;
        let wm_active = self
            .property32(self.root, self.atoms._NET_ACTIVE_WINDOW, AtomEnum::WINDOW)
            .filter(|&id| id != x11rb::NONE && id != self.root);
        let handle = match wm_active {
            Some(id) if id == focus => id,
            Some(id)
                if previous.is_some_and(|last| {
                    last.window.handle == id as usize && last.focus == focus
                }) =>
            {
                id
            }
            Some(id) if self.is_child_of(focus, id) => id,
            _ => self.client_for_focus(focus),
        };
        let attrs = self.conn.get_window_attributes(handle).ok()?.reply().ok()?;
        if attrs.map_state != MapState::VIEWABLE {
            return None;
        }
        let pid = self
            .property32(handle, self.atoms._NET_WM_PID, AtomEnum::CARDINAL)
            .unwrap_or(0);
        if pid == std::process::id() {
            return None;
        }
        let window = Window {
            handle: handle as usize,
            pid,
        };
        self.active = Some(Active {
            window,
            focus,
            visual: attrs.visual,
        });
        Some(window)
    }

    fn property_bytes(&self, window: u32, property: Atom, kind: Atom) -> Option<Vec<u8>> {
        let response = self
            .conn
            .get_property(false, window, property, kind, 0, 256)
            .ok()?
            .reply()
            .ok()?;
        (response.format == 8 && !response.value.is_empty()).then_some(response.value)
    }

    fn title(&self, window: Window) -> Option<String> {
        if !self.is_current(window) {
            return None;
        }
        let handle = window.handle as u32;
        let bytes = self
            .property_bytes(handle, self.atoms._NET_WM_NAME, self.atoms.UTF8_STRING)
            .or_else(|| {
                self.property_bytes(handle, AtomEnum::WM_NAME.into(), AtomEnum::ANY.into())
            })?;
        Some(String::from_utf8_lossy(&bytes).into_owned())
    }

    fn fallback_executable(&self) -> Option<String> {
        let active = self.active?;
        let value = self.property_bytes(
            active.window.handle as u32,
            AtomEnum::WM_CLASS.into(),
            AtomEnum::STRING.into(),
        )?;
        value
            .split(|&b| b == 0)
            .find(|part| !part.is_empty())
            .map(|part| String::from_utf8_lossy(part).into_owned())
    }

    fn is_current(&self, window: Window) -> bool {
        self.active
            .filter(|active| active.window == window)
            .is_some_and(|active| self.keyboard_focus() == Some(active.focus))
    }

    fn update_monitors(&mut self) {
        let now = Instant::now();
        if self
            .last_monitors
            .is_some_and(|last| now.duration_since(last) < MONITOR_REFRESH)
        {
            return;
        }
        self.last_monitors = Some(now);
        if let Some(reply) = self
            .conn
            .randr_get_monitors(self.root, true)
            .ok()
            .and_then(|cookie| cookie.reply().ok())
        {
            self.monitors = reply
                .monitors
                .into_iter()
                .map(|m| {
                    let [x, y] = [i32::from(m.x), i32::from(m.y)];
                    [x, y, x + i32::from(m.width), y + i32::from(m.height)]
                })
                .collect();
        }
        if self.monitors.is_empty() {
            if let Some(g) = self
                .conn
                .get_geometry(self.root)
                .ok()
                .and_then(|r| r.reply().ok())
            {
                self.root_size = [i32::from(g.width), i32::from(g.height)];
            }
            self.monitors
                .push([0, 0, self.root_size[0], self.root_size[1]]);
        }
    }

    fn fullscreen(&mut self, window: Window) -> Option<bool> {
        let handle = window.handle as u32;
        let state = self
            .conn
            .get_property(
                false,
                handle,
                self.atoms._NET_WM_STATE,
                AtomEnum::ATOM,
                0,
                32,
            )
            .ok()?
            .reply()
            .ok()?;
        if state.value32().is_some_and(|mut states| {
            states.any(|state| state == self.atoms._NET_WM_STATE_FULLSCREEN)
        }) {
            return Some(true);
        }
        let shape_request = self.conn.get_geometry(handle).ok()?;
        let position_request = self
            .conn
            .translate_coordinates(handle, self.root, 0, 0)
            .ok()?;
        let shape = shape_request.reply().ok()?;
        let position = position_request.reply().ok()?;
        if !position.same_screen {
            return Some(false);
        }
        let [x, y] = [i32::from(position.dst_x), i32::from(position.dst_y)];
        let bounds = [
            x,
            y,
            x + i32::from(shape.width),
            y + i32::from(shape.height),
        ];
        self.update_monitors();
        Some(
            self.monitors
                .iter()
                .any(|&monitor| covers_monitor(bounds, monitor, 96)),
        )
    }

    fn capture(&mut self, window: Window, size: [u16; 2], center: bool) -> Option<RgbImage> {
        let active = self.active.filter(|a| a.window == window)?;
        if !self.is_current(window) {
            return None;
        }
        if !self.render_checked {
            self.render_checked = true;
            self.render = Painter::new(&self.conn, self.screen);
        }
        let handle = window.handle as u32;
        let geometry = self.conn.get_geometry(handle).ok()?.reply().ok()?;
        if geometry.width < 320 || geometry.height < 180 {
            return None;
        }
        let [w, h] = [geometry.width, geometry.height];
        let area = if center {
            let [cw, ch] = [(w / 2).min(640), (h / 2).min(360)];
            [(w - cw) / 2, (h - ch) / 2, cw, ch]
        } else {
            [0, 0, w, h]
        };
        let painter = self.render.as_mut()?;
        let image = painter.copy(&self.conn, self.root, active, area, size)?;
        self.is_current(window).then_some(image)
    }
}

pub(super) fn foreground() -> Option<Window> {
    display(true, Display::foreground)
}

pub(super) fn title(window: Window) -> Option<String> {
    display(false, |display| display.title(window))
}

pub(super) fn fullscreen(window: Window) -> bool {
    display(false, |display| display.fullscreen(window)).unwrap_or(false)
}

pub(super) fn executable(pid: u32) -> Option<String> {
    let path = PathBuf::from(format!("/proc/{pid}/exe"));
    let exe = path.read_link().ok().and_then(|path| {
        let mut name = path.file_name()?.to_string_lossy().into_owned();
        if let Some(original) = name.strip_suffix(" (deleted)") {
            name = original.to_owned();
        }
        Some(name)
    });
    if let Some(name) = exe {
        let wine_loader = matches!(
            name.as_str(),
            "wine" | "wine64" | "wine-preloader" | "wine64-preloader" | "wine-pthread"
        );
        if !wine_loader {
            return Some(name);
        }
        if let Some(game) = wine_target(pid) {
            return Some(game);
        }
    }
    display(false, |display| display.fallback_executable())
}

fn wine_target(pid: u32) -> Option<String> {
    let file = File::open(format!("/proc/{pid}/cmdline")).ok()?;
    let mut arguments = Vec::new();
    if file.take(4096).read_to_end(&mut arguments).ok()? == 0 {
        return None;
    }
    arguments.split(|&byte| byte == 0).find_map(|argument| {
        let path = std::str::from_utf8(argument).ok()?.trim_matches('"');
        let name = path.rsplit(['\\', '/']).next()?;
        name.to_ascii_lowercase()
            .ends_with(".exe")
            .then(|| name.to_owned())
    })
}

#[derive(Default)]
pub(super) struct Capture {}

impl Capture {
    pub(super) fn clear_visual(&mut self) {}

    pub(super) fn sample(
        &mut self,
        window: Window,
        visual: bool,
    ) -> (Option<Frame>, Option<RgbImage>) {
        let Some((motion, visual)) = display(false, |display| {
            let motion = display
                .capture(window, [WIDTH as u16, HEIGHT as u16], true)
                .map(|image| {
                    std::array::from_fn(|i| {
                        let [r, g, b] = image.as_raw()[i * 3..i * 3 + 3].try_into().unwrap();
                        ((29 * u32::from(b) + 150 * u32::from(g) + 77 * u32::from(r)) >> 8) as u8
                    })
                });
            let visual = if visual {
                display.capture(window, [FRAME_WIDTH as u16, FRAME_HEIGHT as u16], false)
            } else {
                None
            };
            (motion.is_some() || visual.is_some()).then_some((motion, visual))
        }) else {
            return (None, None);
        };
        (motion, visual)
    }

    pub(super) fn text_sample(&mut self, window: Window) -> Option<RgbImage> {
        display(false, |display| display.capture(window, TEXT_SIZE, false))
    }
}

struct Surface {
    picture: u32,
    pixmap: u32,
    size: [u16; 2],
}

struct Painter {
    visuals: Vec<(u32, u32)>,
    format: u32,
    bytes_per_pixel: usize,
    row_pad: usize,
    little_endian: bool,
    source: Option<(u32, u32)>,
    surfaces: Vec<Surface>,
}

fn fixed(value: f64) -> Option<i32> {
    let raw = value * 65536.;
    (raw.is_finite() && raw >= f64::from(i32::MIN) && raw <= f64::from(i32::MAX))
        .then_some(raw.round() as i32)
}

impl Painter {
    fn new(conn: &RustConnection, screen: usize) -> Option<Self> {
        let pict = conn.render_query_pict_formats().ok()?.reply().ok()?;
        let visuals = pict
            .screens
            .get(screen)?
            .depths
            .iter()
            .flat_map(|depth| depth.visuals.iter().map(|v| (v.visual, v.format)))
            .collect();
        let rgb = pict.formats.iter().find(|f| {
            f.type_ == PictType::DIRECT
                && f.depth == 24
                && f.direct.red_shift == 16
                && f.direct.green_shift == 8
                && f.direct.blue_shift == 0
                && f.direct.red_mask == 255
                && f.direct.green_mask == 255
                && f.direct.blue_mask == 255
        })?;
        let native = conn.setup().pixmap_formats.iter().find(|f| f.depth == 24)?;
        let bytes_per_pixel = usize::from(native.bits_per_pixel.checked_div(8)?);
        let row_pad = usize::from(native.scanline_pad.checked_div(8)?);
        if !matches!(bytes_per_pixel, 3 | 4) || row_pad == 0 {
            return None;
        }
        Some(Self {
            visuals,
            format: rgb.id,
            bytes_per_pixel,
            row_pad,
            little_endian: conn.setup().image_byte_order == ImageOrder::LSB_FIRST,
            source: None,
            surfaces: Vec::new(),
        })
    }

    fn source(&mut self, conn: &RustConnection, active: Active) -> Option<u32> {
        let handle = active.window.handle as u32;
        if let Some((window, picture)) = self.source.take() {
            if window == handle {
                self.source = Some((window, picture));
                return Some(picture);
            }
            let _ = conn.render_free_picture(picture);
        }
        let (_, format) = self
            .visuals
            .iter()
            .find(|&(visual, _)| *visual == active.visual)?;
        let picture = conn.generate_id().ok()?;
        let options = CreatePictureAux::new().subwindowmode(SubwindowMode::INCLUDE_INFERIORS);
        conn.render_create_picture(picture, handle, *format, &options)
            .ok()?
            .check()
            .ok()?;
        if conn
            .render_set_picture_filter(picture, b"bilinear", &[])
            .ok()?
            .check()
            .is_err()
        {
            let _ = conn.render_free_picture(picture);
            return None;
        }
        self.source = Some((handle, picture));
        Some(picture)
    }

    fn surface(&mut self, conn: &RustConnection, root: u32, size: [u16; 2]) -> Option<&Surface> {
        if let Some(i) = self
            .surfaces
            .iter()
            .position(|surface| surface.size == size)
        {
            return self.surfaces.get(i);
        }
        let [width, height] = size;
        let pixmap = conn.generate_id().ok()?;
        let picture = conn.generate_id().ok()?;
        conn.create_pixmap(24, pixmap, root, width, height)
            .ok()?
            .check()
            .ok()?;
        let result = conn
            .render_create_picture(picture, pixmap, self.format, &CreatePictureAux::new())
            .ok()?
            .check();
        if result.is_err() {
            let _ = conn.free_pixmap(pixmap);
            return None;
        }
        self.surfaces.push(Surface {
            picture,
            pixmap,
            size,
        });
        self.surfaces.last()
    }

    fn copy(
        &mut self,
        conn: &RustConnection,
        root: u32,
        active: Active,
        area: [u16; 4],
        size: [u16; 2],
    ) -> Option<RgbImage> {
        let source = self.source(conn, active)?;
        let surface = self.surface(conn, root, size)?;
        let [left, top, sw, sh] = area;
        let [w, h] = size;
        conn.render_set_picture_transform(
            source,
            Transform {
                matrix11: fixed(f64::from(sw) / f64::from(w))?,
                matrix12: 0,
                matrix13: fixed(f64::from(left))?,
                matrix21: 0,
                matrix22: fixed(f64::from(sh) / f64::from(h))?,
                matrix23: fixed(f64::from(top))?,
                matrix31: 0,
                matrix32: 0,
                matrix33: 1 << 16,
            },
        )
        .ok()?
        .check()
        .ok()?;
        conn.render_composite(
            PictOp::SRC,
            source,
            x11rb::NONE,
            surface.picture,
            0,
            0,
            0,
            0,
            0,
            0,
            w,
            h,
        )
        .ok()?
        .check()
        .ok()?;
        let result = conn
            .get_image(ImageFormat::Z_PIXMAP, surface.pixmap, 0, 0, w, h, u32::MAX)
            .ok()?
            .reply()
            .ok()?;
        let row_bytes = usize::from(w) * self.bytes_per_pixel;
        let stride = row_bytes.div_ceil(self.row_pad) * self.row_pad;
        if result.depth != 24 || result.data.len() < stride * usize::from(h) {
            return None;
        }
        let mut rgb = Vec::with_capacity(usize::from(w) * usize::from(h) * 3);
        for row in result.data.chunks_exact(stride).take(usize::from(h)) {
            for pixel in row[..row_bytes].chunks_exact(self.bytes_per_pixel) {
                if self.little_endian {
                    rgb.extend_from_slice(&[pixel[2], pixel[1], pixel[0]]);
                } else {
                    let offset = self.bytes_per_pixel - 3;
                    rgb.extend_from_slice(&pixel[offset..offset + 3]);
                }
            }
        }
        if !rgb.iter().any(|&channel| channel > 3) {
            return None;
        }
        RgbImage::from_raw(u32::from(w), u32::from(h), rgb)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use x11rb::{
        protocol::xproto::{CreateGCAux, CreateWindowAux, Rectangle, WindowClass},
        wrapper::ConnectionExt as _,
    };

    #[test]
    #[ignore = "requires a dedicated X11 server such as Xvfb"]
    fn linux_can_capture_an_active_x11_window() {
        let (conn, screen) = RustConnection::connect(None).unwrap();
        let info = &conn.setup().roots[screen];
        let root = info.root;
        let handle = conn.generate_id().unwrap();
        let window = CreateWindowAux::new().background_pixel(0x0096_5128);
        conn.create_window(
            x11rb::COPY_DEPTH_FROM_PARENT,
            handle,
            root,
            0,
            0,
            info.width_in_pixels,
            info.height_in_pixels,
            0,
            WindowClass::INPUT_OUTPUT,
            0,
            &window,
        )
        .unwrap()
        .check()
        .unwrap();
        let atoms = Atoms::new(&conn).unwrap().reply().unwrap();
        conn.change_property32(
            x11rb::protocol::xproto::PropMode::REPLACE,
            root,
            atoms._NET_ACTIVE_WINDOW,
            AtomEnum::WINDOW,
            &[handle],
        )
        .unwrap()
        .check()
        .unwrap();
        conn.change_property32(
            x11rb::protocol::xproto::PropMode::REPLACE,
            handle,
            atoms._NET_WM_PID,
            AtomEnum::CARDINAL,
            &[u32::MAX],
        )
        .unwrap()
        .check()
        .unwrap();
        conn.change_property8(
            x11rb::protocol::xproto::PropMode::REPLACE,
            handle,
            atoms._NET_WM_NAME,
            atoms.UTF8_STRING,
            b"Bardwidth X11 capture fixture",
        )
        .unwrap()
        .check()
        .unwrap();
        conn.map_window(handle).unwrap().check().unwrap();
        let gc = conn.generate_id().unwrap();
        conn.create_gc(gc, handle, &CreateGCAux::new().foreground(0x0012_b767))
            .unwrap()
            .check()
            .unwrap();
        conn.poly_fill_rectangle(
            handle,
            gc,
            &[Rectangle {
                x: (info.width_in_pixels * 4 / 5) as i16,
                y: (info.height_in_pixels * 4 / 5) as i16,
                width: info.width_in_pixels / 5,
                height: info.height_in_pixels / 5,
            }],
        )
        .unwrap()
        .check()
        .unwrap();
        conn.set_input_focus(InputFocus::PARENT, handle, x11rb::CURRENT_TIME)
            .unwrap()
            .check()
            .unwrap();

        let front = foreground().expect("detect the fixture as the focused window");
        assert_eq!(front.handle, handle as usize);
        assert!(fullscreen(front));
        assert_eq!(
            title(front).as_deref(),
            Some("Bardwidth X11 capture fixture")
        );
        let mut sensor = crate::game::GameSensor::default();
        sensor.set_visual_sampling(true);
        assert!(
            sensor
                .poll(true, crate::game::TargetMode::Automatic, &[], false)
                .is_some()
        );
        assert_eq!(sensor.sampled_window(), Some(front));
        assert_eq!(sensor.executable(), None);
        assert_eq!(sensor.display_name(), Some("Bardwidth X11 capture fixture"));
        assert!(sensor.take_visual_sample().is_some());
        let mut capture = Capture::default();
        let (motion, visual) = capture.sample(front, true);
        assert_eq!(motion.unwrap()[WIDTH * HEIGHT / 2], 97);
        let visual = visual.unwrap();
        assert_eq!(visual.dimensions(), (FRAME_WIDTH, FRAME_HEIGHT));
        assert_eq!(
            visual.get_pixel(FRAME_WIDTH / 2, FRAME_HEIGHT / 2).0,
            [150, 81, 40]
        );
        assert_eq!(
            visual
                .get_pixel(FRAME_WIDTH * 9 / 10, FRAME_HEIGHT * 9 / 10)
                .0,
            [18, 183, 103],
        );
        let text = capture.text_sample(front).unwrap();
        assert_eq!(text.dimensions(), (384, 216));
        assert_eq!(text.get_pixel(340, 190).0, [18, 183, 103]);

        // Keep an old WM property to simulate a compositor giving focus to another desktop.
        conn.set_input_focus(
            InputFocus::POINTER_ROOT,
            u32::from(u8::from(InputFocus::POINTER_ROOT)),
            x11rb::CURRENT_TIME,
        )
        .unwrap()
        .check()
        .unwrap();
        assert!(foreground().is_none());
        assert!(capture.sample(front, true).0.is_none());
    }
}
