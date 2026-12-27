//! Bardwidth v1.0.0 | Shared controls with readable states, plain explanations and brief motion.

use super::*;
use std::hash::Hash;

/// Bold text separates levels, so the accent color stays free for actions and states.
pub(crate) fn bold(text: impl Into<String>, size: f32) -> RichText {
    RichText::new(text).font(bold_font(size))
}

pub(super) fn bold_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(fonts::BOLD.into()))
}

/// Continuous motion runs only in a focused window with animations on.
/// Frames drawn behind a game would cost power and show nothing.
pub(super) fn lively(ctx: &Context) -> bool {
    appearance::animations_enabled(ctx)
        && ctx.input(|input| input.focused && input.viewport().minimized != Some(true))
}

pub(super) fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let channel = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t.clamp(0., 1.)).round() as u8;
    Color32::from_rgb(
        channel(a.r(), b.r()),
        channel(a.g(), b.g()),
        channel(a.b(), b.b()),
    )
}

/// Space around the page content. Scroll bars run inside it, clear of the cards.
pub(super) const PAGE_MARGIN: i8 = 20;
const SCROLL_LANE: f32 = 12.;

fn page_area<R>(ui: &mut Ui, id: impl Hash, show: impl FnOnce(&mut Ui, ScrollArea) -> R) -> R {
    let mut area = ui.available_rect_before_wrap();
    area.max += vec2(SCROLL_LANE, f32::from(PAGE_MARGIN));
    let scroll = ScrollArea::vertical()
        .id_salt(id)
        .animated(appearance::animations_enabled(ui.ctx()))
        .auto_shrink([false, false]);
    ui.scope_builder(UiBuilder::new().max_rect(area), |ui| show(ui, scroll))
        .inner
}

/// A page that scrolls down to the player instead of stopping short of it.
pub(crate) fn page<R>(ui: &mut Ui, id: impl Hash, content: impl FnOnce(&mut Ui) -> R) -> R {
    page_area(ui, id, |ui, scroll| {
        scroll
            .show(ui, |ui| {
                ui.set_max_width(ui.available_width() - SCROLL_LANE);
                let result = content(ui);
                ui.add_space(12.);
                result
            })
            .inner
    })
}

/// A long list that draws only the rows in view, with room after the last one.
pub(super) fn page_rows(
    ui: &mut Ui,
    id: impl Hash,
    height: f32,
    count: usize,
    content: impl FnOnce(&mut Ui, std::ops::Range<usize>),
) {
    page_area(ui, id, |ui, scroll| {
        scroll.show_rows(ui, height, count + 1, |ui, rows| {
            ui.set_max_width(ui.available_width() - SCROLL_LANE);
            content(ui, rows.start.min(count)..rows.end.min(count));
        });
    });
}

fn focus_ring(ui: &Ui, response: &Response, rect: Rect, radius: u8, color: Color32) {
    if response.has_focus() {
        ui.painter().rect_stroke(
            rect,
            radius,
            Stroke::new(1.5_f32, color),
            StrokeKind::Inside,
        );
    }
}

