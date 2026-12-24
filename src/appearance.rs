//! Bardwidth v1.0.0 | Saved appearance, readable accents and optional interface motion.
use eframe::egui::{
    self, Color32, Context, CornerRadius, FontId, Id, Stroke, TextStyle, ThemePreference, Ui,
    Visuals,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    System,
    Dark,
    #[default]
    #[serde(other)]
    Light,
}

impl Mode {
    pub const ALL: [Self; 3] = [Self::Light, Self::Dark, Self::System];

    pub fn label(self) -> &'static str {
        match self {
            Self::System => "Follow system",
            Self::Light => "Light",
            Self::Dark => "Dark",
        }
    }

    fn preference(self) -> ThemePreference {
        match self {
            Self::System => ThemePreference::System,
            Self::Light => ThemePreference::Light,
            Self::Dark => ThemePreference::Dark,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Theme {
    Navy,
    Teal,
    Slate,
    Amber,
    #[default]
    #[serde(other)]
    Green,
}

impl Theme {
    pub const ALL: [Self; 5] = [
        Self::Green,
        Self::Navy,
        Self::Teal,
        Self::Slate,
        Self::Amber,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Green => "Green",
            Self::Navy => "Navy",
            Self::Teal => "Teal",
            Self::Slate => "Slate",
            Self::Amber => "Amber",
        }
    }

    pub fn accent(self, dark: bool) -> [u8; 3] {
        match self {
            Self::Green if dark => [81, 227, 176],
            Self::Green => [0, 132, 61],
            Self::Navy => [18, 52, 71],
            Self::Teal => [22, 124, 128],
            Self::Slate => [146, 146, 146],
            Self::Amber => [200, 138, 0],
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default)]
pub struct Preferences {
    pub mode: Mode,
    pub theme: Theme,
    pub custom_accent: Option<[u8; 3]>,
    pub animations_enabled: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            mode: Mode::default(),
            theme: Theme::default(),
            custom_accent: None,
            animations_enabled: true,
        }
    }
}

impl Preferences {
    pub fn accent(self, dark: bool) -> [u8; 3] {
        self.custom_accent
            .unwrap_or_else(|| self.theme.accent(dark))
    }
}

const TEXT: Color32 = Color32::from_rgb(25, 29, 38);
const LIGHT: Color32 = Color32::from_rgb(244, 246, 249);
const DARK: Color32 = Color32::from_rgb(15, 18, 25);
const WHITE: Color32 = Color32::WHITE;
// A very dark foreground closes the contrast gap on medium custom colors.
const DEEP_INK: Color32 = Color32::from_rgb(4, 6, 5);
const TEXT_CONTRAST: f32 = 4.5;
const MOTION_SECONDS: f32 = 0.16;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub dark: bool,
    pub accent: Color32,
    pub hover: Color32,
    pub pale: Color32,
    pub accent_text: Color32,
    pub on_accent: Color32,
    pub text: Color32,
    pub canvas: Color32,
    pub surface: Color32,
    pub subtle: Color32,
    pub rule: Color32,
    pub muted: Color32,
    pub navy: Color32,
    pub teal: Color32,
    pub error: Color32,
    pub error_bg: Color32,
    pub warning: Color32,
    pub warning_bg: Color32,
    pub header: Color32,
    pub header_surface: Color32,
    pub header_text: Color32,
    pub header_muted: Color32,
    pub header_accent_text: Color32,
}

