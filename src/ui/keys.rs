//! Bardwidth v0.22.0 | Keyboard shortcuts that step aside while a control has the focus.

use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Shortcut {
    Toggle,
    Next,
    Previous,
    Louder,
    Quieter,
    Mute,
    Like,
    Search,
    Page(Tab),
    Help,
}

pub(super) const LIST: &[(&str, &str)] = &[
    ("Space", "Play or pause"),
    ("Ctrl + Right", "Next song"),
    ("Ctrl + Left", "Previous song"),
    ("Ctrl + Up or Down", "Change the volume"),
    ("M", "Mute or unmute"),
    ("L", "Like the current song"),
    ("Ctrl + F", "Search"),
    ("Ctrl + 1 to 6", "Open a page"),
    ("F1", "Show these shortcuts"),
];

const PAGES: [Tab; 6] = [
    Tab::NowPlaying,
    Tab::Library,
    Tab::Playlists,
    Tab::Queue,
    Tab::Games,
    Tab::Settings,
];

fn shortcut(key: Key, modifiers: Modifiers, free: bool, repeat: bool) -> Option<Shortcut> {
    if modifiers.command && !modifiers.alt && !modifiers.shift {
        let numbers = [
            Key::Num1,
            Key::Num2,
            Key::Num3,
            Key::Num4,
            Key::Num5,
            Key::Num6,
        ];
        return match key {
            Key::ArrowUp => Some(Shortcut::Louder),
            Key::ArrowDown => Some(Shortcut::Quieter),
            _ if repeat => None,
            Key::ArrowRight => Some(Shortcut::Next),
            Key::ArrowLeft => Some(Shortcut::Previous),
            Key::F => Some(Shortcut::Search),
            _ => numbers
                .iter()
                .position(|number| *number == key)
                .map(|index| Shortcut::Page(PAGES[index])),
        };
    }
    if !modifiers.is_none() || repeat {
        return None;
    }
    match key {
        Key::F1 => Some(Shortcut::Help),
        Key::Space if free => Some(Shortcut::Toggle),
        Key::M if free => Some(Shortcut::Mute),
        Key::L if free => Some(Shortcut::Like),
        _ => None,
    }
}

impl App {
    /// Read shortcuts before the interface does, so Ctrl with an arrow never moves the focus.
    pub(super) fn read_shortcuts(&mut self, ctx: &Context, raw: &mut RawInput) {
        if self.dialog.is_some() {
            return;
        }
        let focused = ctx.wants_keyboard_input();
        // Word navigation inside a text field keeps its usual meaning.
        let editing = focused && ctx.memory(|memory| memory.focused()) == Some(find::field_id());
        let mut found = Vec::new();
        raw.events.retain(|event| {
            let Event::Key {
                key,
                pressed: true,
                repeat,
                modifiers,
                ..
            } = event
            else {
                return true;
            };
            let arrow = matches!(
                key,
                Key::ArrowLeft | Key::ArrowRight | Key::ArrowUp | Key::ArrowDown
            );
            if focused && arrow && (editing || self.tab != Tab::NowPlaying) {
                return true;
            }
            if let Some(shortcut) = shortcut(*key, *modifiers, !focused, *repeat) {
                found.push(shortcut);
                return false;
            }
            true
        });
        if !found.is_empty() {
            // The letter itself would otherwise reach a field that opens in this frame.
            raw.events.retain(|event| !matches!(event, Event::Text(_)));
            self.state.shortcuts.extend(found);
        }
    }

    pub(super) fn run_shortcuts(&mut self, ctx: &Context, v: &View) {
        for shortcut in std::mem::take(&mut self.state.shortcuts) {
            match shortcut {
                Shortcut::Toggle => self.send(Command::Toggle),
                Shortcut::Next => self.send(Command::Next),
                Shortcut::Previous => self.send(Command::Previous),
                Shortcut::Louder | Shortcut::Quieter => {
                    let step = if shortcut == Shortcut::Louder {
                        0.05
                    } else {
                        -0.05
                    };
                    self.state.muted = None;
                    self.send(Command::Volume((v.db.volume + step).clamp(0., 1.)));
                }
                Shortcut::Mute => self.toggle_mute(v),
                Shortcut::Like => {
                    if let Some(song) = v.track() {
                        let liked = !v.db.is_liked(song);
                        self.send(Command::Like(song.id.clone(), liked));
                        self.toast(
                            ctx,
                            if liked {
                                format!("Liked {}.", song.title)
                            } else {
                                format!("Removed your like from {}.", song.title)
                            },
                            Some(Command::Like(song.id.clone(), !liked)),
                        );
                    }
                }
                Shortcut::Search => self.open_search(),
                Shortcut::Page(tab) => {
                    self.tab = tab;
                    if tab == Tab::Settings {
                        self.send(Command::RefreshOutputDevices);
                    }
                }
                Shortcut::Help => self.dialog = Some(Dialog::Shortcuts),
            }
        }
    }

    pub(super) fn shortcut_list(ui: &mut Ui) {
        let p = appearance::palette(ui);
        Grid::new("keyboard-shortcuts")
            .num_columns(2)
            .spacing([24., 8.])
            .show(ui, |ui| {
                for (keys, action) in LIST {
                    ui.label(widgets::bold(*keys, 13.).color(p.text));
                    ui.label(RichText::new(*action).size(14.).color(p.muted));
                    ui.end_row();
                }
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_and_space_work_only_when_no_control_has_the_focus() {
        let none = Modifiers::NONE;
        let ctrl = Modifiers::COMMAND | Modifiers::CTRL;
        assert_eq!(
            shortcut(Key::Space, none, true, false),
            Some(Shortcut::Toggle)
        );
        assert_eq!(shortcut(Key::Space, none, false, false), None);
        assert_eq!(shortcut(Key::Space, none, true, true), None);
        assert_eq!(shortcut(Key::L, Modifiers::SHIFT, true, false), None);
        assert_eq!(shortcut(Key::F1, none, false, false), Some(Shortcut::Help));
        assert_eq!(
            shortcut(Key::ArrowRight, ctrl, false, false),
            Some(Shortcut::Next)
        );
        assert_eq!(shortcut(Key::ArrowRight, none, true, false), None);
        assert_eq!(
            shortcut(Key::ArrowUp, ctrl, true, true),
            Some(Shortcut::Louder)
        );
        assert_eq!(
            shortcut(Key::Num2, ctrl, true, false),
            Some(Shortcut::Page(Tab::Library))
        );
        assert_eq!(
            shortcut(Key::C, ctrl, true, false),
            None,
            "copy still copies"
        );
    }
}