/// An on and off setting with its label inside the same target.
pub(crate) fn switch(ui: &mut Ui, on: &mut bool, label: &str) -> Response {
    const TRACK: Vec2 = vec2(34., 18.);
    let p = appearance::palette(ui);
    let room = (ui.max_rect().width() - TRACK.x - 10.).max(80.);
    let text = ui
        .painter()
        .layout(label.to_owned(), FontId::proportional(15.), p.text, room);
    let size = vec2(
        TRACK.x + 10. + text.size().x,
        text.size().y.max(TRACK.y) + 10.,
    );
    let (rect, mut response) = ui.allocate_exact_size(size, Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, enabled, *on, label));
    if ui.is_rect_visible(rect) {
        let amount = appearance::animate_bool(ui.ctx(), response.id, *on);
        let hover =
            appearance::animate_bool(ui.ctx(), response.id.with("hover"), response.hovered());
        let track = Rect::from_min_size(pos2(rect.left(), rect.center().y - TRACK.y / 2.), TRACK);
        let painter = ui.painter();
        painter.rect(
            track,
            9,
            mix(p.subtle, p.accent, amount),
            Stroke::new(1_f32, mix(p.muted, p.accent, amount)),
            StrokeKind::Inside,
        );
        let knob = pos2(
            track.left() + 9. + amount * (TRACK.x - TRACK.y),
            track.center().y,
        );
        if hover > 0. {
            painter.circle_filled(knob, 10., p.accent_text.gamma_multiply(0.14 * hover));
        }
        painter.circle_filled(
            knob,
            5. + amount + 0.6 * hover,
            mix(p.muted, p.on_accent, amount),
        );
        painter.galley(
            pos2(track.right() + 10., rect.center().y - text.size().y / 2.),
            text,
            p.text,
        );
        focus_ring(ui, &response, rect.expand(2.), 5, p.accent_text);
    }
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// A choice that can be combined with others, such as a music category.
pub(super) fn chip(ui: &mut Ui, selected: bool, label: &str) -> Response {
    let p = appearance::palette(ui);
    let text = ui
        .painter()
        .layout_no_wrap(label.to_owned(), FontId::proportional(14.), p.text);
    let (rect, response) = ui.allocate_exact_size(vec2(text.size().x + 40., 32.), Sense::click());
    let enabled = ui.is_enabled();
    response.widget_info(|| {
        WidgetInfo::selected(WidgetType::SelectableLabel, enabled, selected, label)
    });
    if ui.is_rect_visible(rect) {
        let amount = appearance::animate_bool(ui.ctx(), response.id, selected);
        let hover =
            appearance::animate_bool(ui.ctx(), response.id.with("hover"), response.hovered());
        let painter = ui.painter();
        painter.rect(
            rect,
            5,
            mix(mix(p.surface, p.subtle, hover), p.pale, amount),
            Stroke::new(
                1_f32,
                mix(mix(p.rule, p.muted, hover), p.accent_text, amount),
            ),
            StrokeKind::Inside,
        );
        let mark = pos2(rect.left() + 17., rect.center().y);
        painter.circle_stroke(
            mark,
            6.,
            Stroke::new(1.2_f32, mix(p.muted, p.accent, amount)),
        );
        if amount > 0. {
            painter.circle_filled(mark, 6.4 * amount, p.accent);
            draw_icon(painter, Icon::Check, mark, 9. * amount, p.on_accent);
        }
        painter.galley(
            pos2(rect.left() + 29., rect.center().y - text.size().y / 2.),
            text,
            p.text,
        );
        focus_ring(ui, &response, rect, 5, p.accent_text);
    }
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// A selection box for list rows that stays visible on plain and selected rows.
pub(super) fn tick(ui: &mut Ui, on: &mut bool, label: &str) -> Response {
    let p = appearance::palette(ui);
    let (rect, mut response) = ui.allocate_exact_size(Vec2::splat(28.), Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, enabled, *on, label));
    if ui.is_rect_visible(rect) {
        let amount = appearance::animate_bool(ui.ctx(), response.id, *on);
        let hover =
            appearance::animate_bool(ui.ctx(), response.id.with("hover"), response.hovered());
        let square = Rect::from_center_size(rect.center(), Vec2::splat(18.));
        ui.painter().rect(
            square,
            4,
            mix(p.surface, p.accent, amount),
            Stroke::new(
                1.4_f32,
                mix(mix(p.muted, p.accent_text, hover), p.accent, amount),
            ),
            StrokeKind::Inside,
        );
        if amount > 0. {
            draw_icon(
                ui.painter(),
                Icon::Check,
                square.center(),
                12. * amount,
                p.on_accent,
            );
        }
        focus_ring(ui, &response, rect, 6, p.accent_text);
    }
    response
        .on_hover_text(label)
        .on_hover_cursor(CursorIcon::PointingHand)
}

/// Page navigation uses an underline to distinguish it from a setting.
pub(super) fn tabs<T: Copy + PartialEq>(
    ui: &mut Ui,
    current: T,
    items: &[(T, &str, &str)],
) -> Option<T> {
    let p = appearance::palette(ui);
    let mut chosen = None;
    let line = ui.available_rect_before_wrap().x_range();
    let tabs = ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 18.;
        for &(value, label, hint) in items {
            let selected = current == value;
            let text = ui
                .painter()
                .layout_no_wrap(label.into(), bold_font(14.), p.text);
            let (rect, response) =
                ui.allocate_exact_size(vec2(text.size().x + 6., 36.), Sense::click());
            response.widget_info(|| {
                WidgetInfo::selected(
                    WidgetType::SelectableLabel,
                    ui.is_enabled(),
                    selected,
                    label,
                )
            });
            let ink = if selected {
                p.accent_text
            } else if response.hovered() {
                p.text
            } else {
                p.muted
            };
            ui.painter().galley_with_override_text_color(
                rect.center() - text.size() / 2.,
                text,
                ink,
            );
            if selected {
                ui.painter().rect_filled(
                    Rect::from_min_size(rect.left_bottom() - vec2(0., 3.), vec2(rect.width(), 3.)),
                    2,
                    p.accent_text,
                );
            }
            focus_ring(ui, &response, rect, 5, p.accent_text);
            if explain(response, label, hint).clicked() && !selected {
                chosen = Some(value);
            }
        }
    });
    ui.painter().hline(
        line,
        tabs.response.rect.bottom() + 0.5,
        Stroke::new(1_f32, p.rule),
    );
    chosen
}