impl Palette {
    pub fn new(preferences: Preferences, dark: bool) -> Self {
        // Keep exact custom colors. The green preset has a brighter variant on dark surfaces.
        let green = preferences.custom_accent.is_none() && preferences.theme == Theme::Green;
        let [r, g, b] = preferences.accent(dark);
        let accent = Color32::from_rgb(r, g, b);
        let text = if dark { LIGHT } else { TEXT };
        let canvas = if dark { DARK } else { LIGHT };
        let surface = if dark { TEXT } else { WHITE };
        let subtle = if dark {
            Color32::from_rgb(35, 41, 53)
        } else {
            Color32::from_rgb(237, 241, 245)
        };
        let rule = if dark {
            Color32::from_rgb(47, 54, 67)
        } else {
            Color32::from_rgb(220, 226, 232)
        };
        let pale = blend(surface, accent, if dark { 0.13 } else { 0.085 });
        let on_accent = contrasting_text(accent);
        let candidate_hover = if green && !dark {
            Color32::from_rgb(0, 107, 53)
        } else {
            blend(
                accent,
                if luminance(on_accent) > 0.5 {
                    DARK
                } else {
                    WHITE
                },
                0.18,
            )
        };
        let hover = if contrast(on_accent, candidate_hover) >= TEXT_CONTRAST {
            candidate_hover
        } else {
            accent
        };
        let error_bg = if dark {
            Color32::from_rgb(60, 36, 36)
        } else {
            Color32::from_rgb(253, 236, 236)
        };
        let warning_bg = if dark {
            Color32::from_rgb(60, 50, 29)
        } else {
            Color32::from_rgb(255, 244, 214)
        };
        let backgrounds = [canvas, surface, subtle, pale, error_bg, warning_bg];
        Self {
            dark,
            accent,
            hover,
            pale,
            accent_text: legible(accent, &backgrounds, text),
            on_accent,
            text,
            canvas,
            surface,
            subtle,
            rule,
            muted: legible(
                if dark {
                    Color32::from_rgb(165, 175, 193)
                } else {
                    Color32::from_rgb(95, 107, 126)
                },
                &backgrounds,
                text,
            ),
            navy: legible(Color32::from_rgb(18, 52, 71), &backgrounds, text),
            teal: legible(Color32::from_rgb(22, 124, 128), &backgrounds, text),
            error: legible(Color32::from_rgb(180, 35, 24), &backgrounds, text),
            error_bg,
            warning: legible(Color32::from_rgb(200, 138, 0), &backgrounds, text),
            warning_bg,
            header: DARK,
            header_surface: DARK,
            header_text: LIGHT,
            header_muted: Color32::from_rgb(170, 180, 199),
            header_accent_text: if green {
                let [r, g, b] = preferences.accent(true);
                Color32::from_rgb(r, g, b)
            } else {
                legible(accent, &[DARK, TEXT], LIGHT)
            },
        }
    }

    fn visuals(self) -> Visuals {
        let mut visuals = if self.dark {
            Visuals::dark()
        } else {
            Visuals::light()
        };
        visuals.override_text_color = None;
        visuals.panel_fill = self.canvas;
        visuals.window_fill = self.surface;
        visuals.extreme_bg_color = self.surface;
        visuals.handle_shape = egui::style::HandleShape::Circle;
        visuals.interact_cursor = Some(egui::CursorIcon::PointingHand);
        visuals.faint_bg_color = self.subtle;
        visuals.code_bg_color = self.subtle;
        visuals.hyperlink_color = self.accent_text;
        visuals.warn_fg_color = self.warning;
        visuals.error_fg_color = self.error;
        visuals.window_stroke = Stroke::new(1_f32, self.rule);
        visuals.window_corner_radius = CornerRadius::same(12);
        visuals.menu_corner_radius = CornerRadius::same(9);
        visuals.window_shadow.color =
            Color32::from_rgba_unmultiplied(23, 27, 25, if self.dark { 96 } else { 25 });
        visuals.popup_shadow.color = visuals.window_shadow.color;
        visuals.selection.bg_fill = self.accent;
        visuals.selection.stroke = Stroke::new(1_f32, self.on_accent);
        visuals.text_cursor.stroke = Stroke::new(2_f32, self.accent_text);
        for widget in [
            &mut visuals.widgets.noninteractive,
            &mut visuals.widgets.inactive,
            &mut visuals.widgets.hovered,
            &mut visuals.widgets.active,
            &mut visuals.widgets.open,
        ] {
            widget.corner_radius = CornerRadius::same(8);
            widget.expansion = 0.;
            widget.bg_stroke = Stroke::new(1_f32, self.rule);
            widget.fg_stroke = Stroke::new(1_f32, self.text);
        }
        visuals.widgets.noninteractive.bg_fill = self.surface;
        visuals.widgets.noninteractive.weak_bg_fill = self.surface;
        visuals.widgets.inactive.bg_fill = self.subtle;
        visuals.widgets.inactive.bg_stroke = Stroke::NONE;
        visuals.widgets.inactive.weak_bg_fill = self.subtle;
        for widget in [
            &mut visuals.widgets.hovered,
            &mut visuals.widgets.active,
            &mut visuals.widgets.open,
        ] {
            widget.bg_fill = self.pale;
            widget.weak_bg_fill = self.pale;
            widget.bg_stroke = Stroke::new(1_f32, self.accent_text);
            widget.fg_stroke = Stroke::new(1.5_f32, self.accent_text);
        }
        visuals
    }
}

