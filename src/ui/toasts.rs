//! Bardwidth v0.22.0 | Short confirmations that never move the page, with Undo where it helps.

use super::widgets::{Icon, Place};
use super::*;

const SHOWN_SECONDS: f64 = 7.;
const MAX_TOASTS: usize = 3;

pub(super) struct Toast {
    id: u64,
    text: String,
    undo: Option<Command>,
    born: f64,
    until: f64,
}

/// Longer messages stay longer.
fn reading_time(text: &str) -> f64 {
    SHOWN_SECONDS + text.chars().count() as f64 * 0.03
}

impl App {
    pub(super) fn toast(&mut self, ctx: &Context, text: String, undo: Option<Command>) {
        let now = ctx.input(|input| input.time);
        self.state.toast_count += 1;
        self.state.toasts.push(Toast {
            id: self.state.toast_count,
            until: now + reading_time(&text),
            born: now,
            text,
            undo,
        });
        if self.state.toasts.len() > MAX_TOASTS {
            self.state.toasts.remove(0);
        }
    }

    pub(super) fn show_toasts(&mut self, ctx: &Context, v: &View) {
        let now = ctx.input(|input| input.time);
        // Messages from the engine use the same place and clear themselves after a while.
        if v.message.is_empty() {
            self.state.notice = None;
        } else if self
            .state
            .notice
            .as_ref()
            .is_none_or(|(text, _)| *text != v.message)
        {
            self.state.notice = Some((v.message.clone(), now + reading_time(&v.message)));
        }
        let notice = self
            .state
            .notice
            .as_ref()
            .filter(|(_, until)| now < *until)
            .cloned();
        if self.state.notice.is_some() && notice.is_none() {
            self.send(Command::ClearNotice);
        }
        self.state.toasts.retain(|toast| now < toast.until);
        if notice.is_none() && self.state.toasts.is_empty() {
            return;
        }
        let bar = containers::panel::PanelState::load(ctx, Id::new("player"))
            .map_or(96., |panel| panel.rect.height());
        let toasts = std::mem::take(&mut self.state.toasts);
        let mut kept = Vec::with_capacity(toasts.len());
        let mut next = f64::INFINITY;
        Area::new(Id::new("bardwidth-toasts"))
            .order(Order::Foreground)
            .anchor(Align2::RIGHT_BOTTOM, vec2(-20., -(bar + 12.)))
            .show(ctx, |ui| {
                ui.set_max_width(420.);
                ui.spacing_mut().item_spacing.y = 8.;
                if let Some((text, until)) = notice {
                    let (hovered, choice) = card(ui, &text, false, 1.);
                    if choice == Some(Choice::Close) {
                        self.state.notice = Some((text, now));
                        self.send(Command::ClearNotice);
                    } else if hovered {
                        self.state.notice = Some((text, until.max(now + 2.)));
                    }
                    next = next.min(until);
                }
                for mut toast in toasts {
                    let shown = if appearance::animations_enabled(ui.ctx()) {
                        ((now - toast.born) / 0.16).clamp(0., 1.) as f32
                    } else {
                        1.
                    };
                    if shown < 1. {
                        ui.ctx().request_repaint();
                    }
                    let (hovered, choice) = ui
                        .push_id(toast.id, |ui| {
                            card(ui, &toast.text, toast.undo.is_some(), shown)
                        })
                        .inner;
                    match choice {
                        Some(Choice::Undo) => {
                            if let Some(command) = toast.undo.take() {
                                self.send(command);
                            }
                        }
                        Some(Choice::Close) => {}
                        None => {
                            if hovered {
                                toast.until = toast.until.max(now + 2.);
                            }
                            next = next.min(toast.until);
                            kept.push(toast);
                        }
                    }
                }
            });
        self.state.toasts = kept;
        if next.is_finite() {
            ctx.request_repaint_after(Duration::from_secs_f64((next - now).clamp(0.02, 30.)));
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Choice {
    Undo,
    Close,
}

fn card(ui: &mut Ui, text: &str, undo: bool, shown: f32) -> (bool, Option<Choice>) {
    let p = appearance::palette(ui);
    let mut choice = None;
    let response = ui
        .scope(|ui| {
            ui.set_opacity(shown);
            Frame::new()
                .fill(p.surface)
                .stroke(Stroke::new(1_f32, p.rule))
                .corner_radius(6)
                .shadow(ui.visuals().popup_shadow)
                .inner_margin(Margin {
                    left: 16,
                    right: 8,
                    top: 8,
                    bottom: 8,
                })
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let room = 420. - 24. - 40. - if undo { 72. } else { 0. };
                        let galley = ui.painter().layout(
                            text.to_owned(),
                            FontId::proportional(14.),
                            p.text,
                            room,
                        );
                        ui.label(galley);
                        if undo && ui.add(action(ui, "Undo")).clicked() {
                            choice = Some(Choice::Undo);
                        }
                        if widgets::icon_button(ui, Icon::Close, "Dismiss", Place::Page).clicked() {
                            choice = Some(Choice::Close);
                        }
                    });
                })
                .response
        })
        .inner;
    ui.painter().rect_filled(
        Rect::from_min_size(
            response.rect.min + vec2(1., 6.),
            vec2(3., response.rect.height() - 12.),
        ),
        2,
        p.accent.gamma_multiply(shown),
    );
    (response.contains_pointer(), choice)
}