/// Exactly one choice from a short list. The highlight slides to the new choice.
pub(super) fn segmented<T: Copy + PartialEq>(
    ui: &mut Ui,
    salt: impl Hash,
    current: T,
    items: &[(T, &str, &str)],
) -> Option<T> {
    let p = appearance::palette(ui);
    let texts: Vec<_> = items
        .iter()
        .map(|(_, label, _)| {
            ui.painter()
                .layout_no_wrap((*label).to_owned(), FontId::proportional(14.), p.text)
        })
        .collect();
    let labels: f32 = texts.iter().map(|text| text.size().x).sum();
    let padding = ((ui.available_width() - labels - 6.) / items.len() as f32).clamp(8., 24.);
    let width = labels + padding * items.len() as f32 + 6.;
    let id = ui.make_persistent_id(salt);
    let mut chosen = None;
    if width > ui.available_width() + 0.01 {
        ui.horizontal_wrapped(|ui| {
            for (value, label, hint) in items {
                if explain(chip(ui, *value == current, label), label, hint).clicked() {
                    chosen = Some(*value);
                }
            }
        });
        return chosen;
    }
    let (rect, _) = ui.allocate_exact_size(vec2(width, 34.), Sense::hover());
    ui.painter()
        .rect(rect, 9, p.subtle, Stroke::NONE, StrokeKind::Inside);
    let mut left = rect.left() + 3.;
    let slots: Vec<_> = texts
        .iter()
        .map(|text| {
            let slot = Rect::from_min_size(
                pos2(left, rect.top() + 3.),
                vec2(text.size().x + padding, rect.height() - 6.),
            );
            left = slot.right();
            slot
        })
        .collect();
    let selected = items.iter().position(|(value, ..)| *value == current);
    if let Some(slot) = selected.map(|index| slots[index]) {
        let seconds = if appearance::animations_enabled(ui.ctx()) {
            0.14
        } else {
            0.
        };
        let ctx = ui.ctx();
        let x = ctx.animate_value_with_time(id.with("x"), slot.left() - rect.left(), seconds);
        let width = ctx.animate_value_with_time(id.with("width"), slot.width(), seconds);
        ui.painter().rect_filled(
            Rect::from_min_size(
                pos2(rect.left() + x, slot.top()),
                vec2(width, slot.height()),
            ),
            7,
            p.accent,
        );
    }
    for (index, ((value, label, hint), text)) in items.iter().zip(texts).enumerate() {
        let slot = slots[index];
        let active = selected == Some(index);
        let response = ui.interact(slot, id.with(index), Sense::click());
        let enabled = ui.is_enabled();
        response
            .widget_info(|| WidgetInfo::selected(WidgetType::RadioButton, enabled, active, *label));
        let hover = appearance::animate_bool(
            ui.ctx(),
            response.id.with("hover"),
            response.hovered() && !active,
        );
        if hover > 0. {
            ui.painter()
                .rect_filled(slot, 7, mix(p.subtle, p.pale, hover));
        }
        ui.painter().galley_with_override_text_color(
            slot.center() - text.size() / 2.,
            text,
            if active { p.on_accent } else { p.text },
        );
        focus_ring(
            ui,
            &response,
            slot,
            4,
            if active { p.on_accent } else { p.accent_text },
        );
        let response = explain(
            response.on_hover_cursor(CursorIcon::PointingHand),
            label,
            hint,
        );
        if response.clicked() && !active {
            chosen = Some(*value);
        }
    }
    chosen
}

/// A small box that says in plain words what a control does. It opens when the pointer rests on
/// the control and when the keyboard reaches it.
pub(crate) fn explain(response: Response, title: &str, text: &str) -> Response {
    if text.is_empty() {
        return response;
    }
    let show = |ui: &mut Ui| {
        let p = appearance::palette(ui);
        ui.set_max_width(320.);
        Frame::new()
            .inner_margin(Margin::symmetric(6, 5))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 4.;
                if !title.is_empty() {
                    ui.label(bold(title, 14.).color(p.text));
                }
                ui.label(RichText::new(text).size(13.5).color(p.text));
            });
    };
    if response.has_focus() && !response.hovered() {
        response.show_tooltip_ui(show);
        response
    } else {
        response.on_hover_ui(show).on_disabled_hover_ui(show)
    }
}

/// A quiet mark beside a heading. Resting on it explains the setting.
pub(crate) fn info(ui: &mut Ui, title: &str, text: &str) -> Response {
    let p = appearance::palette(ui);
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(22.), Sense::click());
    response.widget_info(|| {
        WidgetInfo::labeled(WidgetType::Button, true, format!("About {title}. {text}"))
    });
    let hover = appearance::animate_bool(
        ui.ctx(),
        response.id.with("hover"),
        response.hovered() || response.has_focus(),
    );
    let ink = mix(p.muted, p.accent_text, hover);
    let painter = ui.painter();
    let center = rect.center();
    painter.circle(
        center,
        7.5,
        mix(p.surface, p.pale, hover),
        Stroke::new(1.2_f32, ink),
    );
    painter.circle_filled(center - vec2(0., 3.4), 1.1, ink);
    painter.line_segment(
        [center - vec2(0., 0.6), center + vec2(0., 4.)],
        Stroke::new(1.6_f32, ink),
    );
    focus_ring(ui, &response, rect, 11, p.accent_text);
    explain(response.on_hover_cursor(CursorIcon::Help), title, text)
}

/// A setting's name with its explanation beside it.
pub(crate) fn heading(ui: &mut Ui, title: &str, text: &str) {
    let p = appearance::palette(ui);
    ui.horizontal(|ui| {
        ui.label(bold(title, 17.).color(p.text));
        if !text.is_empty() {
            info(ui, title, text);
        }
    });
}