#[derive(Clone, Copy)]
struct Applied {
    preferences: Preferences,
    light: Palette,
    dark: Palette,
}

fn cache_id() -> Id {
    Id::new("bardwidth-appearance-v1")
}

#[derive(Clone, Copy, PartialEq)]
struct NativeThemeChoice {
    mode: Mode,
    system_theme: Option<egui::Theme>,
}

fn sync_window_theme(ctx: &Context, mode: Mode) {
    let choice = NativeThemeChoice {
        mode,
        system_theme: ctx.system_theme(),
    };
    let id = Id::new("bardwidth-native-window-theme-v1");
    if ctx.data(|data| data.get_temp::<NativeThemeChoice>(id)) == Some(choice) {
        return;
    }
    let theme = match mode {
        Mode::Light => egui::SystemTheme::Light,
        Mode::Dark => egui::SystemTheme::Dark,
        Mode::System => egui::SystemTheme::SystemDefault,
    };
    ctx.send_viewport_cmd_to(
        egui::ViewportId::ROOT,
        egui::ViewportCommand::SetTheme(theme),
    );
    ctx.data_mut(|data| data.insert_temp(id, choice));
}

/// Apply saved UI styles and request the matching native window appearance.
pub fn apply(ctx: &Context, preferences: Preferences) -> Palette {
    ctx.set_theme(preferences.mode.preference());
    ctx.options_mut(|options| options.fallback_theme = egui::Theme::Light);
    sync_window_theme(ctx, preferences.mode);
    let previous = ctx.data(|data| data.get_temp::<Applied>(cache_id()));
    let applied = if let Some(previous) = previous.filter(|value| value.preferences == preferences)
    {
        previous
    } else {
        if previous.is_some_and(|value| {
            value.preferences.animations_enabled != preferences.animations_enabled
        }) {
            ctx.clear_animations();
        }
        let applied = Applied {
            preferences,
            light: Palette::new(preferences, false),
            dark: Palette::new(preferences, true),
        };
        for (theme, palette) in [
            (egui::Theme::Light, applied.light),
            (egui::Theme::Dark, applied.dark),
        ] {
            ctx.style_mut_of(theme, |style| {
                style.visuals = palette.visuals();
                style.visuals.text_cursor.blink = preferences.animations_enabled;
                style.animation_time = if preferences.animations_enabled {
                    MOTION_SECONDS
                } else {
                    0.
                };
                style.scroll_animation = if preferences.animations_enabled {
                    egui::style::ScrollAnimation::duration(MOTION_SECONDS)
                } else {
                    egui::style::ScrollAnimation::none()
                };
                style.spacing.item_spacing = egui::vec2(8., 8.);
                style.spacing.button_padding = egui::vec2(10., 7.);
                style.spacing.interact_size.y = 28.;
                style
                    .text_styles
                    .insert(TextStyle::Body, FontId::proportional(15.));
                style
                    .text_styles
                    .insert(TextStyle::Button, FontId::proportional(14.));
            });
        }
        ctx.data_mut(|data| data.insert_temp(cache_id(), applied));
        ctx.request_repaint();
        applied
    };
    if ctx.theme() == egui::Theme::Dark {
        applied.dark
    } else {
        applied.light
    }
}

