//! Hand-drawn CC0 covers. Source images and crop details are in assets/moods/README.md.
use super::*;

const KARSIORI: &str = "KARSIORI STUDIO";
const MOUNTAINS: &str = "https://karsiori.itch.io/free-pixel-art-mountains-tileset-and-backgrounds";
const GITHUB: &str = "https://github.com/HaytamElbouhmidi/Bardwidth";
const KO_FI: &str = "https://ko-fi.com/haytamelbouhmidi";
const PATREON: &str = "https://www.patreon.com/c/HaytamElbouhmidi";
const LINK_SIZE: Vec2 = vec2(112., 36.);

struct Sleeve {
    png: &'static [u8],
    artist: &'static str,
    title: &'static str,
    source: &'static str,
}

// Keep credits and artwork together so the player and the gallery always agree.
fn sleeve(mood: Mood) -> Sleeve {
    match mood {
        Mood::Any => Sleeve {
            png: include_bytes!("../../assets/moods/any.png"),
            artist: KARSIORI,
            title: "Mountains · Cabin",
            source: MOUNTAINS,
        },
        Mood::Ambient => Sleeve {
            png: include_bytes!("../../assets/moods/ambient.png"),
            artist: "Vladimir Hovakimyan (Val_DeMar)",
            title: "Ambient Forest",
            source: "https://val-demar.itch.io/ambient-forest",
        },
        Mood::Tense => Sleeve {
            png: include_bytes!("../../assets/moods/tense.png"),
            artist: KARSIORI,
            title: "Dark Woods",
            source: "https://karsiori.itch.io/woods-tileset-and-background",
        },
        Mood::Energetic => Sleeve {
            png: include_bytes!("../../assets/moods/energetic.png"),
            artist: "Gianqui",
            title: "Pixel Skies",
            source: "https://gianqui.itch.io/pixel-skies",
        },
        Mood::Epic => Sleeve {
            png: include_bytes!("../../assets/moods/epic.png"),
            artist: KARSIORI,
            title: "Mountains · Peaks",
            source: MOUNTAINS,
        },
        Mood::Somber => Sleeve {
            png: include_bytes!("../../assets/moods/somber.png"),
            artist: KARSIORI,
            title: "City Landscape · Vol. 2",
            source: "https://karsiori.itch.io/free-pixel-art-city-landscape-version-2-parralax",
        },
    }
}

/// Each mood has one texture, irrespective of the number of songs or overrides.
#[derive(Default)]
pub(super) struct Sleeves([Option<TextureHandle>; Mood::ALL.len()]);

fn project_button(ui: &mut Ui, icon: widgets::Icon, label: &str, url: &str) {
    let p = appearance::palette(ui);
    let (rect, response) = ui.allocate_exact_size(LINK_SIZE, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, ui.is_enabled(), label));
    let active = response.hovered() || response.has_focus() || response.is_pointer_button_down_on();
    let fill = if active { p.pale } else { p.surface };
    let edge = if active { p.accent_text } else { p.rule };
    let painter = ui.painter();
    painter.rect(rect, 8, fill, Stroke::new(1_f32, edge), StrokeKind::Inside);
    let text = painter.layout_no_wrap(label.to_owned(), widgets::bold_font(14.), p.text);
    let start = rect.center() - vec2((text.size().x + 24.) / 2., 0.);
    widgets::draw_icon(painter, icon, start + vec2(8., 0.), 16., p.accent_text);
    let top = start + vec2(24., -text.size().y / 2.);
    painter.galley(top, text, p.text);
    if response.clicked() {
        ui.ctx().open_url(OpenUrl::new_tab(url));
    }
    response
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(url);
}

impl Sleeves {
    fn paint(&mut self, ui: &Ui, mood: Mood, rect: Rect) {
        let texture = self.0[mood as usize].get_or_insert_with(|| {
            let picture = sleeve(mood);
            let image = crate::covers::decode_image(picture.png, 480)
                .expect("bundled mood cover must be a valid PNG");
            let options = TextureOptions {
                magnification: TextureFilter::Nearest,
                mipmap_mode: Some(TextureFilter::Linear),
                ..TextureOptions::LINEAR
            };
            ui.ctx().load_texture(picture.title, image, options)
        });
        Image::new((texture.id(), rect.size()))
            .corner_radius(if rect.height() < 80. { 6 } else { 12 })
            .paint_at(ui, rect);
    }