/// Where the game is between quiet and busy right now. The lit part is what the music follows.
pub(super) fn pace_meter(ui: &mut Ui, reading: Option<Reading>) -> Response {
    const PARTS: [(Pace, &str); 3] = [
        (Pace::Quiet, "Quiet"),
        (Pace::Moving, "On the move"),
        (Pace::Action, "Action"),
    ];
    let p = appearance::palette(ui);
    let width = ui.available_width().min(520.);
    let (rect, response) = ui.allocate_exact_size(vec2(width, 40.), Sense::hover());
    response.widget_info(|| {
        let text = reading.map_or_else(
            || "Game activity: nothing to hear or see".to_owned(),
            |reading| {
                format!(
                    "Game activity: {}, {:.0} percent",
                    reading.pace.label(),
                    reading.position() * 100.
                )
            },
        );
        WidgetInfo::labeled(WidgetType::ProgressIndicator, true, text)
    });
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let track = Rect::from_min_size(rect.min + vec2(0., 5.), vec2(width, 11.));
    let painter = ui.painter();
    let mut left = track.left();
    for (pace, label) in PARTS {
        let next = left + width / 3.;
        let part = Rect::from_min_max(
            pos2(left, track.top()),
            pos2((next - 3.).min(track.right()), track.bottom()),
        );
        left = next;
        let active = reading.is_some_and(|reading| reading.pace == pace);
        let lit = appearance::animate_bool(ui.ctx(), response.id.with(label), active);
        // Separate segments read as a level indicator, even beside the energy buttons.
        let ticks = (part.width() / 7.).round().max(1.);
        let stride = part.width() / ticks;
        for index in 0..ticks as usize {
            let center = pos2(part.left() + stride * (index as f32 + 0.5), part.center().y);
            let tick = Rect::from_center_size(center, vec2((stride - 2.).max(1.), part.height()));
            painter.rect_filled(tick, 2, mix(p.rule, p.accent_text, lit));
        }
        painter.text(
            pos2(part.center().x, track.bottom() + 7.),
            Align2::CENTER_TOP,
            label,
            if active {
                bold_font(12.)
            } else {
                FontId::proportional(12.)
            },
            mix(p.muted, p.accent_text, lit),
        );
    }
    if let Some(reading) = reading {
        let place = if lively(ui.ctx()) {
            ui.ctx()
                .animate_value_with_time(response.id.with("level"), reading.position(), 0.25)
        } else {
            reading.position()
        };
        let mark = Rect::from_center_size(
            pos2(track.left() + place * width, track.center().y),
            vec2(4., 20.),
        );
        painter.rect_filled(mark.expand(1.5), 3, p.surface);
        painter.rect_filled(mark, 2, p.text);
    }
    response
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Tone {
    Plain,
    Accent,
    Teal,
    Warning,
}

/// A short fact about a song. It reads as text and never looks like a button.
pub(super) fn tag(ui: &mut Ui, text: &str, tone: Tone) -> Response {
    let p = appearance::palette(ui);
    let (fill, ink) = match tone {
        Tone::Plain => (p.subtle, p.muted),
        Tone::Accent => (p.pale, p.accent_text),
        Tone::Teal => (p.subtle, p.teal),
        Tone::Warning => (p.warning_bg, p.warning),
    };
    let room = (ui.max_rect().width() - 16.).max(60.);
    let mut job =
        egui::text::LayoutJob::simple_singleline(text.to_owned(), FontId::proportional(12.), ink);
    job.wrap = egui::text::TextWrapping::truncate_at_width(room);
    let galley = ui.painter().layout_job(job);
    let (rect, response) = ui.allocate_exact_size(galley.size() + vec2(16., 8.), Sense::hover());
    if ui.is_rect_visible(rect) {
        ui.painter().rect_filled(rect, 4, fill);
        ui.painter().galley(rect.min + vec2(8., 4.), galley, ink);
    }
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, text));
    response
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Icon {
    Check,
    Close,
    Code,
    Coffee,
    Heart,
    /// The part of a row that can be dragged.
    Grip,
    PlayNext,
    Plus,
    Search,
    Volume(f32),
}

/// Icons share one 16 px grid and one stroke width.
pub(super) fn draw_icon(painter: &Painter, icon: Icon, center: Pos2, size: f32, ink: Color32) {
    let unit = size / 16.;
    let stroke = Stroke::new((1.6 * unit).max(1.2), ink);
    let at = |x: f32, y: f32| center + vec2(x, y) * unit;
    let path = |points: &[(f32, f32)]| {
        painter.add(Shape::line(
            points.iter().map(|(x, y)| at(*x, *y)).collect(),
            stroke,
        ));
    };
    let arc = |middle: (f32, f32), radius: f32, from: f32, to: f32| {
        painter.add(Shape::line(
            (0..=12)
                .map(|step| {
                    let angle = from + (to - from) * step as f32 / 12.;
                    at(
                        middle.0 + radius * angle.cos(),
                        middle.1 + radius * angle.sin(),
                    )
                })
                .collect(),
            stroke,
        ));
    };
    match icon {
        Icon::Check => path(&[(-5., 0.5), (-1.6, 4.), (5., -4.)]),
        Icon::Code => {
            path(&[(-4., -4.), (-7.5, 0.), (-4., 4.)]);
            path(&[(1.5, -6.), (-1.5, 6.)]);
            path(&[(4., -4.), (7.5, 0.), (4., 4.)]);
        }
        Icon::Coffee => {
            use std::f32::consts::{FRAC_PI_2, PI};
            for x in [-4., -1., 2.] {
                path(&[(x, -7.), (x, -4.5)]);
            }
            path(&[(-6.5, -2.), (4., -2.), (4., 3.)]);
            path(&[(-6.5, -2.), (-6.5, 3.)]);
            arc((-3.5, 3.), 3., FRAC_PI_2, PI);
            path(&[(-3.5, 6.), (1., 6.)]);
            arc((1., 3.), 3., 0., FRAC_PI_2);
            arc((4., 0.5), 2.5, -FRAC_PI_2, FRAC_PI_2);
        }
        Icon::Heart => {
            arc((-3.2, -2.), 3.8, 2.36, 5.72);
            arc((3.2, -2.), 3.8, 3.70, 7.07);
            path(&[(-5.9, 0.7), (0., 6.5), (5.9, 0.7)]);
        }
        Icon::Close => {
            path(&[(-4., -4.), (4., 4.)]);
            path(&[(4., -4.), (-4., 4.)]);
        }
        Icon::Grip => {
            for (x, y) in [
                (-2.6, -5.),
                (2.6, -5.),
                (-2.6, 0.),
                (2.6, 0.),
                (-2.6, 5.),
                (2.6, 5.),
            ] {
                painter.circle_filled(at(x, y), 1.5 * unit, ink);
            }
        }
        Icon::PlayNext => {
            path(&[(-7., -5.), (7., -5.)]);
            path(&[(-7., 0.), (0., 0.)]);
            path(&[(-7., 5.), (0., 5.)]);
            painter.add(Shape::convex_polygon(
                vec![at(3., -1.2), at(7.6, 2.5), at(3., 6.2)],
                ink,
                Stroke::NONE,
            ));
        }
        Icon::Plus => {
            path(&[(-5.5, 0.), (5.5, 0.)]);
            path(&[(0., -5.5), (0., 5.5)]);
        }
        Icon::Search => {
            painter.circle_stroke(at(-1.5, -1.5), 4.8 * unit, stroke);
            path(&[(2.1, 2.1), (6.5, 6.5)]);
        }
        Icon::Volume(level) => {
            painter.add(Shape::closed_line(
                [
                    (-7.2, -2.4),
                    (-4.4, -2.4),
                    (-1., -5.6),
                    (-1., 5.6),
                    (-4.4, 2.4),
                    (-7.2, 2.4),
                ]
                .iter()
                .map(|(x, y)| at(*x, *y))
                .collect(),
                stroke,
            ));
            if level <= 0. {
                path(&[(2.4, -2.4), (7., 2.4)]);
                path(&[(7., -2.4), (2.4, 2.4)]);
            } else {
                arc((-1., 0.), 4.2, -0.75, 0.75);
                if level > 0.5 {
                    arc((-1., 0.), 7.6, -0.75, 0.75);
                }
            }
        }
    }
}