pub fn current(ctx: &Context) -> Palette {
    let saved = ctx.data(|data| data.get_temp::<Applied>(cache_id()));
    let dark = ctx.theme() == egui::Theme::Dark;
    saved.map_or_else(
        || Palette::new(Preferences::default(), dark),
        |saved| if dark { saved.dark } else { saved.light },
    )
}

pub fn palette(ui: &Ui) -> Palette {
    current(ui.ctx())
}

pub fn animations_enabled(ctx: &Context) -> bool {
    ctx.data(|data| data.get_temp::<Applied>(cache_id()))
        .map_or_else(
            || Preferences::default().animations_enabled,
            |saved| saved.preferences.animations_enabled,
        )
}

/// Animate a state change briefly, with no repaint requests once it settles.
pub fn animate_bool(ctx: &Context, id: Id, target: bool) -> f32 {
    if animations_enabled(ctx) {
        ctx.animate_bool_with_time_and_easing(
            id,
            target,
            MOTION_SECONDS,
            egui::emath::easing::cubic_out,
        )
    } else if target {
        1.
    } else {
        0.
    }
}

/// Keep pending work visible without a continuously repainted spinner when motion is off.
pub fn busy_indicator(ui: &mut Ui) -> egui::Response {
    if animations_enabled(ui.ctx()) {
        ui.spinner()
    } else {
        let size = ui.spacing().interact_size.y.min(20.);
        let (rect, response) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::hover());
        let palette = palette(ui);
        ui.painter()
            .circle_stroke(rect.center(), size * 0.3, Stroke::new(2_f32, palette.muted));
        response
    }
}

pub fn parse_hex(value: &str) -> Option<[u8; 3]> {
    let value = value.trim();
    let value = value.strip_prefix('#').unwrap_or(value);
    let nibble = |byte: u8| match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    };
    match value.as_bytes() {
        [r, g, b] => Some([nibble(*r)? * 17, nibble(*g)? * 17, nibble(*b)? * 17]),
        [r1, r2, g1, g2, b1, b2] => Some([
            nibble(*r1)? * 16 + nibble(*r2)?,
            nibble(*g1)? * 16 + nibble(*g2)?,
            nibble(*b1)? * 16 + nibble(*b2)?,
        ]),
        _ => None,
    }
}

pub fn hex([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02X}{g:02X}{b:02X}")
}

fn blend(a: Color32, b: Color32, amount: f32) -> Color32 {
    let channel = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * amount).round() as u8;
    Color32::from_rgb(
        channel(a.r(), b.r()),
        channel(a.g(), b.g()),
        channel(a.b(), b.b()),
    )
}

