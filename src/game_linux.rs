//! Bardwidth v0.20.0 | Bounded X11 context capture with guarded visible viewports.

use super::{
    CaptureAccess, CaptureIssue, CaptureView, Executable, Frame, HEIGHT, MAX_START_WINDOWS,
    Monitor, RgbImage, StartCandidate, TextRegion, WIDTH, Window, covers_monitor,
    exposed_start_area, has_visible_pixels, text_sample_geometry,
};
use crate::auto_cues::{SAMPLE_HEIGHT as FRAME_HEIGHT, SAMPLE_WIDTH as FRAME_WIDTH};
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
        render::{Color, ConnectionExt as _, CreatePictureAux, PictOp, PictType, Transform},
        xproto::{
            Atom, AtomEnum, ConnectionExt as _, ImageFormat, ImageOrder, InputFocus, MapState,
            Rectangle, SubwindowMode,
        },
    },
    rust_connection::RustConnection,
};

const RECONNECT: Duration = Duration::from_secs(5);
const MONITOR_REFRESH: Duration = Duration::from_secs(2);
const MAX_PARENT_DEPTH: usize = 16;

#[derive(Clone, Copy)]
enum Sample {
    Motion,
    Visual,
    Text(TextRegion),
}

x11rb::atom_manager! {
    Atoms: AtomCookies {
        _NET_ACTIVE_WINDOW,
        _NET_CLIENT_LIST_STACKING,
        _NET_CURRENT_DESKTOP,
        _NET_WM_DESKTOP,
        _NET_WM_PID,
        _NET_WM_STATE,
        _NET_WM_STATE_FULLSCREEN,
        _NET_WM_STATE_HIDDEN,
        _NET_WM_NAME,
        STEAM_GAME,
        _STEAM_GAME,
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
    monitors: Vec<Monitor>,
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
        let pid = self.process_of(handle).unwrap_or(0);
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

    /// The process behind a window. Old games do not name it, and packaged games can give the
    /// number they have inside their package, so the X server is asked as well.
    fn process_of(&self, window: u32) -> Option<u32> {
        use x11rb::protocol::res::{ClientIdMask, ClientIdSpec, ConnectionExt as _};
        let named = self.property32(window, self.atoms._NET_WM_PID, AtomEnum::CARDINAL);
        if named.is_some_and(|pid| std::fs::read_link(format!("/proc/{pid}/exe")).is_ok()) {
            return named;
        }
        let connected = || {
            let reply = self
                .conn
                .res_query_client_ids(&[ClientIdSpec {
                    client: window,
                    mask: ClientIdMask::LOCAL_CLIENT_PID,
                }])
                .ok()?
                .reply()
                .ok()?;
            reply
                .ids
                .iter()
                .find_map(|id| id.value.first().copied())
                .filter(|pid| *pid != 0 && *pid != std::process::id())
        };
        connected().or(named)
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
        self.read_title(window.handle as u32)
    }

    fn read_title(&self, handle: u32) -> Option<String> {
        let bytes = self
            .property_bytes(handle, self.atoms._NET_WM_NAME, self.atoms.UTF8_STRING)
            .or_else(|| {
                self.property_bytes(handle, AtomEnum::WM_NAME.into(), AtomEnum::ANY.into())
            })?;
        Some(String::from_utf8_lossy(&bytes).into_owned())
    }

    fn start_bounds(&self, handle: u32) -> Option<[i32; 4]> {
        let attrs = self.conn.get_window_attributes(handle).ok()?.reply().ok()?;
        if attrs.map_state != MapState::VIEWABLE || attrs.override_redirect {
            return None;
        }
        let current = self.property32(
            self.root,
            self.atoms._NET_CURRENT_DESKTOP,
            AtomEnum::CARDINAL,
        );
        let desktop = self.property32(handle, self.atoms._NET_WM_DESKTOP, AtomEnum::CARDINAL);
        if current
            .zip(desktop)
            .is_some_and(|(current, desktop)| desktop != u32::MAX && current != desktop)
        {
            return None;
        }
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
        if state
            .value32()
            .is_some_and(|mut states| states.any(|state| state == self.atoms._NET_WM_STATE_HIDDEN))
        {
            return None;
        }
        let shape = self.conn.get_geometry(handle).ok()?.reply().ok()?;
        let position = self
            .conn
            .translate_coordinates(handle, self.root, 0, 0)
            .ok()?
            .reply()
            .ok()?;
        if !position.same_screen {
            return None;
        }
        let [x, y] = [i32::from(position.dst_x), i32::from(position.dst_y)];
        Some([
            x.max(0),
            y.max(0),
            (x + i32::from(shape.width)).min(self.root_size[0]),
            (y + i32::from(shape.height)).min(self.root_size[1]),
        ])
    }

    fn start_candidate(&mut self, handle: u32, foreground: bool) -> Option<StartCandidate> {
        let pid = self.process_of(handle).unwrap_or(0);
        if pid == std::process::id() {
            return None;
        }
        let class = self.property_bytes(handle, AtomEnum::WM_CLASS.into(), AtomEnum::STRING.into());
        let image = process_executable(pid).or_else(|| {
            class
                .as_ref()?
                .split(|&byte| byte == 0)
                .find(|part| !part.is_empty())
                .map(|name| Executable {
                    name: String::from_utf8_lossy(name).into_owned(),
                    path: None,
                    launch_directory: None,
                })
        });
        let steam_id = self
            .property32(handle, self.atoms.STEAM_GAME, AtomEnum::CARDINAL)
            .or_else(|| self.property32(handle, self.atoms._STEAM_GAME, AtomEnum::CARDINAL))
            .filter(|&id| id != 0)
            .or_else(|| class.as_deref().and_then(steam_class_app_id));
        let window = Window {
            handle: handle as usize,
            pid,
        };
        Some(StartCandidate {
            window,
            image,
            title: self.read_title(handle),
            steam_id,
            fullscreen: self.fullscreen(window).unwrap_or(false),
            foreground,
        })
    }

    fn start_candidates(&mut self) -> Option<Vec<StartCandidate>> {
        if let Some(window) = self.foreground() {
            return Some(
                self.start_candidate(window.handle as u32, true)
                    .into_iter()
                    .collect(),
            );
        }
        let focus = self.keyboard_focus()?;
        let own = self.client_for_focus(focus);
        if self.property32(own, self.atoms._NET_WM_PID, AtomEnum::CARDINAL)
            != Some(std::process::id())
        {
            return None;
        }
        self.update_monitors();
        let stacking = self
            .conn
            .get_property(
                false,
                self.root,
                self.atoms._NET_CLIENT_LIST_STACKING,
                AtomEnum::WINDOW,
                0,
                (MAX_START_WINDOWS * 4) as u32,
            )
            .ok()?
            .reply()
            .ok()?;
        let listed = stacking
            .value32()
            .map(|items| items.collect::<Vec<_>>())
            .unwrap_or_default();
        let listed = if listed.is_empty() {
            self.conn.query_tree(self.root).ok()?.reply().ok()?.children
        } else {
            listed
        };
        let index = listed.iter().position(|&window| window == own)?;
        let mut occluders: Vec<_> = listed[index..]
            .iter()
            .rev()
            .take(MAX_START_WINDOWS)
            .filter_map(|&window| self.start_bounds(window))
            .collect();
        let mut candidates = Vec::new();
        for &handle in listed[..index].iter().rev().take(MAX_START_WINDOWS) {
            let Some(bounds) = self.start_bounds(handle) else {
                continue;
            };
            if exposed_start_area(bounds, &occluders)
                && let Some(candidate) = self.start_candidate(handle, false)
            {
                candidates.push(candidate);
            }
            occluders.push(bounds);
        }
        (self.keyboard_focus() == Some(focus)).then_some(candidates)
    }

    fn source_candidates(&mut self) -> Option<Vec<StartCandidate>> {
        if !native_visibility_available() {
            return Some(Vec::new());
        }
        let listed = self
            .conn
            .get_property(
                false,
                self.root,
                self.atoms._NET_CLIENT_LIST_STACKING,
                AtomEnum::WINDOW,
                0,
                MAX_START_WINDOWS as u32,
            )
            .ok()?
            .reply()
            .ok()?;
        let listed = listed
            .value32()
            .map(|items| items.collect::<Vec<_>>())
            .unwrap_or_default();
        let listed = if listed.is_empty() {
            self.conn.query_tree(self.root).ok()?.reply().ok()?.children
        } else {
            listed
        };
        let foreground = self.foreground();
        let mut candidates = Vec::new();
        for handle in listed.into_iter().rev().take(MAX_START_WINDOWS) {
            let Some(bounds) = self.start_bounds(handle) else {
                continue;
            };
            if bounds[2] - bounds[0] < 320 || bounds[3] - bounds[1] < 180 {
                continue;
            }
            if let Some(candidate) = self.start_candidate(
                handle,
                foreground.is_some_and(|window| window.handle == handle as usize),
            ) && candidate
                .title
                .as_ref()
                .is_some_and(|title| !title.trim().is_empty())
            {
                candidates.push(candidate);
            }
        }
        Some(candidates)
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

    fn visible_bounds(&self, handle: u32) -> Option<[i32; 4]> {
        let attrs = self.conn.get_window_attributes(handle).ok()?.reply().ok()?;
        if attrs.map_state != MapState::VIEWABLE {
            return None;
        }
        let geometry = self.conn.get_geometry(handle).ok()?.reply().ok()?;
        let position = self
            .conn
            .translate_coordinates(handle, self.root, 0, 0)
            .ok()?
            .reply()
            .ok()?;
        if !position.same_screen {
            return None;
        }
        let x = i32::from(position.dst_x);
        let y = i32::from(position.dst_y);
        Some([
            x,
            y,
            x + i32::from(geometry.width),
            y + i32::from(geometry.height),
        ])
    }

    fn window_view(&self, window: Window) -> Result<CaptureView, CaptureIssue> {
        if !native_visibility_available() {
            return Err(CaptureIssue::ExplicitSourceRequired);
        }
        let handle = u32::try_from(window.handle).map_err(|_| CaptureIssue::SourceClosed)?;
        let attrs = self
            .conn
            .get_window_attributes(handle)
            .ok()
            .and_then(|reply| reply.reply().ok())
            .ok_or(CaptureIssue::SourceClosed)?;
        if self.process_of(handle).unwrap_or(0) != window.pid {
            return Err(CaptureIssue::SourceClosed);
        }
        if attrs.map_state != MapState::VIEWABLE {
            return Err(CaptureIssue::SourceHidden);
        }
        let current = self.property32(
            self.root,
            self.atoms._NET_CURRENT_DESKTOP,
            AtomEnum::CARDINAL,
        );
        let desktop = self.property32(handle, self.atoms._NET_WM_DESKTOP, AtomEnum::CARDINAL);
        if current
            .zip(desktop)
            .is_some_and(|(current, desktop)| desktop != u32::MAX && current != desktop)
        {
            return Err(CaptureIssue::SourceHidden);
        }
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
            .ok()
            .and_then(|reply| reply.reply().ok())
            .ok_or(CaptureIssue::Unavailable)?;
        if state
            .value32()
            .is_some_and(|mut values| values.any(|value| value == self.atoms._NET_WM_STATE_HIDDEN))
        {
            return Err(CaptureIssue::SourceHidden);
        }
        let bounds = self
            .visible_bounds(handle)
            .ok_or(CaptureIssue::Unavailable)?;
        let mut top_level = handle;
        for _ in 0..MAX_PARENT_DEPTH {
            let parent = self.parent(top_level).ok_or(CaptureIssue::SourceClosed)?;
            if parent == self.root {
                break;
            }
            top_level = parent;
        }
        if self.parent(top_level) != Some(self.root) {
            return Err(CaptureIssue::Unavailable);
        }
        // QueryTree includes override-redirect popups that the EWMH client list omits.
        let stack = self
            .conn
            .query_tree(self.root)
            .ok()
            .and_then(|reply| reply.reply().ok())
            .ok_or(CaptureIssue::Unavailable)?
            .children;
        let index = stack
            .iter()
            .position(|&item| item == top_level)
            .ok_or(CaptureIssue::Unavailable)?;
        if stack.len() - index - 1 > MAX_START_WINDOWS {
            return Err(CaptureIssue::Unavailable);
        }
        let mut occluders = Vec::new();
        for &above in &stack[index + 1..] {
            let attrs = self
                .conn
                .get_window_attributes(above)
                .ok()
                .and_then(|reply| reply.reply().ok())
                .ok_or(CaptureIssue::Unavailable)?;
            if attrs.map_state == MapState::VIEWABLE {
                occluders.push(
                    self.visible_bounds(above)
                        .ok_or(CaptureIssue::Unavailable)?,
                );
            }
        }
        Ok(CaptureView {
            bounds,
            occluders,
            foreground: self.is_current(window),
        })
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
        if let Some(g) = self
            .conn
            .get_geometry(self.root)
            .ok()
            .and_then(|r| r.reply().ok())
        {
            self.root_size = [i32::from(g.width), i32::from(g.height)];
        }
        if let Some(reply) = self
            .conn
            .randr_get_monitors(self.root, true)
            .ok()
            .and_then(|cookie| cookie.reply().ok())
        {
            self.monitors = reply
                .monitors
                .into_iter()
                .filter(|monitor| monitor.width > 0 && monitor.height > 0)
                .take(32)
                .map(|m| {
                    let [x, y] = [i32::from(m.x), i32::from(m.y)];
                    let name = self
                        .conn
                        .get_atom_name(m.name)
                        .ok()
                        .and_then(|reply| reply.reply().ok())
                        .map(|reply| {
                            String::from_utf8_lossy(&reply.name)
                                .chars()
                                .take(128)
                                .collect::<String>()
                        })
                        .unwrap_or_else(|| format!("Display {}", m.name));
                    Monitor {
                        id: format!("x11:{name}"),
                        label: format!(
                            "{name} · {} × {} px{}",
                            m.width,
                            m.height,
                            if m.primary { " · Main" } else { "" }
                        ),
                        primary: m.primary,
                        bounds: [x, y, x + i32::from(m.width), y + i32::from(m.height)],
                    }
                })
                .collect();
        }
        if self.monitors.is_empty() {
            self.monitors.push(Monitor {
                id: format!("x11:screen:{}", self.screen),
                label: format!(
                    "Main display · {} × {} px",
                    self.root_size[0], self.root_size[1]
                ),
                primary: true,
                bounds: [0, 0, self.root_size[0], self.root_size[1]],
            });
        } else if !self.monitors.iter().any(|monitor| monitor.primary) {
            self.monitors[0].primary = true;
            self.monitors[0].label.push_str(" · Main");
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
                .any(|monitor| covers_monitor(bounds, monitor.bounds, 96)),
        )
    }

    fn capture(
        &mut self,
        window: Window,
        sample: Sample,
        access: CaptureAccess,
    ) -> Option<RgbImage> {
        let before = self.window_view(window).ok()?;
        if !access.background && !before.foreground {
            return None;
        }
        if !before.permits_full(access) {
            return None;
        }
        let attributes = self
            .conn
            .get_window_attributes(window.handle as u32)
            .ok()?
            .reply()
            .ok()?;
        let active = Active {
            window,
            focus: self.keyboard_focus().unwrap_or(self.root),
            visual: attributes.visual,
        };
        if !self.render_checked {
            self.render_checked = true;
            self.render = Painter::new(&self.conn, self.screen);
        }
        let handle = window.handle as u32;
        let geometry_request = self.conn.get_geometry(handle).ok()?;
        let position_request = self
            .conn
            .translate_coordinates(handle, self.root, 0, 0)
            .ok()?;
        let geometry = geometry_request.reply().ok()?;
        let position = position_request.reply().ok()?;
        if geometry.width < 320 || geometry.height < 180 {
            return None;
        }
        let [w, h] = [geometry.width, geometry.height];
        self.update_monitors();
        if !position.same_screen
            || !mostly_on_screen(
                [i32::from(position.dst_x), i32::from(position.dst_y)],
                [i32::from(w), i32::from(h)],
                self.root_size,
            )
        {
            return None;
        }
        let (area, size) = match sample {
            Sample::Motion => {
                let [cw, ch] = [(w / 2).min(640), (h / 2).min(360)];
                (
                    [(w - cw) / 2, (h - ch) / 2, cw, ch],
                    [WIDTH as u16, HEIGHT as u16],
                )
            }
            Sample::Visual => ([0, 0, w, h], [FRAME_WIDTH as u16, FRAME_HEIGHT as u16]),
            Sample::Text(region) => {
                let (area, size) = text_sample_geometry(w.into(), h.into(), region);
                (area.map(|value| value as u16), size)
            }
        };
        if !before.permits(area.map(u32::from), access) {
            return None;
        }
        let painter = self.render.as_mut()?;
        let image = painter.copy(&self.conn, self.root, active, area, size)?;
        let after = self.window_view(window).ok()?;
        (before.bounds == after.bounds
            && after.permits_full(access)
            && after.permits(area.map(u32::from), access))
        .then_some(image)
    }
}

fn mostly_on_screen(origin: [i32; 2], size: [i32; 2], root: [i32; 2]) -> bool {
    (0..2).all(|axis| {
        let start = origin[axis].max(0);
        let end = (origin[axis] + size[axis]).min(root[axis]);
        // Small negative borders are common. Large clipped regions can hide
        // the very HUD evidence that this capture is meant to provide.
        (end - start) * 10 >= size[axis] * 9
    })
}

pub(super) fn foreground() -> Option<Window> {
    display(true, Display::foreground)
}

pub(super) fn foreground_known() -> bool {
    native_visibility_available() && display(false, |_| Some(())).is_some()
}

fn native_visibility_available() -> bool {
    native_visibility_for(
        std::env::var_os("WAYLAND_DISPLAY").is_some(),
        std::env::var("XDG_SESSION_TYPE").ok().as_deref(),
    )
}

fn native_visibility_for(wayland_display: bool, session_type: Option<&str>) -> bool {
    !wayland_display && !session_type.is_some_and(|value| value.eq_ignore_ascii_case("wayland"))
}

pub(super) fn window_view(window: Window) -> Result<CaptureView, CaptureIssue> {
    display(false, |display| Some(display.window_view(window)))
        .unwrap_or(Err(CaptureIssue::Unavailable))
}

pub(super) fn visible_title(window: Window) -> Option<String> {
    display(false, |display| {
        display.window_view(window).ok()?;
        let title = display.read_title(window.handle as u32)?;
        display.window_view(window).ok()?;
        Some(title)
    })
}

pub(super) fn monitors() -> Vec<Monitor> {
    display(true, |display| {
        display.update_monitors();
        Some(display.monitors.clone())
    })
    .unwrap_or_default()
}

pub(super) fn window_bounds(window: Window) -> Option<[i32; 4]> {
    display(false, |display| {
        let handle = window.handle as u32;
        let shape = display.conn.get_geometry(handle).ok()?.reply().ok()?;
        let position = display
            .conn
            .translate_coordinates(handle, display.root, 0, 0)
            .ok()?
            .reply()
            .ok()?;
        position.same_screen.then_some([
            i32::from(position.dst_x),
            i32::from(position.dst_y),
            i32::from(position.dst_x) + i32::from(shape.width),
            i32::from(position.dst_y) + i32::from(shape.height),
        ])
    })
}

pub(super) fn start_candidates() -> Vec<StartCandidate> {
    display(true, Display::start_candidates).unwrap_or_default()
}

pub(super) fn source_candidates() -> Vec<StartCandidate> {
    display(true, Display::source_candidates).unwrap_or_default()
}

pub(super) fn source_owned(window: Window) -> bool {
    if !native_visibility_available() || window.pid == 0 {
        return false;
    }
    display(false, |display| {
        let handle = u32::try_from(window.handle).ok()?;
        display
            .conn
            .get_window_attributes(handle)
            .ok()?
            .reply()
            .ok()?;
        Some(display.process_of(handle) == Some(window.pid))
    })
    .unwrap_or(false)
}

pub(super) fn title(window: Window) -> Option<String> {
    display(false, |display| display.title(window))
}

pub(super) fn fullscreen(window: Window) -> bool {
    display(false, |display| display.fullscreen(window)).unwrap_or(false)
}

pub(super) fn steam_app_id(window: Window) -> Option<u32> {
    let id = u32::try_from(window.handle).ok()?;
    display(false, |display| {
        if !display.is_current(window) {
            return None;
        }
        // Prefer the property published by Valve Gamescope.
        display
            .property32(id, display.atoms.STEAM_GAME, AtomEnum::CARDINAL)
            .filter(|app_id| *app_id != 0)
            .or_else(|| {
                display
                    .property32(id, display.atoms._STEAM_GAME, AtomEnum::CARDINAL)
                    .filter(|app_id| *app_id != 0)
            })
            .or_else(|| {
                let class = display.property_bytes(
                    id,
                    AtomEnum::WM_CLASS.into(),
                    AtomEnum::STRING.into(),
                )?;
                steam_class_app_id(&class)
            })
    })
}

fn steam_class_app_id(value: &[u8]) -> Option<u32> {
    if value.len() > 512 {
        return None;
    }
    let mut fields = value.strip_suffix(&[0])?.split(|&byte| byte == 0);
    let instance = fields.next()?;
    let class = fields.next()?;
    if instance.is_empty() || class.is_empty() || fields.next().is_some() {
        return None;
    }

    fn field_app_id(field: &[u8]) -> Option<u32> {
        let digits = field.strip_prefix(b"steam_app_")?;
        if digits.is_empty() || digits.len() > 10 || !digits.iter().all(u8::is_ascii_digit) {
            return None;
        }
        let id = std::str::from_utf8(digits).ok()?.parse::<u32>().ok()?;
        (id != 0).then_some(id)
    }

    match (field_app_id(instance), field_app_id(class)) {
        (Some(instance_id), Some(class_id)) if instance_id != class_id => None,
        (instance_id, class_id) => instance_id.or(class_id),
    }
}

pub(super) fn executable(pid: u32) -> Option<Executable> {
    process_executable(pid).or_else(|| {
        display(false, |display| display.fallback_executable()).map(|name| Executable {
            name,
            path: None,
            launch_directory: None,
        })
    })
}

fn process_executable(pid: u32) -> Option<Executable> {
    if let Ok(path) = PathBuf::from(format!("/proc/{pid}/exe")).read_link()
        && let Some(file) = path.file_name()
    {
        let file = file.to_string_lossy();
        let name = file.strip_suffix(" (deleted)").unwrap_or(&file);
        let wine_loader = matches!(
            name,
            "wine" | "wine64" | "wine-preloader" | "wine64-preloader" | "wine-pthread"
        );
        if !wine_loader {
            return Some(Executable {
                name: name.to_owned(),
                path: Some(path),
                launch_directory: None,
            });
        }
        if let Some(game) = wine_target(pid) {
            return Some(game);
        }
    }
    None
}

fn wine_target(pid: u32) -> Option<Executable> {
    let file = File::open(format!("/proc/{pid}/cmdline")).ok()?;
    let mut arguments = Vec::new();
    if file.take(4096).read_to_end(&mut arguments).ok()? == 0 {
        return None;
    }
    arguments.split(|&byte| byte == 0).find_map(|argument| {
        let argument = std::str::from_utf8(argument).ok()?;
        wine_executable(argument, || {
            PathBuf::from(format!("/proc/{pid}/cwd")).read_link().ok()
        })
    })
}

fn wine_executable(
    argument: &str,
    working_directory: impl FnOnce() -> Option<PathBuf>,
) -> Option<Executable> {
    let path = argument.trim_matches('"');
    let name = path.rsplit(['\\', '/']).next()?;
    if name.len() <= 4 || !name.to_ascii_lowercase().ends_with(".exe") {
        return None;
    }
    let host_path = if path.starts_with('/') {
        Some(PathBuf::from(path))
    } else if let Some(rooted) = path.strip_prefix("Z:").or_else(|| path.strip_prefix("z:"))
        && rooted.starts_with(['\\', '/'])
    {
        Some(PathBuf::from(rooted.replace('\\', "/")))
    } else {
        None
    };
    // Wine paths on other drives may have no host path available. Keep the
    // working directory distinct so Steam can match the install root.
    let launch_directory = if host_path.is_none() {
        working_directory().filter(|directory| directory.is_absolute())
    } else {
        None
    };
    Some(Executable {
        name: name.to_owned(),
        path: host_path,
        launch_directory,
    })
}

#[derive(Default)]
pub(super) struct Capture {
    access: CaptureAccess,
    issue: CaptureIssue,
}

impl Capture {
    pub(super) fn set_access(&mut self, access: CaptureAccess) {
        self.access = access;
    }

    pub(super) fn issue(&self) -> CaptureIssue {
        self.issue
    }

    pub(super) fn clear_visual(&mut self) {}

    pub(super) fn sample(
        &mut self,
        window: Window,
        visual: bool,
    ) -> (Option<Frame>, Option<RgbImage>) {
        let view = match window_view(window) {
            Ok(view) => view,
            Err(issue) => {
                self.issue = issue;
                return (None, None);
            }
        };
        self.issue = if view.permits_full(self.access) {
            CaptureIssue::None
        } else {
            CaptureIssue::Occluded
        };
        if self.issue == CaptureIssue::Occluded {
            return (None, None);
        }
        let Some((motion, visual)) = display(false, |display| {
            let motion = display
                .capture(window, Sample::Motion, self.access)
                .map(|image| {
                    std::array::from_fn(|i| {
                        let [r, g, b] = image.as_raw()[i * 3..i * 3 + 3].try_into().unwrap();
                        ((29 * u32::from(b) + 150 * u32::from(g) + 77 * u32::from(r)) >> 8) as u8
                    })
                });
            let visual_frame = if visual {
                display.capture(window, Sample::Visual, self.access)
            } else {
                None
            };
            if visual
                && motion.is_some()
                && visual_frame.is_none()
                && !self.access.background
                && !display.is_current(window)
            {
                return None;
            }
            (motion.is_some() || visual_frame.is_some()).then_some((motion, visual_frame))
        }) else {
            self.issue = match window_view(window) {
                Ok(after) if !after.permits_full(self.access) => CaptureIssue::Occluded,
                Err(issue) => issue,
                Ok(_) => CaptureIssue::NoUsablePixels,
            };
            return (None, None);
        };
        match window_view(window) {
            Ok(after) if after.bounds != view.bounds => {
                self.issue = CaptureIssue::Unavailable;
                return (None, None);
            }
            Ok(after) if !after.permits_full(self.access) => {
                self.issue = CaptureIssue::Occluded;
                return (None, None);
            }
            Err(issue) => {
                self.issue = issue;
                return (None, None);
            }
            Ok(_) => {}
        }
        (motion, visual)
    }

    pub(super) fn text_sample(&mut self, window: Window, region: TextRegion) -> Option<RgbImage> {
        display(false, |display| {
            display.capture(window, Sample::Text(region), self.access)
        })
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
    source: Option<(Window, u32, u32)>,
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
        if let Some((window, visual, picture)) = self.source.take() {
            if window == active.window && visual == active.visual {
                self.source = Some((window, visual, picture));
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
        self.source = Some((active.window, active.visual, picture));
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
        // Window resizing can produce different focused-text dimensions.
        // Keep the X server allocation bounded as those sizes change.
        if self.surfaces.len() >= 10 {
            let oldest = self.surfaces.remove(0);
            let _ = conn.render_free_picture(oldest.picture);
            let _ = conn.free_pixmap(oldest.pixmap);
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
        // Send the fill and copy together. A clipped source must not leave
        // pixels from the preceding sample in the reusable destination.
        let clear = conn
            .render_fill_rectangles(
                PictOp::SRC,
                surface.picture,
                Color {
                    red: 0,
                    green: 0,
                    blue: 0,
                    alpha: u16::MAX,
                },
                &[Rectangle {
                    x: 0,
                    y: 0,
                    width: w,
                    height: h,
                }],
            )
            .ok()?;
        let transform = conn
            .render_set_picture_transform(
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
            .ok()?;
        let composite = conn
            .render_composite(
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
            .ok()?;
        let result = conn
            .get_image(ImageFormat::Z_PIXMAP, surface.pixmap, 0, 0, w, h, u32::MAX)
            .ok()?
            .reply()
            .ok()?;
        let rendered = [clear.check(), transform.check(), composite.check()];
        if rendered.iter().any(Result::is_err) {
            // The drawable can disappear between foreground lookup and rendering.
            if let Some((_, _, picture)) = self.source.take() {
                let _ = conn.render_free_picture(picture);
            }
            return None;
        }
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
        if !has_visible_pixels(
            rgb.len() / 3,
            rgb.as_chunks::<3>()
                .0
                .iter()
                .map(|pixel| pixel[0].max(pixel[1]).max(pixel[2])),
        ) {
            return None;
        }
        RgbImage::from_raw(u32::from(w), u32::from(h), rgb)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use x11rb::{
        protocol::xproto::{
            ChangeWindowAttributesAux, ConfigureWindowAux, CreateGCAux, CreateWindowAux,
            WindowClass,
        },
        wrapper::ConnectionExt as _,
    };

    #[test]
    fn native_pixels_require_global_visibility_and_wayland_uses_the_portal() {
        assert!(native_visibility_for(false, None));
        assert!(native_visibility_for(false, Some("x11")));
        assert!(!native_visibility_for(true, None));
        assert!(!native_visibility_for(true, Some("x11")));
        assert!(!native_visibility_for(false, Some("wayland")));
        assert!(!native_visibility_for(false, Some("Wayland")));
        let issue = CaptureIssue::ExplicitSourceRequired;
        let status = super::super::CaptureStatus {
            issue,
            ..Default::default()
        };
        assert!(status.label().contains("Choose a window"));
        assert!(status.detail().contains("Screen sharing"));
    }

    #[test]
    fn cropped_windows_need_most_game_pixels_to_be_visible() {
        assert!(mostly_on_screen([-4, -4], [1928, 1088], [1920, 1080]));
        assert!(mostly_on_screen([540, 450], [640, 360], [1920, 1080]));
        assert!(!mostly_on_screen([540, 900], [640, 360], [1920, 1080]));
        assert!(!mostly_on_screen([-355, 0], [640, 360], [1920, 1080]));
    }

    #[test]
    fn wine_game_paths_and_launch_directories_are_distinct() {
        let root = PathBuf::from("/library/steamapps/common/Example Game");
        let dos = wine_executable(r#""C:\Studio\Example.exe""#, || Some(root.clone())).unwrap();
        assert_eq!(dos.name, "Example.exe");
        assert_eq!(dos.path, None);
        assert_eq!(dos.launch_directory, Some(root));

        let mapped = wine_executable(
            r#""Z:\library\steamapps\common\Example Game\Example.exe""#,
            || panic!("an explicit host path should not consult the working directory"),
        )
        .unwrap();
        assert_eq!(mapped.name, "Example.exe");
        assert_eq!(
            mapped.path.as_deref(),
            Some(std::path::Path::new(
                "/library/steamapps/common/Example Game/Example.exe"
            ))
        );
        assert_eq!(mapped.launch_directory, None);
        assert!(wine_executable(".exe", || None).is_none());
        assert_eq!(
            wine_executable(r"D:\game.exe", || Some("relative".into()))
                .unwrap()
                .launch_directory,
            None
        );
    }

    #[test]
    fn steam_window_classes_need_an_exact_app_id_in_two_fields() {
        for class in [
            b"steam_app_730\0Canvas\0".as_slice(),
            b"game.exe\0steam_app_730\0",
            b"steam_app_730\0steam_app_730\0",
        ] {
            assert_eq!(steam_class_app_id(class), Some(730));
        }
        for class in [
            b"steam_app_730".as_slice(),
            b"steam_app_730\0",
            b"steam_app_730\0\0",
            b"steam_app_730\0Canvas",
            b"steam_app_730\0Canvas\0extra\0",
            b"steam_app_730\0steam_app_570\0",
            b"other-steam_app_730\0Canvas\0",
            b"Steam_app_730\0Canvas\0",
            b"steam_app_730.exe\0Canvas\0",
            b"steam_app_\0Canvas\0",
            b"steam_app_0\0Canvas\0",
            b"steam_app_+730\0Canvas\0",
            b"steam_app_4294967296\0Canvas\0",
            "steam_app_７３０\0Canvas\0".as_bytes(),
        ] {
            assert_eq!(steam_class_app_id(class), None, "{class:?}");
        }
        let mut oversized = b"steam_app_730\0".to_vec();
        oversized.extend([b'x'; 512]);
        oversized.push(0);
        assert_eq!(steam_class_app_id(&oversized), None);
    }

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
        let displays = monitors();
        assert!(displays.iter().any(|monitor| monitor.primary));
        let bounds = window_bounds(front).expect("read focused window bounds");
        assert!(crate::game::on_selected_monitor(bounds, &displays, None));
        assert!(!crate::game::on_selected_monitor(
            bounds,
            &displays,
            Some("disconnected-display")
        ));
        assert_eq!(
            title(front).as_deref(),
            Some("Bardwidth X11 capture fixture")
        );
        let set_class = |class| {
            conn.change_property8(
                x11rb::protocol::xproto::PropMode::REPLACE,
                handle,
                AtomEnum::WM_CLASS,
                AtomEnum::STRING,
                class,
            )
            .unwrap()
            .check()
            .unwrap();
        };
        set_class(b"xsteam_app_440\0game.exe\0");
        assert_eq!(steam_app_id(front), None);
        set_class(b"game.exe\0steam_app_440\0");
        assert_eq!(steam_app_id(front), Some(440));
        for (atom, id) in [(atoms._STEAM_GAME, 570), (atoms.STEAM_GAME, 730)] {
            conn.change_property32(
                x11rb::protocol::xproto::PropMode::REPLACE,
                handle,
                atom,
                AtomEnum::CARDINAL,
                &[id],
            )
            .unwrap()
            .check()
            .unwrap();
            assert_eq!(steam_app_id(front), Some(id));
        }
        for atom in [atoms._STEAM_GAME, atoms.STEAM_GAME] {
            conn.delete_property(handle, atom).unwrap().check().unwrap();
        }
        assert_eq!(steam_app_id(front), Some(440));
        conn.delete_property(handle, AtomEnum::WM_CLASS.into())
            .unwrap()
            .check()
            .unwrap();
        let mut sensor = crate::game::GameSensor::default();
        sensor.set_visual_sampling(true);
        assert!(sensor.poll(true, crate::game::TargetMode::Automatic, &[], false));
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
        let text = capture.text_sample(front, TextRegion::Full).unwrap();
        let (w, h) = text.dimensions();
        assert_eq!(
            [w as u16, h as u16],
            crate::game::context_sample_size(
                info.width_in_pixels.into(),
                info.height_in_pixels.into(),
            )
        );
        assert_eq!(text.get_pixel(w * 9 / 10, h * 9 / 10).0, [18, 183, 103]);
        for region in [TextRegion::QueueBottom, TextRegion::QueueTop] {
            let focused = capture.text_sample(front, region).unwrap();
            let (_, expected) = text_sample_geometry(
                info.width_in_pixels.into(),
                info.height_in_pixels.into(),
                region,
            );
            assert_eq!(
                focused.dimensions(),
                (expected[0].into(), expected[1].into())
            );
            let sample = focused
                .get_pixel(focused.width() * 9 / 10, focused.height() * 9 / 10)
                .0;
            assert_eq!(
                sample,
                if region == TextRegion::QueueBottom {
                    [18, 183, 103]
                } else {
                    [150, 81, 40]
                }
            );
        }

        // Clicking Play leaves Bardwidth focused. A visible game below it can
        // provide startup identity without weakening foreground pixel guards.
        let player = conn.generate_id().unwrap();
        conn.create_window(
            x11rb::COPY_DEPTH_FROM_PARENT,
            player,
            root,
            20,
            20,
            320,
            200,
            0,
            WindowClass::INPUT_OUTPUT,
            0,
            &CreateWindowAux::new().background_pixel(0x0020_2522),
        )
        .unwrap()
        .check()
        .unwrap();
        for (window, property, kind, values) in [
            (
                player,
                atoms._NET_WM_PID,
                AtomEnum::CARDINAL,
                vec![std::process::id()],
            ),
            (
                root,
                atoms._NET_ACTIVE_WINDOW,
                AtomEnum::WINDOW,
                vec![player],
            ),
            (
                root,
                atoms._NET_CLIENT_LIST_STACKING,
                AtomEnum::WINDOW,
                vec![handle, player],
            ),
        ] {
            conn.change_property32(
                x11rb::protocol::xproto::PropMode::REPLACE,
                window,
                property,
                kind,
                &values,
            )
            .unwrap()
            .check()
            .unwrap();
        }
        set_class(b"League of Legends.exe\0Game\0");
        conn.map_window(player).unwrap().check().unwrap();
        conn.set_input_focus(InputFocus::PARENT, player, x11rb::CURRENT_TIME)
            .unwrap()
            .check()
            .unwrap();
        assert!(foreground().is_none());
        assert!(capture.sample(front, true).1.is_none());
        let access = CaptureAccess {
            background: true,
            monitor: Some([
                0,
                0,
                info.width_in_pixels.into(),
                info.height_in_pixels.into(),
            ]),
        };
        capture.set_access(access);
        let covered = window_view(front).expect("read the background fixture visibility");
        assert!(!covered.foreground);
        assert!(covered.visible(access.monitor.unwrap()));
        assert!(!covered.permits_full(access));
        assert_eq!(capture.sample(front, true), (None, None));
        assert_eq!(capture.issue(), CaptureIssue::Occluded);
        for region in [
            TextRegion::Full,
            TextRegion::QueueTop,
            TextRegion::QueueBottom,
        ] {
            assert!(capture.text_sample(front, region).is_none());
        }
        let context = sensor
            .start_context(crate::game::TargetMode::Automatic, &[])
            .unwrap();
        assert_eq!(context.genre, crate::profile::GameGenre::Moba);
        assert_eq!(context.name, "League of Legends.exe");
        assert!(context.scene.is_none());
        sensor.set_excluded_targets(vec!["league of legends.exe".into()]);
        assert!(
            sensor
                .start_context(crate::game::TargetMode::Any, &[])
                .is_none()
        );
        sensor.set_excluded_targets(Vec::new());
        conn.configure_window(
            player,
            &ConfigureWindowAux::new()
                .x(0)
                .y(0)
                .width(u32::from(info.width_in_pixels))
                .height(u32::from(info.height_in_pixels)),
        )
        .unwrap()
        .check()
        .unwrap();
        assert!(
            sensor
                .start_context(crate::game::TargetMode::Automatic, &[])
                .is_none()
        );
        let split_width = u32::from(info.width_in_pixels) * 2 / 3;
        conn.configure_window(handle, &ConfigureWindowAux::new().width(split_width))
            .unwrap()
            .check()
            .unwrap();
        conn.configure_window(
            player,
            &ConfigureWindowAux::new()
                .x(split_width as i32)
                .y(20)
                .width(u32::from(info.width_in_pixels) - split_width)
                .height(200),
        )
        .unwrap()
        .check()
        .unwrap();
        let exposed = window_view(front).expect("read the fully visible split window");
        assert!(!exposed.foreground);
        assert!(exposed.permits_full(access));
        let (background_motion, background_image) = capture.sample(front, true);
        assert!(background_motion.is_some());
        let background_image = background_image.expect("capture the visible background game");
        assert_eq!(
            background_image
                .get_pixel(FRAME_WIDTH / 2, FRAME_HEIGHT / 2)
                .0,
            [150, 81, 40]
        );
        assert!(capture.text_sample(front, TextRegion::QueueTop).is_some());

        // A source picker remains usable while Bardwidth completely covers a game.
        // A live process token lets the sensor distinguish closure from missing pixels.
        struct FixtureProcess(std::process::Child);
        impl Drop for FixtureProcess {
            fn drop(&mut self) {
                let _ = self.0.kill();
                let _ = self.0.wait();
            }
        }
        let mut owner = FixtureProcess(
            std::process::Command::new("sleep")
                .arg("60")
                .spawn()
                .unwrap(),
        );
        let set_owner = |pid| {
            conn.change_property32(
                x11rb::protocol::xproto::PropMode::REPLACE,
                handle,
                atoms._NET_WM_PID,
                AtomEnum::CARDINAL,
                &[pid],
            )
            .unwrap()
            .check()
            .unwrap();
        };
        set_owner(owner.0.id());
        conn.configure_window(
            player,
            &ConfigureWindowAux::new()
                .x(0)
                .y(0)
                .width(u32::from(info.width_in_pixels))
                .height(u32::from(info.height_in_pixels)),
        )
        .unwrap()
        .check()
        .unwrap();
        let choice = sensor
            .list_pinnable_sources()
            .into_iter()
            .find(|choice| choice.window.handle == handle as usize)
            .expect("the fully covered native game appears in the explicit metadata picker");
        sensor
            .pin_source(&choice)
            .expect("pin the selected live process");
        assert!(!sensor.poll(true, crate::game::TargetMode::Selected, &[], false));
        assert_eq!(
            sensor.capture_status().mode,
            crate::game::CaptureMode::Pinned
        );
        assert_eq!(sensor.capture_status().issue, CaptureIssue::Occluded);
        assert!(sensor.take_visual_sample().is_none());
        assert!(matches!(
            sensor.capture_text_region(TextRegion::QueueTop),
            crate::game::TextCapture::Unavailable
        ));
        conn.configure_window(
            player,
            &ConfigureWindowAux::new()
                .x(split_width as i32)
                .y(20)
                .width(u32::from(info.width_in_pixels) - split_width)
                .height(200),
        )
        .unwrap()
        .check()
        .unwrap();
        sensor.last_poll = Some(Instant::now() - Duration::from_secs(3));
        assert!(sensor.poll(true, crate::game::TargetMode::Selected, &[], false));
        assert_eq!(
            sensor.sampled_window().map(|window| window.pid),
            Some(owner.0.id())
        );
        assert_eq!(
            sensor.capture_status().mode,
            crate::game::CaptureMode::Pinned
        );
        assert!(sensor.take_visual_sample().is_some());
        sensor.set_session_active(false);
        assert!(sensor.has_pinned_source());
        assert!(!sensor.poll(true, crate::game::TargetMode::Any, &[], true));
        assert_eq!(sensor.capture_status().issue, CaptureIssue::SessionInactive);
        sensor.set_session_active(true);
        assert!(sensor.poll(true, crate::game::TargetMode::Any, &[], true));
        conn.unmap_window(handle).unwrap().check().unwrap();
        sensor.last_poll = None;
        assert!(!sensor.poll(true, crate::game::TargetMode::Any, &[], true));
        assert_eq!(sensor.capture_status().issue, CaptureIssue::SourceHidden);
        assert!(sensor.pinned_source_name().is_some());
        conn.map_window(handle).unwrap().check().unwrap();
        sensor.set_excluded_targets(vec![choice.executable.clone()]);
        sensor.last_poll = None;
        assert!(!sensor.poll(true, crate::game::TargetMode::Any, &[], true));
        assert_eq!(sensor.capture_status().issue, CaptureIssue::Excluded);
        assert!(sensor.take_visual_sample().is_none());
        sensor.set_excluded_targets(Vec::new());
        owner.0.kill().unwrap();
        owner.0.wait().unwrap();
        sensor.last_poll = None;
        assert!(!sensor.poll(true, crate::game::TargetMode::Any, &[], true));
        assert_eq!(sensor.capture_status().issue, CaptureIssue::Unavailable);
        assert!(sensor.has_pinned_source());
        assert!(sensor.pinned_source_name().is_none());
        set_owner(front.pid);
        sensor.last_poll = None;
        assert!(!sensor.poll(true, crate::game::TargetMode::Any, &[], true));
        assert_eq!(sensor.capture_status().issue, CaptureIssue::Unavailable);
        sensor.clear_pinned_source();
        assert!(!sensor.has_pinned_source());
        capture.set_access(CaptureAccess::default());
        assert!(capture.sample(front, true).1.is_none());
        conn.configure_window(
            handle,
            &ConfigureWindowAux::new().width(u32::from(info.width_in_pixels)),
        )
        .unwrap()
        .check()
        .unwrap();
        conn.destroy_window(player).unwrap().check().unwrap();
        conn.delete_property(root, atoms._NET_CLIENT_LIST_STACKING)
            .unwrap()
            .check()
            .unwrap();
        conn.delete_property(handle, AtomEnum::WM_CLASS.into())
            .unwrap()
            .check()
            .unwrap();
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
        conn.set_input_focus(InputFocus::PARENT, handle, x11rb::CURRENT_TIME)
            .unwrap()
            .check()
            .unwrap();
        assert_eq!(foreground(), Some(front));

        // X11 can reuse a window ID as soon as its client disconnects.
        let picture_id =
            || display(false, |display| Some(display.render.as_ref()?.source?.2)).unwrap();
        let old_picture = picture_id();
        conn.change_property32(
            x11rb::protocol::xproto::PropMode::REPLACE,
            handle,
            atoms._NET_WM_PID,
            AtomEnum::CARDINAL,
            &[u32::MAX - 1],
        )
        .unwrap()
        .check()
        .unwrap();
        let replacement = foreground().unwrap();
        assert_eq!(replacement.handle, front.handle);
        assert_ne!(replacement.pid, front.pid);
        assert!(capture.sample(replacement, true).0.is_some());
        assert_ne!(picture_id(), old_picture);
        let front = replacement;

        // A small 4:3 game retains its native pixels and glyph proportions.
        conn.configure_window(handle, &ConfigureWindowAux::new().width(400).height(300))
            .unwrap()
            .check()
            .unwrap();
        assert_eq!(
            capture
                .text_sample(front, TextRegion::Full)
                .unwrap()
                .dimensions(),
            (400, 300)
        );

        conn.configure_window(handle, &ConfigureWindowAux::new().x(-200))
            .unwrap()
            .check()
            .unwrap();
        assert_eq!(capture.sample(front, true), (None, None));
        assert!(capture.text_sample(front, TextRegion::Full).is_none());

        conn.configure_window(handle, &ConfigureWindowAux::new().x(0))
            .unwrap()
            .check()
            .unwrap();
        conn.change_window_attributes(
            handle,
            &ChangeWindowAttributesAux::new().background_pixel(0),
        )
        .unwrap()
        .check()
        .unwrap();
        conn.clear_area(false, handle, 0, 0, 0, 0)
            .unwrap()
            .check()
            .unwrap();
        assert_eq!(capture.sample(front, true), (None, None));
        assert!(capture.text_sample(front, TextRegion::Full).is_none());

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