/// Whether a control sits on the dark player bar and header or on the page.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Place {
    Page,
    Bar,
}

struct Inks {
    rest: Color32,
    strong: Color32,
    hover: Color32,
    selected: Color32,
}

fn inks(p: &appearance::Palette, place: Place) -> Inks {
    match place {
        Place::Page => Inks {
            rest: p.muted,
            strong: p.text,
            hover: p.pale,
            selected: p.accent_text,
        },
        Place::Bar => Inks {
            rest: p.header_muted,
            strong: p.header_text,
            hover: mix(p.header_surface, p.header_text, 0.1),
            selected: p.header_accent_text,
        },
    }
}

fn icon_base(
    ui: &mut Ui,
    size: Vec2,
    label: &str,
    selected: Option<bool>,
    place: Place,
) -> (Response, Color32) {
    let p = appearance::palette(ui);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let enabled = ui.is_enabled();
    response.widget_info(|| match selected {
        Some(selected) => WidgetInfo::selected(WidgetType::Button, enabled, selected, label),
        None => WidgetInfo::labeled(WidgetType::Button, enabled, label),
    });
    let ink = inks(&p, place);
    let hover = appearance::animate_bool(ui.ctx(), response.id.with("hover"), response.hovered());
    if hover > 0. {
        ui.painter()
            .rect_filled(rect, 5, ink.hover.gamma_multiply(hover));
    }
    focus_ring(ui, &response, rect, 5, ink.selected);
    let color = if selected == Some(true) {
        ink.selected
    } else {
        mix(ink.rest, ink.strong, hover)
    };
    (response, color)
}

pub(super) fn icon_button(ui: &mut Ui, icon: Icon, label: &str, place: Place) -> Response {
    let (response, color) = icon_base(ui, vec2(32., 32.), label, None, place);
    draw_icon(ui.painter(), icon, response.rect.center(), 16., color);
    response
        .on_hover_text(label)
        .on_hover_cursor(CursorIcon::PointingHand)
}

/// Like or dislike. The chosen state is filled, so it never depends on color alone.
pub(super) fn reaction(ui: &mut Ui, up: bool, selected: bool, place: Place) -> Response {
    let label = match (up, selected) {
        (true, false) => "Like this song",
        (true, true) => "Remove like",
        (false, false) => "Dislike this song",
        (false, true) => "Remove dislike",
    };
    let (response, color) = icon_base(ui, vec2(32., 32.), label, Some(selected), place);
    let press = if appearance::animations_enabled(ui.ctx()) {
        // A short pulse confirms the change without moving anything around it.
        let amount =
            appearance::animate_bool(ui.ctx(), response.id.with(("selected", up)), selected);
        1. + 0.22 * (amount * std::f32::consts::PI).sin()
    } else {
        1.
    };
    let center = response.rect.center();
    let direction = if up { 1_f32 } else { -1_f32 };
    let point = |(x, y): (f32, f32)| center + vec2(x, direction * y) * 0.92 * press;
    let hand = [
        (-4., -1.5),
        (-0.6, -8.),
        (1.2, -8.),
        (2.2, -6.),
        (1.2, -2.),
        (7., -2.),
        (8.6, 0.),
        (6.8, 6.6),
        (5., 7.8),
        (-4., 7.8),
    ];
    let cuff = Rect::from_two_pos(point((-8.6, -1.5)), point((-6., 7.8)));
    let painter = ui.painter();
    if selected {
        // Two convex parts keep the thumb crisp when it is filled.
        painter.add(Shape::convex_polygon(
            [
                (-4., -1.5),
                (7., -2.),
                (8.6, 0.),
                (6.8, 6.6),
                (5., 7.8),
                (-4., 7.8),
            ]
            .into_iter()
            .map(point)
            .collect(),
            color,
            Stroke::NONE,
        ));
        painter.add(Shape::convex_polygon(
            [
                (-4., -1.5),
                (-0.6, -8.),
                (1.2, -8.),
                (2.2, -6.),
                (1.2, -1.5),
            ]
            .into_iter()
            .map(point)
            .collect(),
            color,
            Stroke::NONE,
        ));
        painter.rect_filled(cuff, 1, color);
    } else {
        let stroke = Stroke::new(1.5_f32, color);
        painter.add(Shape::closed_line(
            hand.into_iter().map(point).collect(),
            stroke,
        ));
        painter.rect_stroke(cuff, 1, stroke, StrokeKind::Inside);
    }
    response
        .on_hover_text(label)
        .on_hover_cursor(CursorIcon::PointingHand)
}