    /// Resolve the song's current mood on each draw. A correction takes effect
    /// immediately, even when the album, file path and song ID stay the same.
    pub(super) fn fallback(&mut self, ui: &Ui, song: Option<&Track>, area: Rect) {
        let mood = song.map_or(Mood::Any, Track::soundtrack_mood);
        let square =
            Rect::from_center_size(area.center(), Vec2::splat(area.height().min(area.width())));
        self.paint(ui, mood, square);
    }

    pub(super) fn credits(&mut self, ui: &mut Ui) {
        let p = appearance::palette(ui);
        let compact = ui.ctx().screen_rect().height() < 680.;
        let size = if compact { 64. } else { 94. };
        ui.horizontal(|ui| {
            ui.label(widgets::bold("Cover artists", 19.).color(p.text));
            let space = ui.available_width() - 3. * (LINK_SIZE.x + ui.spacing().item_spacing.x);
            ui.add_space(space.max(0.));
            project_button(ui, widgets::Icon::Code, "GitHub", GITHUB);
            project_button(ui, widgets::Icon::Coffee, "Ko-fi", KO_FI);
            project_button(ui, widgets::Icon::Heart, "Patreon", PATREON);
        });
        ui.add_space(if compact { 4. } else { 8. });
        let columns = if ui.available_width() >= 665. { 2 } else { 1 };
        for pair in Mood::ALL.chunks(columns) {
            ui.columns(columns, |row| {
                for (ui, &mood) in row.iter_mut().zip(pair) {
                    let art = sleeve(mood);
                    Frame::new()
                        .fill(p.surface)
                        .corner_radius(14)
                        .inner_margin(if compact { 10 } else { 14 })
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                let (rect, _) =
                                    ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
                                self.paint(ui, mood, rect);
                                ui.add_space(if compact { 2. } else { 6. });
                                ui.allocate_ui_with_layout(
                                    vec2(ui.available_width(), size),
                                    Layout::top_down(Align::Min),
                                    |ui| {
                                        ui.spacing_mut().item_spacing.y =
                                            if compact { 3. } else { 6. };
                                        if !compact {
                                            ui.add_space(6.);
                                        }
                                        ui.label(widgets::bold(mood.label(), 16.).color(p.text));
                                        ui.label(
                                            RichText::new(art.artist).size(14.).color(p.muted),
                                        );
                                        ui.hyperlink_to(art.title, art.source);
                                    },
                                );
                            });
                        });
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_mood_has_a_distinct_square_cover_and_a_credit() {
        let mut images = Vec::new();
        for mood in Mood::ALL {
            let art = sleeve(mood);
            assert!(
                art.source.starts_with("https://")
                    && !art.artist.is_empty()
                    && !art.title.is_empty()
            );
            let image = crate::covers::decode_image(art.png, 480).unwrap();
            assert_eq!(image.width(), image.height());
            assert!(image.width() >= 160);
            assert!(!images.contains(&image), "Duplicate picture for {mood:?}");
            images.push(image);
        }
    }

    #[test]
    fn covers_follow_genre_tags_and_live_corrections_on_the_same_song() {
        let mut song = Track {
            genre: "ambient".into(),
            ..Track::default()
        };
        let mut sleeves = Sleeves::default();
        let ctx = Context::default();
        let _ = ctx.run(RawInput::default(), |ctx| {
            CentralPanel::default().show(ctx, |ui| {
                let rect = Rect::from_min_size(Pos2::ZERO, Vec2::splat(40.));
                sleeves.fallback(ui, None, rect);
                assert!(sleeves.0[Mood::Any as usize].is_some());
                sleeves.fallback(ui, Some(&song), rect);
                assert!(sleeves.0[Mood::Ambient as usize].is_some());
                song.tagged_mood = Mood::Tense;
                sleeves.fallback(ui, Some(&song), rect);
                assert!(sleeves.0[Mood::Tense as usize].is_some());
                song.mood_override = Some(Mood::Epic);
                sleeves.fallback(ui, Some(&song), rect);
                assert!(sleeves.0[Mood::Epic as usize].is_some());
            });
        });
    }
}
