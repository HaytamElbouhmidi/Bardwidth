//! Bardwidth v0.21.0 | Native navigation and menu interactions at the minimum window size.

use super::*;
use std::sync::mpsc;

const WINDOW: Vec2 = vec2(960., 600.);

struct Harness {
    ctx: Context,
    app: App,
    view: View,
    commands: mpsc::Receiver<Command>,
    time: f64,
}

impl Harness {
    fn new() -> Self {
        let ctx = Context::default();
        style(&ctx);
        ctx.set_pixels_per_point(1.);
        let mut view = View::default();
        let db = Arc::make_mut(&mut view.db);
        db.mode = SourceMode::Both;
        db.appearance.animations_enabled = false;
        let mut engine = Engine::fixture(view.clone());
        let (tx, commands) = mpsc::channel();
        engine.tx = tx;
        let app = App {
            startup_confirmed: false,
            updates: crate::update::Updates::fixture(),
            engine,
            covers: Covers::default(),
            profiles: ProfileEditor::default(),
            last_scan: Arc::default(),
            tab: Tab::NowPlaying,
            settings_section: SettingsSection::Appearance,
            dialog: None,
            search: Search::default(),
            playlist: PlaylistSelection::default(),
            block: String::new(),
            target: String::new(),
            seek: None,
            last_id: None,
            draft: None,
            appearance_pending: None,
            appearance_hex: String::new(),
            appearance_hex_source: None,
            appearance_hex_error: false,
            diagnostic_copied_until: None,
        };
        Self {
            ctx,
            app,
            view,
            commands,
            time: 0.,
        }
    }

    fn frame(&mut self, events: Vec<Event>) -> FullOutput {
        self.time += 1. / 30.;
        self.ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, WINDOW)),
                time: Some(self.time),
                events,
                focused: true,
                ..RawInput::default()
            },
            |ctx| self.app.paint(ctx, &self.view),
        )
    }

    fn click(&mut self, label: &str, left: f32, right: f32) {
        let output = self.frame(Vec::new());
        let bounds = Rect::from_min_max(pos2(left, 0.), pos2(right, WINDOW.y));
        let position = output
            .shapes
            .iter()
            .find_map(|clipped| {
                text_rect(&clipped.shape, label).filter(|rect| {
                    bounds.contains_rect(*rect) && clipped.clip_rect.contains_rect(*rect)
                })
            })
            .unwrap_or_else(|| panic!("The visible UI did not expose {label:?} at 960 × 600."))
            .center();
        let _ = self.frame(vec![Event::PointerMoved(position)]);
        for pressed in [true, false] {
            let _ = self.frame(vec![Event::PointerButton {
                pos: position,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::default(),
            }]);
        }
        let _ = self.frame(Vec::new());
    }

    fn navigate(&mut self, label: &str, expected: Tab) {
        self.click(label, 0., 176.);
        assert_eq!(self.app.tab, expected);
    }

    fn choose_page(&mut self, label: &str, expected: Tab) {
        self.click(label, 176., WINDOW.x);
        assert_eq!(self.app.tab, expected);
    }
}

fn text_rect(shape: &Shape, label: &str) -> Option<Rect> {
    match shape {
        Shape::Text(text) if text.galley.text() == label => {
            Some(Rect::from_min_size(text.pos, text.galley.size()))
        }
        Shape::Vec(shapes) => shapes.iter().find_map(|shape| text_rect(shape, label)),
        _ => None,
    }
}

#[test]
fn grouped_destinations_are_reachable_at_minimum_window_size() {
    let mut h = Harness::new();
    h.navigate("Library", Tab::Library);
    h.choose_page("Music folders", Tab::Folders);
    h.choose_page("Music filters", Tab::Filters);
    h.choose_page("Songs", Tab::Library);
    h.navigate("Playlists", Tab::Playlists);
    h.navigate("Queue", Tab::Queue);
    h.navigate("Game sync", Tab::Games);
    h.choose_page("Game rules", Tab::Profiles);
    h.choose_page("Detection", Tab::Games);
    h.navigate("Settings", Tab::Settings);
    h.click("Audio & playback", 176., WINDOW.x);
    assert_eq!(h.app.settings_section, SettingsSection::Audio);
    h.click("Backup & diagnostics", 176., WINDOW.x);
    assert_eq!(h.app.settings_section, SettingsSection::Support);
    h.click("Updates", 176., WINDOW.x);
    assert_eq!(h.app.settings_section, SettingsSection::Updates);
    h.click("Appearance", 176., WINDOW.x);
    assert_eq!(h.app.settings_section, SettingsSection::Appearance);
    h.navigate("Now playing", Tab::NowPlaying);
    let refreshes = h
        .commands
        .try_iter()
        .filter(|command| matches!(command, Command::RefreshOutputDevices))
        .count();
    assert!(
        refreshes >= 2,
        "Both settings entry and Audio must refresh the device list."
    );
}

#[test]
fn global_add_music_menu_opens_each_import_flow() {
    let mut h = Harness::new();
    h.navigate("Queue", Tab::Queue);
    for (item, expected) in [
        ("YouTube song", 0),
        ("YouTube playlist", 1),
        ("Local files or folders", 2),
    ] {
        h.click("+  Add music", 0., WINDOW.x);
        h.click(item, 0., WINDOW.x);
        assert!(matches!(
            (&h.app.dialog, expected),
            (Some(Dialog::Link { .. }), 0)
                | (Some(Dialog::Playlist { .. }), 1)
                | (Some(Dialog::Add), 2)
        ));
        h.app.dialog = None;
        let _ = h.frame(Vec::new());
    }
}

#[test]
fn music_source_menu_stays_reachable_when_navigation_scrolls() {
    let mut h = Harness::new();
    let output = h.frame(Vec::new());
    assert!(
        output.shapes.iter().any(|clipped| {
            text_rect(&clipped.shape, "Local + YouTube")
                .is_some_and(|rect| clipped.clip_rect.contains_rect(rect))
        }),
        "The music source must be visible before scrolling at 960 × 600."
    );
    let _ = h.frame(vec![
        Event::PointerMoved(pos2(100., 350.)),
        Event::MouseWheel {
            unit: MouseWheelUnit::Point,
            delta: vec2(0., -1000.),
            modifiers: Modifiers::default(),
        },
    ]);
    h.click("Local + YouTube", 0., 176.);
    h.click("Local music", 0., WINDOW.x);
    assert!(
        h.commands
            .try_iter()
            .any(|command| matches!(command, Command::Mode(SourceMode::Personal)))
    );
}