/// Moving bars mark the song that is playing. They rest when motion is off or paused.
pub(super) fn equalizer(ui: &Ui, rect: Rect, color: Color32, playing: bool) {
    if !ui.is_rect_visible(rect) {
        return;
    }
    let moving = playing && lively(ui.ctx());
    let time = ui.input(|input| input.time) as f32;
    let width = rect.width() / 7.;
    for index in 0..4 {
        let phase = index as f32 * 1.7;
        let level = if moving {
            0.55 + 0.27 * (time * 6.1 + phase).sin() + 0.18 * (time * 9.7 + phase * 2.3).sin()
        } else if playing {
            [0.55, 1., 0.7, 0.4][index]
        } else {
            0.22
        };
        let left = rect.left() + index as f32 * width * 2.;
        ui.painter().rect_filled(
            Rect::from_min_max(
                pos2(left, rect.bottom() - rect.height() * level.clamp(0.12, 1.)),
                pos2(left + width, rect.bottom()),
            ),
            1,
            color,
        );
    }
    if moving {
        ui.ctx().request_repaint_after(Duration::from_millis(50));
    }
}

fn arrow_steps(ui: &Ui, response: &Response) -> f32 {
    if !response.has_focus() {
        return 0.;
    }
    ui.memory_mut(|memory| {
        memory.set_focus_lock_filter(
            response.id,
            EventFilter {
                horizontal_arrows: true,
                ..EventFilter::default()
            },
        );
    });
    ui.input(|input| {
        input.num_presses(Key::ArrowRight) as f32 - input.num_presses(Key::ArrowLeft) as f32
    })
}

/// A volume control for the player bar. The pointer wheel and arrow keys work too.
pub(super) fn volume(ui: &mut Ui, width: f32, value: &mut f32) -> Response {
    let p = appearance::palette(ui);
    let (rect, mut response) = ui.allocate_exact_size(vec2(width, 32.), Sense::click_and_drag());
    let track = Rect::from_center_size(rect.center(), vec2(rect.width() - 12., 4.));
    let previous = *value;
    if (response.dragged() || response.clicked())
        && let Some(pointer) = response.interact_pointer_pos()
    {
        *value = ((pointer.x - track.left()) / track.width()).clamp(0., 1.);
    }
    *value += arrow_steps(ui, &response) * 0.05;
    if response.hovered() {
        let wheel = ui.input(|input| input.raw_scroll_delta.y);
        if wheel != 0. {
            *value += wheel.signum() * 0.05;
        }
    }
    *value = value.clamp(0., 1.);
    if *value != previous {
        response.mark_changed();
    }
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::slider(enabled, f64::from(*value), "Volume"));
    let active = response.hovered() || response.dragged() || response.has_focus();
    let hover = appearance::animate_bool(ui.ctx(), response.id.with("hover"), active);
    let x = track.left() + track.width() * *value;
    let painter = ui.painter();
    painter.rect_filled(track, 2, mix(p.header_surface, p.header_text, 0.24));
    painter.rect_filled(
        Rect::from_min_max(track.min, pos2(x, track.bottom())),
        2,
        mix(p.header_accent_text, p.header_text, 0.15 * hover),
    );
    painter.circle_filled(pos2(x, track.center().y), 4.5 + 2. * hover, p.header_text);
    focus_ring(ui, &response, rect, 5, p.header_accent_text);
    let percent = format!("Volume {:.0}%", *value * 100.);
    response
        .on_hover_text(percent)
        .on_hover_cursor(CursorIcon::PointingHand)
}