fn luminance(color: Color32) -> f32 {
    let linear = |channel: u8| {
        let value = channel as f32 / 255.;
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(color.r()) + 0.7152 * linear(color.g()) + 0.0722 * linear(color.b())
}

fn contrast(a: Color32, b: Color32) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

fn contrasting_text(background: Color32) -> Color32 {
    [TEXT, WHITE, DEEP_INK]
        .into_iter()
        .find(|&color| contrast(color, background) >= TEXT_CONTRAST)
        .unwrap_or(WHITE)
}

fn legible(color: Color32, backgrounds: &[Color32], target: Color32) -> Color32 {
    for step in 0..=255 {
        let candidate = blend(color, target, step as f32 / 255.);
        if backgrounds
            .iter()
            .all(|&background| contrast(candidate, background) >= TEXT_CONTRAST)
        {
            return candidate;
        }
    }
    target
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window_theme_commands(
        ctx: &Context,
        preferences: Preferences,
        system_theme: Option<egui::Theme>,
    ) -> Vec<egui::SystemTheme> {
        let output = ctx.run(
            egui::RawInput {
                system_theme,
                ..Default::default()
            },
            |ctx| {
                apply(ctx, preferences);
            },
        );
        output.viewport_output[&egui::ViewportId::ROOT]
            .commands
            .iter()
            .filter_map(|command| match command {
                egui::ViewportCommand::SetTheme(theme) => Some(*theme),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn native_title_bar_follows_saved_mode_and_returns_to_system_default() {
        let ctx = Context::default();
        let mut preferences = Preferences::default();
        assert_eq!(
            window_theme_commands(&ctx, preferences, Some(egui::Theme::Dark)),
            vec![egui::SystemTheme::Light]
        );
        preferences.mode = Mode::Dark;
        assert_eq!(
            window_theme_commands(&ctx, preferences, Some(egui::Theme::Dark)),
            vec![egui::SystemTheme::Dark]
        );
        preferences.mode = Mode::System;
        assert_eq!(
            window_theme_commands(&ctx, preferences, Some(egui::Theme::Dark)),
            vec![egui::SystemTheme::SystemDefault]
        );
        assert_eq!(
            window_theme_commands(&ctx, preferences, Some(egui::Theme::Light)),
            vec![egui::SystemTheme::SystemDefault]
        );
        assert!(window_theme_commands(&ctx, preferences, Some(egui::Theme::Light)).is_empty());
    }

    #[test]
    fn explicit_native_mode_reapplies_after_os_changes_without_redundant_commands() {
        let ctx = Context::default();
        let mut preferences = Preferences {
            mode: Mode::Dark,
            ..Preferences::default()
        };
        assert_eq!(
            window_theme_commands(&ctx, preferences, Some(egui::Theme::Light)),
            vec![egui::SystemTheme::Dark]
        );
        for _ in 0..3 {
            assert!(window_theme_commands(&ctx, preferences, Some(egui::Theme::Light)).is_empty());
        }
        preferences.theme = Theme::Amber;
        preferences.custom_accent = Some([4, 117, 219]);
        assert!(window_theme_commands(&ctx, preferences, Some(egui::Theme::Light)).is_empty());
        assert_eq!(
            window_theme_commands(&ctx, preferences, Some(egui::Theme::Dark)),
            vec![egui::SystemTheme::Dark]
        );
        assert_eq!(
            window_theme_commands(&ctx, preferences, None),
            vec![egui::SystemTheme::Dark]
        );
        assert!(window_theme_commands(&ctx, preferences, None).is_empty());
    }

    #[test]
    fn hex_entry_accepts_short_and_full_rgb_without_changing_the_requested_color() {
        assert_eq!(parse_hex("  #00843d  "), Some([0, 132, 61]));
        assert_eq!(parse_hex("123447"), Some([18, 52, 71]));
        assert_eq!(parse_hex("#aBc"), Some([170, 187, 204]));
        assert_eq!(parse_hex("000"), Some([0, 0, 0]));
        for invalid in [
            "",
            "#",
            "0x00843D",
            "#ABCD",
            "#12345",
            "#12345678",
            "#GG0000",
            "１２３",
            "#1 2345",
        ] {
            assert_eq!(parse_hex(invalid), None, "{invalid}");
        }
        assert_eq!(hex([0, 132, 61]), "#00843D");
        assert_eq!(hex([0, 0, 0]), "#000000");
    }

    #[test]
    fn saved_preferences_default_to_existing_appearance_and_round_trip() {
        assert_eq!(
            serde_json::from_str::<Preferences>("{}").unwrap(),
            Preferences::default()
        );
        assert_eq!(Preferences::default().mode, Mode::Light);
        assert_eq!(Preferences::default().theme, Theme::Green);
        assert!(Preferences::default().animations_enabled);
        let custom = Preferences {
            mode: Mode::System,
            theme: Theme::Teal,
            custom_accent: Some([3, 146, 254]),
            animations_enabled: false,
        };
        let encoded = serde_json::to_string(&custom).unwrap();
        assert_eq!(
            serde_json::from_str::<Preferences>(&encoded).unwrap(),
            custom
        );
        assert_eq!(custom.accent(false), [3, 146, 254]);
        assert_eq!(custom.accent(true), [3, 146, 254]);
        let future =
            serde_json::from_str::<Preferences>(r#"{"mode":"future","theme":"future"}"#).unwrap();
        assert_eq!(future, Preferences::default());
    }

    #[test]
    fn existing_appearance_files_keep_their_theme_and_enable_motion() {
        let saved = serde_json::from_str::<Preferences>(
            r#"{"mode":"dark","theme":"navy","custom_accent":[220,150,40]}"#,
        )
        .unwrap();
        assert_eq!(saved.mode, Mode::Dark);
        assert_eq!(saved.theme, Theme::Navy);
        assert_eq!(saved.custom_accent, Some([220, 150, 40]));
        assert!(saved.animations_enabled);

        let disabled = Preferences {
            animations_enabled: false,
            ..saved
        };
        let reloaded =
            serde_json::from_str::<Preferences>(&serde_json::to_string(&disabled).unwrap())
                .unwrap();
        assert_eq!(reloaded, disabled);
        assert!(!reloaded.animations_enabled);
        assert_eq!(Palette::new(reloaded, true), Palette::new(saved, true));
    }

    fn motion_frame(
        ctx: &Context,
        preferences: Preferences,
        time: f64,
        target: bool,
    ) -> (f32, std::time::Duration) {
        let mut value = 0.;
        let output = ctx.run(
            egui::RawInput {
                time: Some(time),
                predicted_dt: 1. / 60.,
                ..Default::default()
            },
            |ctx| {
                apply(ctx, preferences);
                value = animate_bool(ctx, Id::new("motion-test"), target);
            },
        );
        (
            value,
            output.viewport_output[&egui::ViewportId::ROOT].repaint_delay,
        )
    }

    #[test]
    fn disabling_motion_settles_an_active_transition_and_both_native_styles() {
        let ctx = Context::default();
        let mut preferences = Preferences::default();
        assert_eq!(motion_frame(&ctx, preferences, 0., false).0, 0.);
        let in_progress = motion_frame(&ctx, preferences, 1. / 60., true).0;
        assert!(in_progress > 0. && in_progress < 1.);

        preferences.animations_enabled = false;
        assert_eq!(motion_frame(&ctx, preferences, 2. / 60., true).0, 1.);
        for theme in [egui::Theme::Light, egui::Theme::Dark] {
            let style = ctx.style_of(theme);
            assert_eq!(style.animation_time, 0.);
            assert!(!style.visuals.text_cursor.blink);
            assert_eq!(style.scroll_animation, egui::style::ScrollAnimation::none());
        }
        for frame in 3..8 {
            let target = frame % 2 == 0;
            let (value, repaint) = motion_frame(&ctx, preferences, f64::from(frame) / 60., target);
            assert_eq!(value, if target { 1. } else { 0. });
            if frame >= 5 {
                assert_eq!(repaint, std::time::Duration::MAX);
            }
        }

        preferences.animations_enabled = true;
        assert_eq!(motion_frame(&ctx, preferences, 8. / 60., true).0, 1.);
        for theme in [egui::Theme::Light, egui::Theme::Dark] {
            let style = ctx.style_of(theme);
            assert!(style.animation_time > 0.);
            assert!(style.visuals.text_cursor.blink);
        }
        let resumed = motion_frame(&ctx, preferences, 9. / 60., false).0;
        assert!(resumed > 0. && resumed < 1.);
    }

    #[test]
    fn navigation_motion_stops_requesting_frames_after_it_settles() {
        let ctx = Context::default();
        let preferences = Preferences::default();
        motion_frame(&ctx, preferences, 0., false);
        let mut settled = (0., std::time::Duration::ZERO);
        for frame in 1..25 {
            settled = motion_frame(&ctx, preferences, f64::from(frame) / 60., true);
        }
        assert_eq!(settled.0, 1.);
        assert_eq!(settled.1, std::time::Duration::MAX);
    }

    #[test]
    fn static_busy_indicator_does_not_keep_the_interface_repainting() {
        let ctx = Context::default();
        let preferences = Preferences {
            animations_enabled: false,
            ..Preferences::default()
        };
        let mut delay = std::time::Duration::ZERO;
        for frame in 0..8 {
            let output = ctx.run(
                egui::RawInput {
                    time: Some(f64::from(frame) / 60.),
                    ..Default::default()
                },
                |ctx| {
                    apply(ctx, preferences);
                    egui::CentralPanel::default().show(ctx, |ui| {
                        busy_indicator(ui);
                        ui.label("Loading music");
                    });
                },
            );
            delay = output.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
        }
        assert_eq!(delay, std::time::Duration::MAX);
    }

    fn assert_readable(palette: Palette) {
        let backgrounds = [
            palette.canvas,
            palette.surface,
            palette.subtle,
            palette.pale,
            palette.error_bg,
            palette.warning_bg,
        ];
        for foreground in [
            palette.text,
            palette.accent_text,
            palette.muted,
            palette.navy,
            palette.teal,
            palette.error,
            palette.warning,
        ] {
            for background in backgrounds {
                assert!(
                    contrast(foreground, background) >= TEXT_CONTRAST,
                    "{foreground:?} on {background:?}"
                );
            }
        }
        assert!(contrast(palette.on_accent, palette.accent) >= TEXT_CONTRAST);
        assert!(contrast(palette.on_accent, palette.hover) >= TEXT_CONTRAST);
        assert!(contrast(palette.error, palette.error_bg) >= TEXT_CONTRAST);
        assert!(contrast(palette.warning, palette.warning_bg) >= TEXT_CONTRAST);
        assert!(contrast(palette.header_text, palette.header) >= TEXT_CONTRAST);
        for background in [palette.header, palette.header_surface] {
            assert!(contrast(palette.header_text, background) >= TEXT_CONTRAST);
            assert!(contrast(palette.header_muted, background) >= TEXT_CONTRAST);
            assert!(contrast(palette.header_accent_text, background) >= TEXT_CONTRAST);
        }
    }

    #[test]
    fn preset_and_extreme_custom_accents_keep_text_readable_in_both_modes() {
        for dark in [false, true] {
            for theme in Theme::ALL {
                assert_readable(Palette::new(
                    Preferences {
                        theme,
                        ..Preferences::default()
                    },
                    dark,
                ));
            }
            for r in [0, 51, 102, 119, 153, 204, 255] {
                for g in [0, 51, 102, 119, 153, 204, 255] {
                    for b in [0, 51, 102, 119, 153, 204, 255] {
                        let palette = Palette::new(
                            Preferences {
                                custom_accent: Some([r, g, b]),
                                ..Preferences::default()
                            },
                            dark,
                        );
                        assert_eq!(palette.accent, Color32::from_rgb(r, g, b));
                        assert_readable(palette);
                    }
                }
            }
        }
    }

    #[test]
    fn follow_system_switches_native_styles_and_custom_palette_without_a_restart() {
        let ctx = Context::default();
        let preferences = Preferences {
            mode: Mode::System,
            custom_accent: Some([240, 190, 15]),
            ..Preferences::default()
        };
        for theme in [egui::Theme::Dark, egui::Theme::Light, egui::Theme::Dark] {
            let _ = ctx.run(
                egui::RawInput {
                    system_theme: Some(theme),
                    ..Default::default()
                },
                |ctx| {
                    let palette = apply(ctx, preferences);
                    assert_eq!(palette.dark, theme == egui::Theme::Dark);
                    assert_eq!(current(ctx), palette);
                    assert_eq!(ctx.style().visuals.dark_mode, palette.dark);
                    assert_eq!(ctx.style().visuals.window_fill, palette.surface);
                    assert_eq!(ctx.style().visuals.selection.bg_fill, palette.accent);
                    assert_eq!(
                        ctx.style().visuals.selection.stroke.color,
                        palette.on_accent
                    );
                },
            );
        }
        let _ = ctx.run(
            egui::RawInput {
                system_theme: Some(egui::Theme::Dark),
                ..Default::default()
            },
            |ctx| {
                assert!(!apply(ctx, Preferences::default()).dark);
            },
        );
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            assert!(
                !apply(
                    ctx,
                    Preferences {
                        mode: Mode::System,
                        ..Preferences::default()
                    }
                )
                .dark
            );
            assert!(
                apply(
                    ctx,
                    Preferences {
                        mode: Mode::Dark,
                        ..Preferences::default()
                    }
                )
                .dark
            );
        });
    }
}