/// A labelled number on the page. The value stays visible beside the track.
pub(super) fn slider(
    ui: &mut Ui,
    label: &str,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    step: f32,
    show: impl Fn(f32) -> String,
) -> Response {
    let p = appearance::palette(ui);
    ui.horizontal(|ui| {
        ui.label(label);
        let (rect, mut response) = ui.allocate_exact_size(vec2(200., 28.), Sense::click_and_drag());
        let track = Rect::from_center_size(rect.center(), vec2(rect.width() - 16., 4.));
        let (low, high) = (*range.start(), *range.end());
        let previous = *value;
        if (response.dragged() || response.clicked())
            && let Some(pointer) = response.interact_pointer_pos()
        {
            let place = ((pointer.x - track.left()) / track.width()).clamp(0., 1.);
            *value = ((low + place * (high - low)) / step).round() * step;
        }
        *value = (*value + arrow_steps(ui, &response) * step).clamp(low, high);
        if (*value - previous).abs() > f32::EPSILON {
            response.mark_changed();
        }
        let enabled = ui.is_enabled();
        response.widget_info(|| WidgetInfo::slider(enabled, f64::from(*value), label));
        let active = response.hovered() || response.dragged() || response.has_focus();
        let hover = appearance::animate_bool(ui.ctx(), response.id.with("hover"), active);
        let x = track.left() + track.width() * (*value - low) / (high - low).max(f32::EPSILON);
        let painter = ui.painter();
        painter.rect_filled(track, 2, p.rule);
        painter.rect_filled(
            Rect::from_min_max(track.min, pos2(x, track.bottom())),
            2,
            p.accent,
        );
        painter.circle(
            pos2(x, track.center().y),
            6. + 1.5 * hover,
            p.surface,
            Stroke::new(2_f32, p.accent),
        );
        focus_ring(ui, &response, rect, 5, p.accent_text);
        ui.label(bold(show(*value), 14.).color(p.text));
        response.on_hover_cursor(CursorIcon::PointingHand)
    })
    .inner
}

/// A color theme shown by its own color as well as its name.
pub(super) fn swatch(ui: &mut Ui, color: Color32, selected: bool, label: &str) -> Response {
    let p = appearance::palette(ui);
    let text = ui
        .painter()
        .layout_no_wrap(label.to_owned(), FontId::proportional(14.), p.text);
    let (rect, response) = ui.allocate_exact_size(vec2(text.size().x + 42., 32.), Sense::click());
    response.widget_info(|| WidgetInfo::selected(WidgetType::RadioButton, true, selected, label));
    let amount = appearance::animate_bool(ui.ctx(), response.id, selected);
    let hover = appearance::animate_bool(ui.ctx(), response.id.with("hover"), response.hovered());
    let painter = ui.painter();
    painter.rect(
        rect,
        5,
        mix(mix(p.surface, p.subtle, hover), p.pale, amount),
        Stroke::new(
            1_f32,
            mix(mix(p.rule, p.muted, hover), p.accent_text, amount),
        ),
        StrokeKind::Inside,
    );
    let mark = pos2(rect.left() + 18., rect.center().y);
    painter.circle(mark, 7., color, Stroke::new(1_f32, p.muted));
    if amount > 0. {
        painter.circle_filled(mark, 2.6 * amount, Color32::WHITE);
    }
    painter.galley(
        pos2(rect.left() + 31., rect.center().y - text.size().y / 2.),
        text,
        p.text,
    );
    focus_ring(ui, &response, rect, 5, p.accent_text);
    response.on_hover_cursor(CursorIcon::PointingHand)
}

pub(super) struct Timeline<'a> {
    pub position: f32,
    pub length: f32,
    pub enabled: bool,
    pub waveform: Option<&'a [u8]>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Seek {
    Preview(f32),
    Commit(f32),
}

/// The song's progress, drawn as its own loudness once that is known.
pub(super) fn timeline(ui: &mut Ui, size: Vec2, state: &Timeline) -> Option<Seek> {
    let p = appearance::palette(ui);
    let sense = if state.enabled {
        Sense::click_and_drag()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    let length = state.length.max(1.);
    response.widget_info(|| {
        WidgetInfo::slider(
            state.enabled,
            f64::from(state.position),
            "Position in the song",
        )
    });
    let seconds = |x: f32| ((x - rect.left()) / rect.width().max(1.)).clamp(0., 1.) * length;
    let mut seek = None;
    if state.enabled {
        let pointer = response.interact_pointer_pos().map(|pointer| pointer.x);
        if response.clicked() || response.drag_stopped() {
            seek = pointer.map(|x| Seek::Commit(seconds(x)));
        } else if response.dragged() {
            seek = pointer.map(|x| Seek::Preview(seconds(x)));
        }
        let steps = arrow_steps(ui, &response);
        if steps != 0. {
            seek = Some(Seek::Commit(
                (state.position + steps * 5.).clamp(0., length),
            ));
        }
    }
    if !ui.is_rect_visible(rect) {
        return seek;
    }
    let shown = match seek {
        Some(Seek::Preview(value) | Seek::Commit(value)) => value,
        None => state.position,
    };
    let played = (shown / length).clamp(0., 1.);
    let pointer = response
        .hover_pos()
        .filter(|_| state.enabled)
        .map(|pointer| ((pointer.x - rect.left()) / rect.width()).clamp(0., 1.));
    let active = pointer.is_some() || response.dragged() || response.has_focus();
    let hover = appearance::animate_bool(ui.ctx(), response.id.with("hover"), active);
    let grown = appearance::animate_bool(
        ui.ctx(),
        response.id.with("waveform"),
        state.waveform.is_some(),
    );
    let rest = mix(p.header_surface, p.header_text, 0.26);
    let ahead = mix(p.header_surface, p.header_text, 0.5);
    let accent = p.header_accent_text;
    let painter = ui.painter();
    let x = rect.left() + rect.width() * played;
    if let Some(waveform) = state.waveform.filter(|bars| !bars.is_empty()) {
        let count = ((rect.width() / 4.) as usize).max(1);
        for index in 0..count {
            let from = index as f32 / count as f32;
            let sample = waveform[(from * waveform.len() as f32) as usize];
            let height = 3. + (rect.height() - 5.) * f32::from(sample) / 255. * grown;
            let bar = Rect::from_center_size(
                pos2(rect.left() + 2. + index as f32 * 4., rect.center().y),
                vec2(2.4, height),
            );
            let color = if from < played {
                accent
            } else if pointer.is_some_and(|pointer| from < pointer) {
                ahead
            } else {
                rest
            };
            painter.rect_filled(bar, 1, color);
        }
        painter.rect_filled(
            Rect::from_center_size(pos2(x, rect.center().y), vec2(2., rect.height() * hover)),
            1,
            p.header_text,
        );
    } else {
        let track = Rect::from_center_size(rect.center(), vec2(rect.width(), 4.));
        painter.rect_filled(track, 2, rest);
        if let Some(pointer) = pointer {
            painter.rect_filled(
                Rect::from_min_max(
                    track.min,
                    pos2(rect.left() + rect.width() * pointer, track.bottom()),
                ),
                2,
                ahead,
            );
        }
        painter.rect_filled(
            Rect::from_min_max(track.min, pos2(x, track.bottom())),
            2,
            accent,
        );
        if state.enabled {
            painter.circle_filled(pos2(x, track.center().y), 3. + 3.5 * hover, p.header_text);
        }
    }
    focus_ring(ui, &response, rect.expand(3.), 5, accent);
    if let Some(pointer) = pointer {
        let text = painter.layout_no_wrap(
            time(pointer * length),
            FontId::proportional(12.),
            p.header_text,
        );
        let half = text.size().x / 2. + 7.;
        let middle = (rect.left() + rect.width() * pointer).clamp(
            rect.left() + half,
            (rect.right() - half).max(rect.left() + half),
        );
        let label = Rect::from_center_size(
            pos2(middle, rect.top() - 14.),
            vec2(half * 2., text.size().y + 6.),
        );
        let above = ui
            .ctx()
            .layer_painter(LayerId::new(Order::Tooltip, response.id.with("time")));
        above.rect(
            label,
            4,
            p.header,
            Stroke::new(1_f32, rest),
            StrokeKind::Inside,
        );
        above.galley(label.center() - text.size() / 2., text, p.header_text);
    }
    response.on_hover_cursor(if state.enabled {
        CursorIcon::PointingHand
    } else {
        CursorIcon::Default
    });
    seek
}

/// One line in a list. Double click plays and right click opens the same menu as More.
pub(super) fn row<R>(
    ui: &mut Ui,
    height: f32,
    selected: bool,
    content: impl FnOnce(&mut Ui, bool) -> R,
) -> (Response, R) {
    let p = appearance::palette(ui);
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::CLICK);
    // Inside a card the highlight reaches past the text, so rows line up with the heading.
    let rect = if ui.available_width() < ui.ctx().screen_rect().width() * 0.45 {
        rect.expand2(vec2(10., 0.))
    } else {
        rect
    };
    let inside = response.contains_pointer() && ui.is_enabled();
    let hover = appearance::animate_bool(ui.ctx(), response.id.with("hover"), inside);
    let chosen = appearance::animate_bool(ui.ctx(), response.id.with("selected"), selected);
    if ui.is_rect_visible(rect) {
        ui.painter().rect_filled(
            rect,
            9,
            mix(
                mix(ui.visuals().panel_fill, p.subtle, hover),
                p.pale,
                chosen,
            ),
        );
        if chosen > 0. {
            let rail = Rect::from_min_size(
                pos2(rect.left(), rect.center().y - 12. * chosen),
                vec2(3., 24. * chosen),
            );
            ui.painter().rect_filled(rail, 2, p.accent);
        }
    }
    focus_ring(ui, &response, rect, 9, p.accent_text);
    let inner = ui
        .scope_builder(
            UiBuilder::new()
                .max_rect(rect.shrink2(vec2(10., 4.)))
                .layout(Layout::left_to_right(Align::Center)),
            |ui| content(ui, inside),
        )
        .inner;
    (response, inner)
}

/// A titled group of settings or facts.
pub(super) fn card<R>(ui: &mut Ui, title: &str, content: impl FnOnce(&mut Ui) -> R) -> R {
    let heading = (!title.is_empty()).then_some((title, ""));
    card_with(ui, heading, content).0
}

/// A card whose heading can carry one quiet action on the right, such as Open queue.
pub(super) fn card_with<R>(
    ui: &mut Ui,
    heading: Option<(&str, &str)>,
    content: impl FnOnce(&mut Ui) -> R,
) -> (R, bool) {
    let p = appearance::palette(ui);
    let mut opened = false;
    let inner = Frame::new()
        .fill(p.surface)
        .corner_radius(14)
        .inner_margin(if ui.ctx().screen_rect().height() < 680. {
            14
        } else {
            18
        })
        .show(ui, |ui| {
            ui.visuals_mut().panel_fill = p.surface;
            ui.visuals_mut().extreme_bg_color = p.subtle;
            ui.spacing_mut().item_spacing = vec2(8., 8.);
            ui.set_width(ui.available_width());
            if let Some((title, link)) = heading {
                ui.horizontal(|ui| {
                    ui.label(bold(title, 17.).color(p.text));
                    if !link.is_empty() {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            opened = ui.add(tertiary(ui, link)).clicked();
                        });
                    }
                });
            }
            content(ui)
        })
        .inner;
    ui.add_space(4.);
    (inner, opened)
}

/// Quiet supporting text under a control.
pub(super) fn note(ui: &mut Ui, text: &str) {
    let p = appearance::palette(ui);
    ui.label(RichText::new(text).size(13.).color(p.muted));
}
