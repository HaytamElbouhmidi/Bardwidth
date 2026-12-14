//! Bardwidth 0.20.0 | Corroborated text and interface context recognition.

use crate::{
    auto_cues,
    profile::{GameGenre, Situation},
};
use image::RgbImage;
use ocrs::{ImageSource, OcrEngine, OcrEngineParams};
use rten::ModelOptions;
use rten_imageproc::{BoundingRect, RotatedRect};
use std::{cell::OnceCell, fs, path::Path, time::Instant};

const DETECTOR: (&str, u64) = ("text-detection.onnx", 2_499_479);
const RECOGNIZER: (&str, u64) = ("text-recognition.onnx", recognizer::PRIMARY_BYTES as u64);
const MIN_TEXT_SCORE: f32 = 0.70;

#[cfg(all(test, any(windows, target_os = "linux")))]
#[path = "../tests/gameplay/evaluator.rs"]
mod gameplay_evaluation;

/// OCR can identify an active scene, a visible interruption, or neither.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum HudText {
    Scene(Situation),
    Inactive,
    Unknown,
}

mod context;
mod detector_model;
mod layout;
#[cfg(test)]
mod pipeline_tests;
mod reader;
mod recognizer;
mod sidebar;
pub use reader::Reader;

struct Engine {
    detector: OcrEngine,
    recognizer: recognizer::Recognizer,
    english_fallback: OnceCell<Option<recognizer::Recognizer>>,
}

fn load_engine(directory: &Path) -> Option<Engine> {
    load_engine_mode(directory, true)
}

fn load_engine_mode(directory: &Path, optimized: bool) -> Option<Engine> {
    fn model_bytes(directory: &Path, (name, bytes): (&str, u64)) -> Option<Vec<u8>> {
        let path = directory.join(name);
        let metadata = fs::metadata(&path).ok()?;
        if !metadata.is_file() || metadata.len() != bytes {
            return None;
        }
        use std::io::Read;
        let mut data = Vec::with_capacity(bytes as usize);
        fs::File::open(path)
            .ok()?
            .take(bytes + 1)
            .read_to_end(&mut data)
            .ok()?;
        if data.len() as u64 != bytes {
            return None;
        }
        use sha2::{Digest, Sha256};
        let expected = match name {
            "text-detection.onnx" => {
                "a917b23dbd9524b465df7e922641b3ff2981623df4ded5a0234004ef2fee7cfe"
            }
            "text-recognition.onnx" => recognizer::PRIMARY_SHA256,
            _ => return None,
        };
        (format!("{:x}", Sha256::digest(&data)) == expected).then_some(data)
    }

    let detection = model_bytes(directory, DETECTOR)?;
    let detection = if optimized {
        detector_model::specialize(&detection)?
    } else {
        detection
    };
    let detector = OcrEngine::new(OcrEngineParams {
        detection_model: Some(
            ModelOptions::with_all_ops()
                .prepack_weights(optimized)
                .load(detection)
                .ok()?,
        ),
        recognition_model: None,
        ..Default::default()
    })
    .ok()?;
    Some(Engine {
        detector,
        recognizer: recognizer::Recognizer::primary(
            model_bytes(directory, RECOGNIZER)?,
            optimized,
        )?,
        english_fallback: OnceCell::new(),
    })
}

#[cfg(test)]
fn read_situation(engine: &Engine, genre: GameGenre, frame: &RgbImage) -> HudText {
    recognize_hud(engine, genre, frame).unwrap_or(HudText::Unknown)
}

fn read_situation_region(
    engine: &Engine,
    genre: GameGenre,
    frame: &RgbImage,
    viewport: [u16; 4],
    deadline: Option<Instant>,
) -> HudText {
    if viewport == [0, 0, 1000, 1000] {
        return context::read(engine, genre, frame, deadline)
            .map_or(HudText::Unknown, |reading| reading.text);
    }
    recognize_hud_lines_until(engine, genre, frame, viewport, deadline)
        .map_or(HudText::Unknown, |lines| {
            classify_region(genre, lines, viewport)
        })
}

fn classify_region(genre: GameGenre, lines: Vec<HudLine>, viewport: [u16; 4]) -> HudText {
    if viewport == [0, 0, 1000, 1000] {
        return classify(genre, lines);
    }
    if viewport == sidebar::VIEWPORT {
        return if menus::visible_controls(genre, &lines) {
            HudText::Scene(Situation::Menu)
        } else {
            HudText::Unknown
        };
    }
    // Focused captures omit surrounding menus and gameplay. They can confirm
    // a queue status but cannot safely establish another kind of scene.
    if let Some(phase) = queue::phase(genre, &lines) {
        HudText::Scene(phase)
    } else {
        HudText::Unknown
    }
}

#[cfg(test)]
fn recognize_hud(engine: &Engine, genre: GameGenre, frame: &RgbImage) -> Option<HudText> {
    Some(classify(genre, recognize_hud_lines(engine, genre, frame)?))
}

#[cfg(test)]
fn recognize_hud_lines(
    engine: &Engine,
    genre: GameGenre,
    frame: &RgbImage,
) -> Option<Vec<HudLine>> {
    recognize_hud_lines_region(engine, genre, frame, [0, 0, 1000, 1000])
}

#[cfg(test)]
fn recognize_hud_lines_region(
    engine: &Engine,
    genre: GameGenre,
    frame: &RgbImage,
    viewport: [u16; 4],
) -> Option<Vec<HudLine>> {
    recognize_hud_lines_until(engine, genre, frame, viewport, None)
}

fn recognize_hud_lines_until(
    engine: &Engine,
    genre: GameGenre,
    frame: &RgbImage,
    viewport: [u16; 4],
    deadline: Option<Instant>,
) -> Option<Vec<HudLine>> {
    let fresh = || deadline.is_none_or(|limit| Instant::now() < limit);
    if viewport[0] >= viewport[2]
        || viewport[1] >= viewport[3]
        || viewport[2] > 1000
        || viewport[3] > 1000
        || !fresh()
    {
        return None;
    }
    if frame.width() == 0 || frame.height() < 2 {
        return None;
    }
    let sidebar = viewport == sidebar::VIEWPORT;
    let focused_queue = viewport != [0, 0, 1000, 1000] && !sidebar;
    let packed = sidebar.then(|| sidebar::pack(frame));
    let source = packed.as_ref().unwrap_or(frame);
    // Enlargement helps the detector locate very small native glyphs. The
    // recognizer always reads the original pixels after coordinates are restored.
    let scale = if focused_queue {
        (960 / source.width())
            .min(216 / source.height())
            .clamp(1, 3)
    } else {
        1
    };
    let enlarged = (scale > 1).then(|| {
        image::imageops::resize(
            source,
            source.width() * scale,
            source.height() * scale,
            image::imageops::FilterType::Triangle,
        )
    });
    let detection_source = enlarged.as_ref().unwrap_or(source);
    let input = engine
        .detector
        .prepare_input(
            ImageSource::from_bytes(detection_source.as_raw(), detection_source.dimensions())
                .ok()?,
        )
        .ok()?;
    let mut words = engine.detector.detect_words(&input).ok()?;
    if !fresh() || words.len() > 512 {
        return None;
    }
    // Keep layout and recognition bounded on text-heavy screens. Header,
    // sidebar and footer controls can remain readable beside a help paragraph.
    if words.len() > 100 {
        words.sort_by_cached_key(|word| {
            let center = word.center();
            let [x, y] = if sidebar {
                sidebar::original_center([center.x, center.y], frame.width(), frame.height())
            } else {
                [center.x / scale as f32, center.y / scale as f32]
            };
            let edge = x <= frame.width() as f32 * 0.26
                || y <= frame.height() as f32 * 0.18
                || y >= frame.height() as f32 * 0.80;
            std::cmp::Reverse((edge, (word.height() * 100.0) as u32))
        });
        words.truncate(100);
    }
    let mut groups = if sidebar {
        let seam = frame.width() as f32;
        let (left, right): (Vec<_>, Vec<_>) = words
            .into_iter()
            .filter(|word| {
                let bounds = word.bounding_rect();
                bounds.right() <= seam || bounds.left() >= seam
            })
            .partition(|word| word.center().x < seam);
        let mut groups = engine.detector.find_text_lines(&input, &left);
        groups.extend(engine.detector.find_text_lines(&input, &right));
        groups
    } else {
        engine.detector.find_text_lines(&input, &words)
    };
    // Keep the detector's geometry through grouping. The upstream line
    // grouper requires five pixels of overlap, which tiny native glyphs lack.
    if scale > 1 {
        for word in groups.iter_mut().flatten() {
            *word = layout::detected_to_native(*word, scale)?;
        }
    }
    let groups = layout::merge_overlapping_lines(groups);
    let mut lines = layout::split_controls(groups, source.width());
    if lines.len() > 36 {
        lines.sort_by_cached_key(|words| {
            let size = words.iter().map(|word| word.height() as i32).max();
            std::cmp::Reverse(size)
        });
        lines.truncate(36);
    }
    let mut recognized = engine.recognizer.read_lines(source, &lines, deadline)?;
    #[cfg(test)]
    if std::env::var("BARDWIDTH_OCR_TRACE").as_deref() == Ok("1") {
        eprintln!("ocr_primary scale={scale} viewport={viewport:?} lines={recognized:?}");
    }
    let retry_indices = if focused_queue {
        let visible: Vec<_> = recognized
            .iter()
            .flatten()
            .filter_map(|line| map_recognized(line, frame, viewport))
            .collect();
        let known_queue = queue::phase(genre, &visible).is_some();
        if known_queue {
            Vec::new()
        } else {
            queue_retry_indices(&recognized, &lines, frame, viewport)
        }
    } else if viewport == [0, 0, 1000, 1000] && genre == GameGenre::Racing && lines.len() <= 3 {
        let visible: Vec<_> = recognized
            .iter()
            .flatten()
            .filter_map(|line| map_recognized(line, frame, viewport))
            .collect();
        if classify(genre, visible) == HudText::Unknown {
            // A sparse racing HUD gets at most one independent banner read.
            // The second model must still produce an exact supported label.
            recognized
                .iter()
                .enumerate()
                .filter_map(|(index, line)| {
                    let line = map_recognized(line.as_ref()?, frame, viewport)?;
                    (line.banner()
                        && (5..=32).contains(&line.text.len())
                        && line.text.split_whitespace().count() <= 3
                        && line.right - line.left >= 150)
                        .then_some((line.line_height, index))
                })
                .max()
                .map(|(_, index)| vec![index])
                .unwrap_or_default()
        } else {
            Vec::new()
        }
    } else {
        Vec::new()
    };
    #[cfg(test)]
    if std::env::var("BARDWIDTH_OCR_TRACE").as_deref() == Ok("1") {
        eprintln!("ocr_english_retry indices={retry_indices:?}");
    }
    if !retry_indices.is_empty() {
        if !fresh() {
            return None;
        }
        let fallback = engine
            .english_fallback
            .get_or_init(recognizer::Recognizer::english_fallback)
            .as_ref()?;
        let selected: Vec<_> = retry_indices
            .iter()
            .map(|&index| lines[index].clone())
            .collect();
        let retries = fallback.read_lines(source, &selected, deadline)?;
        #[cfg(test)]
        if std::env::var("BARDWIDTH_OCR_TRACE").as_deref() == Ok("1") {
            eprintln!("ocr_english_fallback lines={retries:?}");
        }
        for (index, retry) in retry_indices.into_iter().zip(retries) {
            if retry
                .as_ref()
                .is_some_and(|line| line.mean_character_probability >= 0.75)
            {
                recognized[index] = retry;
            }
        }
    }
    if !fresh() {
        return None;
    }
    Some(
        recognized
            .iter()
            .flatten()
            .filter_map(|line| map_recognized(line, frame, viewport))
            .collect(),
    )
}

fn map_recognized(
    line: &recognizer::RecognizedLine,
    frame: &RgbImage,
    viewport: [u16; 4],
) -> Option<HudLine> {
    if line.mean_character_probability < MIN_TEXT_SCORE {
        return None;
    }
    HudLine::new(&line.text, map_bounds(line.bounds, frame, viewport)?)
}

fn map_bounds(bounds: [i32; 4], frame: &RgbImage, viewport: [u16; 4]) -> Option<[i32; 4]> {
    let [left, top, right, bottom] = if viewport == sidebar::VIEWPORT {
        sidebar::unpack_bounds(bounds, frame.width(), frame.height())?
    } else {
        bounds
    };
    let (x, y, width, height) = if viewport == [0, 0, 1000, 1000] {
        auto_cues::viewport(frame)
    } else {
        (0, 0, frame.width(), frame.height())
    };
    if width == 0 || height == 0 {
        return None;
    }
    let (x, y, width, height) = (x as i32, y as i32, width as i32, height as i32);
    let [vl, vt, vr, vb] = viewport.map(i32::from);
    let mapped = [
        vl + ((left - x) * 1000 / width).clamp(0, 1000) * (vr - vl) / 1000,
        vt + ((top - y) * 1000 / height).clamp(0, 1000) * (vb - vt) / 1000,
        vl + ((right - x) * 1000 / width).clamp(0, 1000) * (vr - vl) / 1000,
        vt + ((bottom - y) * 1000 / height).clamp(0, 1000) * (vb - vt) / 1000,
    ];
    (mapped[0] < mapped[2] && mapped[1] < mapped[3]).then_some(mapped)
}

// A native queue retry needs an independently read colon clock and nearby text.
// It retries real detected boxes without correcting words or inventing a status.
fn queue_retry_indices(
    recognized: &[Option<recognizer::RecognizedLine>],
    lines: &[Vec<RotatedRect>],
    frame: &RgbImage,
    viewport: [u16; 4],
) -> Vec<usize> {
    let clocks: Vec<_> = recognized
        .iter()
        .flatten()
        .filter(|line| line.mean_character_probability >= 0.85)
        .filter_map(|line| map_recognized(line, frame, viewport))
        .filter(|line| {
            line.queue_clock
                && line
                    .text
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || byte == b' ')
        })
        .collect();
    let mut candidates: Vec<_> = lines
        .iter()
        .enumerate()
        .filter_map(|(index, words)| {
            if recognized
                .get(index)
                .and_then(Option::as_ref)
                .is_some_and(|line| queue::has_clock(&line.text))
            {
                return None;
            }
            let mut bounds = [
                f32::INFINITY,
                f32::INFINITY,
                f32::NEG_INFINITY,
                f32::NEG_INFINITY,
            ];
            for word in words {
                let rect = word.bounding_rect();
                bounds[0] = bounds[0].min(rect.left());
                bounds[1] = bounds[1].min(rect.top());
                bounds[2] = bounds[2].max(rect.right());
                bounds[3] = bounds[3].max(rect.bottom());
            }
            if bounds.iter().any(|value| !value.is_finite()) {
                return None;
            }
            let native = [
                bounds[0].floor() as i32,
                bounds[1].floor() as i32,
                bounds[2].ceil() as i32,
                bounds[3].ceil() as i32,
            ];
            let [left, top, right, bottom] = map_bounds(native, frame, viewport)?;
            if !(10..=100).contains(&(bottom - top)) {
                return None;
            }
            clocks
                .iter()
                .filter_map(|clock| {
                    let dx = ((left + right) / 2 - clock.center_x()).abs();
                    let dy = ((top + bottom) / 2 - clock.center_y()).abs();
                    (dx <= 160
                        && (8..=140).contains(&dy)
                        && right - left >= (clock.right - clock.left) * 3 / 4)
                        .then_some(dx + dy)
                })
                .min()
                .map(|distance| (distance, index))
        })
        .collect();
    candidates.sort_unstable();
    candidates.truncate(2);
    candidates.into_iter().map(|(_, index)| index).collect()
}

/// OCR bounds in thousandths of the visible game viewport.
#[derive(Clone, Debug)]
struct HudLine {
    text: String,
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
    line_height: i32,
    race_clock: bool,
    queue_clock: bool,
}

// Fold common Latin diacritics consistently with the bundled OCR alphabet.
// Other scripts remain intact so partial Latin fragments cannot become cues.
fn normalized_label(text: &str) -> String {
    let folded: String = text
        .chars()
        .flat_map(char::to_lowercase)
        .filter(|character| !('\u{0300}'..='\u{036f}').contains(character))
        .map(|character| match character {
            'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' | 'ą' => 'a',
            'ć' | 'ç' | 'č' => 'c',
            'é' | 'è' | 'ê' | 'ë' | 'ę' | 'ě' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ł' => 'l',
            'ń' | 'ñ' | 'ň' => 'n',
            'ó' | 'ò' | 'ô' | 'ö' | 'õ' | 'ő' => 'o',
            'ś' | 'š' | 'ş' => 's',
            'ú' | 'ù' | 'û' | 'ü' | 'ű' => 'u',
            'ý' | 'ÿ' => 'y',
            'ź' | 'ż' | 'ž' => 'z',
            character => character,
        })
        .collect();
    let normalized = folded
        .split(|character: char| !(character.is_alphanumeric() || matches!(character, '/' | '%')))
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    canonical_label(&normalized).to_owned()
}

// Exact translations from the upstream SuperTuxKart and Wesnoth catalogs.
// The same position, genre, menu and conflicting-result checks still apply.
fn canonical_label(phrase: &str) -> &str {
    let phrase = queue::canonical_label(phrase);
    match phrase {
        "letzte runde" | "ultima vuelta" | "dernier tour" | "ultimo giro"
        | "ostatnie okrazenie" | "ultima volta" => "final lap",
        "sieg" | "victoria" | "victoire" | "vittoria" | "zwyciestwo" | "vitoria" => "victory",
        "niederlage" | "derrota" | "defaite" | "sconfitta" | "porazka" => "defeat",
        "du hast das rennen gewonnen"
        | "has ganado la carrera"
        | "tu as gagne la course"
        | "hai vinto la gara"
        | "wygrales wyscig"
        | "parabens ganhou a corrida" => "you won the race",
        "en pausa" | "pausado" => "paused",
        "pausa" | "pauza" => "pause",
        "rennen neu starten"
        | "reiniciar carrera"
        | "recommencer la course"
        | "ricomincia gara"
        | "powtorz wyscig"
        | "reiniciar partida" => "restart race",
        "rennen beenden"
        | "salir de la carrera"
        | "quitter la course"
        | "abbandona gara"
        | "wyjscie z wyscigu"
        | "sair da corrida" => "exit race",
        "rennen aufgeben"
        | "abandonar carrera"
        | "abandonner la course"
        | "przerwij wyscig"
        | "desistir da partida" => "give up race",
        "zuruck zum rennen"
        | "volver a la carrera"
        | "retour a la course"
        | "torna alla gara"
        | "powrot do wyscigu"
        | "retornar ao jogo" => "back to race",
        "einstellungen" | "opciones" | "opzioni" | "opcje" | "configuracoes" => "options",
        "grafik" | "graficos" | "graphismes" | "grafica" | "grafika" => "graphics",
        "ton" | "sonido" | "dzwiek" => "audio",
        "steuerung" | "controles" | "commandes" | "controlli" | "sterowanie" | "controladores" => {
            "controls"
        }
        "sprache" | "idioma" | "langue" | "lingua" | "jezyk" => "language",
        "allgemein" | "generale" | "ogolne" | "geral" => "general",
        "spieler" | "jugadores" | "joueurs" | "giocatori" | "gracze" | "jogadores" => "players",
        _ => phrase,
    }
}

impl HudLine {
    fn new(text: &str, bounds: [i32; 4]) -> Option<Self> {
        let [left, top, right, bottom] = bounds.map(|value| value.clamp(0, 1000));
        if text.len() > 110 || text.is_empty() || left >= right || top >= bottom {
            return None;
        }
        let race_clock = is_race_clock(text);
        let queue_clock = queue::has_clock(text);
        let text = normalized_label(text);
        (!text.is_empty()).then_some(Self {
            text,
            left,
            top,
            right,
            bottom,
            line_height: bottom - top,
            race_clock,
            queue_clock,
        })
    }

    #[cfg(test)]
    fn in_viewport(mut self, viewport: [u16; 4]) -> Option<Self> {
        let [left, top, right, bottom] = viewport.map(i32::from);
        self.left = left + self.left * (right - left) / 1000;
        self.right = left + self.right * (right - left) / 1000;
        self.top = top + self.top * (bottom - top) / 1000;
        self.bottom = top + self.bottom * (bottom - top) / 1000;
        self.line_height = self.bottom - self.top;
        (self.left < self.right && self.top < self.bottom).then_some(self)
    }

    fn center_x(&self) -> i32 {
        (self.left + self.right) / 2
    }

    fn center_y(&self) -> i32 {
        (self.top + self.bottom) / 2
    }

    fn centered(&self) -> bool {
        (160..=840).contains(&self.center_x())
    }

    fn banner(&self) -> bool {
        self.centered() && (95..=835).contains(&self.center_y()) && self.line_height >= 32
    }

    fn shooter_round_hud(&self) -> bool {
        (280..=720).contains(&self.center_x())
            && (65..=420).contains(&self.center_y())
            && self.line_height >= 22
            && self.right - self.left >= 65
    }

    fn lower(&self) -> bool {
        self.center_y() >= 540
    }

    fn in_chat(&self) -> bool {
        self.lower() && self.left < 100 && self.center_x() < 280
    }

    fn near(&self, other: &Self, horizontal: i32, vertical: i32) -> bool {
        (self.center_x() - other.center_x()).abs() <= horizontal
            && (self.center_y() - other.center_y()).abs() <= vertical
    }

    fn joined(&self, next: &Self) -> Option<Self> {
        if self.in_chat()
            || next.in_chat()
            || self.text.len() + next.text.len() > 80
            || self.line_height.min(next.line_height) * 2 < self.line_height.max(next.line_height)
        {
            return None;
        }
        // Require close neighbors at a similar scale. Avoid joining unrelated
        // scoreboard, dialogue, and menu entries that happen to share a column.
        let same_row = (self.center_y() - next.center_y()).abs() <= self.line_height / 3
            && (-8..=36).contains(&(next.left - self.right));
        let same_column = (-6..=42).contains(&(next.top - self.bottom))
            && ((self.center_x() - next.center_x()).abs() <= 85
                || (self.left - next.left).abs() <= 35);
        (same_row || same_column).then(|| Self {
            text: canonical_label(&format!("{} {}", self.text, next.text)).to_owned(),
            left: self.left.min(next.left),
            top: self.top.min(next.top),
            right: self.right.max(next.right),
            bottom: self.bottom.max(next.bottom),
            line_height: self.line_height.min(next.line_height),
            race_clock: false,
            queue_clock: self.queue_clock || next.queue_clock,
        })
    }
}

#[path = "game_text/queue.rs"]
mod queue;

mod hand_layout;
mod lifecycle;
mod menu_panels;
mod menus;
mod paused_choices;
mod planning;
#[cfg(test)]
mod relational_test_support;
mod shop_grid;

#[cfg(test)]
#[path = "../tests/gameplay/queue_evaluator.rs"]
mod queue_evaluation;

fn classify(genre: GameGenre, lines: impl IntoIterator<Item = HudLine>) -> HudText {
    let lines: Vec<HudLine> = lines.into_iter().collect();
    classify_with_details(genre, &lines, &[])
}

fn classify_with_details(
    genre: GameGenre,
    lines: &[HudLine],
    planning_details: &[HudLine],
) -> HudText {
    classify_with_capture_veto(genre, lines, planning_details, false)
}

fn classify_with_capture_veto(
    genre: GameGenre,
    lines: &[HudLine],
    planning_details: &[HudLine],
    capture_opponent_veto: bool,
) -> HudText {
    let phase = lifecycle::phase(genre, lines);
    if let Some(phase) = phase.filter(|phase| matches!(phase, Situation::Reconnecting)) {
        return HudText::Scene(phase);
    }
    let loading = lines.iter().any(loading_banner);
    let menu = lines
        .iter()
        .any(|line| inactive_banner(line) && !loading_banner(line))
        || navigation_menu(lines)
        || settings_menu(lines)
        || menus::visible_controls(genre, lines)
        || (genre == GameGenre::Racing && racing_navigation_menu(lines));
    if loading && menu {
        // Both interruptions are visible, so do not invent which panel owns the scene.
        return HudText::Inactive;
    }
    if loading {
        return HudText::Scene(Situation::Loading);
    }
    if let Some(phase) = queue::phase(genre, lines) {
        return HudText::Scene(phase);
    }
    if menu {
        return HudText::Scene(Situation::Menu);
    }
    let mut outcome = None;
    for line in lines {
        rank_reading(
            &mut outcome,
            read_line(genre, line).filter(|(_, scene)| scene.is_outcome()),
        );
    }
    if let Some((_, outcome)) = outcome {
        return outcome.map_or(HudText::Unknown, HudText::Scene);
    }
    if lifecycle::scorecard(genre, lines) {
        return HudText::Scene(Situation::Results);
    }
    if let Some(phase) = phase {
        return HudText::Scene(phase);
    }
    if menus::reward_choice_menu(lines)
        || (!capture_opponent_veto
            && !planning::other_turn(planning_details)
            && menu_panels::structured_menu(lines))
    {
        return HudText::Scene(Situation::Menu);
    }
    if let Some(phase) = planning::phase_with_details(genre, lines, planning_details) {
        return HudText::Scene(phase);
    }

    let mut best = None;
    for line in lines {
        let reading = read_line(genre, line);
        rank_reading(&mut best, reading);
        if reading.is_none() && split_prefix(&line.text) {
            for other in lines {
                if let Some(joined) = line.joined(other) {
                    if inactive_banner(&joined) {
                        return HudText::Scene(if loading_banner(&joined) {
                            Situation::Loading
                        } else {
                            Situation::Menu
                        });
                    }
                    rank_reading(&mut best, read_line(genre, &joined));
                }
            }
        }
    }
    match best {
        Some((_, Some(situation))) => HudText::Scene(situation),
        Some((_, None)) => HudText::Unknown,
        None if matches!(genre, GameGenre::TurnBased | GameGenre::Auto)
            && battle_menu(lines, genre == GameGenre::Auto) =>
        {
            HudText::Scene(Situation::Combat)
        }
        None if genre == GameGenre::Racing && racing_hud(lines) => {
            HudText::Scene(Situation::RacePressure)
        }
        None => HudText::Unknown,
    }
}

fn split_prefix(phrase: &str) -> bool {
    matches!(
        phrase,
        "final"
            | "final lap"
            | "last"
            | "lap"
            | "round"
            | "match"
            | "stage"
            | "battle"
            | "game"
            | "boss"
            | "critical"
            | "low"
            | "your"
            | "you"
            | "loading"
            | "pause"
            | "race"
            | "buy"
            | "buy time"
            | "buy time remaining"
            | "buy time left"
            | "warmup"
            | "warmup ending"
            | "match starting in"
            | "match restarting in"
            | "counter"
            | "counter terrorists"
            | "terrorists"
            | "letzte"
            | "ultima"
            | "dernier"
            | "ultimo"
            | "ostatnie"
    ) || (phrase.starts_with("your ") || phrase.starts_with("our ") || phrase.starts_with("the "))
        && phrase.split_whitespace().count() <= 5
}

fn rank_reading(best: &mut Option<(u8, Option<Situation>)>, reading: Option<(u8, Situation)>) {
    let Some((priority, situation)) = reading else {
        return;
    };
    match best {
        Some((weight, selected)) if priority == *weight && *selected != Some(situation) => {
            *selected = None;
        }
        Some((weight, _)) if priority <= *weight => {}
        _ => *best = Some((priority, Some(situation))),
    }
}

fn inactive_banner(line: &HudLine) -> bool {
    let phrase = line.text.as_str();
    if line.banner()
        && matches!(
            phrase,
            "loading"
                | "now loading"
                | "loading game"
                | "loading level"
                | "loading match"
                | "loading next area"
                | "connecting to server"
        )
    {
        return true;
    }
    if !line.in_chat() && line.line_height >= 25 {
        if matches!(
            phrase,
            "match history"
                | "replay browser"
                | "select a track"
                | "track select"
                | "chapter select"
        ) {
            return true;
        }
        if let Some(percent) = phrase
            .strip_prefix("loading ")
            .and_then(|text| text.strip_suffix('%'))
            && percent
                .trim()
                .parse::<u8>()
                .is_ok_and(|percent| percent <= 100)
        {
            return true;
        }
    }
    false
}

fn loading_banner(line: &HudLine) -> bool {
    let phrase = line.text.as_str();
    line.banner()
        && matches!(
            phrase,
            "loading"
                | "now loading"
                | "loading game"
                | "loading level"
                | "loading match"
                | "loading next area"
        )
        || !line.in_chat()
            && line.line_height >= 25
            && phrase
                .strip_prefix("loading ")
                .and_then(|percent| percent.strip_suffix('%'))
                .is_some_and(|percent| {
                    percent
                        .trim()
                        .parse::<u8>()
                        .is_ok_and(|percent| percent <= 100)
                })
}

fn navigation_menu(lines: &[HudLine]) -> bool {
    // A pause status can sit over ordinary gameplay or event narration.
    // Require separate navigation controls before calling it a menu.
    lines.iter().any(|title| {
        let phrase = title.text.as_str();
        if !title.banner()
            || !matches!(
                phrase,
                "pause"
                    | "paused"
                    | "game paused"
                    | "match paused"
                    | "pause menu"
                    | "main menu"
                    | "settings"
                    | "options"
                    | "game menu"
                    | "training menu"
            )
        {
            return false;
        }
        let mut controls = 0_u8;
        for line in lines {
            if line.top <= title.top || !title.near(line, 350, 590) {
                continue;
            }
            controls |= match line.text.as_str() {
                "resume" | "resume game" | "continue game" => 1,
                "restart" | "restart race" | "restart level" | "retry" => 2,
                "quit game" | "exit game" | "return to main menu" | "quit to menu" => 4,
                "settings" | "options" | "controls" | "video settings" | "audio settings" => 8,
                "new game" | "load game" | "select level" => 16,
                _ => 0,
            };
        }
        controls.count_ones() >= 2
    })
}

fn settings_menu(lines: &[HudLine]) -> bool {
    // A title alone is not enough. Require a coherent settings sidebar below it.
    // This also handles headers near the top edge and light or dark menu themes.
    lines.iter().any(|title| {
        let words: Vec<_> = title.text.split_whitespace().collect();
        let settings_word = |word: &str| matches!(canonical_label(word), "settings" | "options");
        if words.is_empty()
            || words.len() > 5
            || !(settings_word(words[0]) || settings_word(words[words.len() - 1]))
            || !(180..=820).contains(&title.center_x())
            || title.center_y() > 150
            || !(32..=120).contains(&title.line_height)
        {
            return false;
        }
        let categories: Vec<_> = lines
            .iter()
            .filter(|line| {
                line.top > title.bottom
                    && line.center_x() <= 320
                    && line.right - line.left <= 320
                    && (20..=80).contains(&line.line_height)
            })
            .filter_map(|line| {
                let (category, exact) = settings_category(&line.text)?;
                Some((line, category, exact))
            })
            .collect();
        categories.iter().any(|(anchor, _, _)| {
            let mut mask = 0_u8;
            let mut exact_mask = 0_u8;
            let mut top = 1000;
            let mut bottom = 0;
            for (line, category, exact) in &categories {
                if (anchor.center_x() - line.center_x()).abs() <= 90 {
                    mask |= category;
                    if *exact {
                        exact_mask |= category;
                    }
                    top = top.min(line.top);
                    bottom = bottom.max(line.bottom);
                }
            }
            exact_mask.count_ones() >= 3 && (mask & 7).count_ones() >= 2 && bottom - top >= 120
        })
    })
}

fn settings_category(phrase: &str) -> Option<(u8, bool)> {
    let exact = match phrase {
        "graphics" | "video" => 1_u8,
        "audio" | "sound" => 2,
        "controls" | "input" => 4,
        "general" => 8,
        "language" => 16,
        "players" => 32,
        "accessibility" => 64,
        "user interface" | "interface" => 128,
        _ => 0,
    };
    if exact != 0 {
        return Some((exact, true));
    }
    // Small HUD text can lose one character. Only longer sidebar categories
    // may be corrected, and the caller still requires three exact categories.
    if !phrase.is_ascii() || !(6..=14).contains(&phrase.len()) {
        return None;
    }
    [
        ("graphics", 1),
        ("controls", 4),
        ("general", 8),
        ("language", 16),
        ("players", 32),
        ("accessibility", 64),
        ("interface", 128),
    ]
    .into_iter()
    .find_map(|(label, category)| {
        one_character_difference(phrase, label).then_some((category, false))
    })
}

fn one_character_difference(left: &str, right: &str) -> bool {
    let (left, right) = (left.as_bytes(), right.as_bytes());
    if left.len().abs_diff(right.len()) > 1 {
        return false;
    }
    let (mut a, mut b, mut differences) = (0, 0, 0);
    while a < left.len() && b < right.len() {
        if left[a] == right[b] {
            a += 1;
            b += 1;
        } else {
            differences += 1;
            if differences > 1 {
                return false;
            }
            if left.len() >= right.len() {
                a += 1;
            }
            if right.len() >= left.len() {
                b += 1;
            }
        }
    }
    differences + left.len() - a + right.len() - b == 1
}

fn racing_navigation_menu(lines: &[HudLine]) -> bool {
    // Menu buttons can be recognized as a single row without spaces within labels.
    // Require several distinct race commands within one compact region of the screen.
    let labels: [(&str, &[&str]); 4] = [
        ("backtorace", &["back", "to", "race"]),
        ("restartrace", &["restart", "race"]),
        ("giveuprace", &["give", "up", "race"]),
        ("exitrace", &["exit", "race"]),
    ];
    let commands: Vec<_> = lines
        .iter()
        .filter(|line| line.centered() && (180..=860).contains(&line.center_y()))
        .filter_map(|line| {
            let words: Vec<_> = line.text.split_ascii_whitespace().collect();
            let mut mask = 0_u8;
            for (index, (compact, spaced)) in labels.iter().enumerate() {
                if words.contains(compact)
                    || words.windows(spaced.len()).any(|part| part == *spaced)
                {
                    mask |= 1 << index;
                }
            }
            (mask != 0).then_some((line, mask))
        })
        .collect();
    commands.iter().any(|(anchor, _)| {
        commands
            .iter()
            .filter(|(line, _)| anchor.near(line, 350, 185))
            .fold(0_u8, |mask, (_, commands)| mask | commands)
            .count_ones()
            >= 3
    })
}

fn battle_menu(lines: &[HudLine], unknown_genre: bool) -> bool {
    let commands: Vec<(&HudLine, u8)> = lines
        .iter()
        .filter(|line| line.lower())
        .filter_map(|line| {
            let mut controls = 0_u8;
            for word in line.text.split_whitespace() {
                let command = match word {
                    "fight" | "attack" => 1,
                    "bag" | "items" => 2,
                    "pokemon" | "party" => 4,
                    "run" | "flee" | "escape" => 8,
                    _ => return None,
                };
                controls |= command;
            }
            (controls != 0).then_some((line, controls))
        })
        .collect();
    commands.iter().any(|(fight, command)| {
        if command & 1 == 0 {
            return false;
        }
        let nearby = commands.iter().fold(0_u8, |seen, (line, command)| {
            if fight.near(line, 425, 225) {
                seen | command
            } else {
                seen
            }
        });
        nearby.count_ones() >= if unknown_genre { 4 } else { 3 }
    })
}

fn racing_hud(lines: &[HudLine]) -> bool {
    lines.iter().any(|counter| {
        // Some racing games pair a lap fraction with a stopwatch and a flag icon.
        // Read unlabeled counters only in a racing HUD and beside that stopwatch.
        if counter.center_y() > 390
            || (320..=680).contains(&counter.center_x())
            || !equal_lap_count(&counter.text, 12)
        {
            return false;
        }
        lines.iter().any(|clock| {
            clock.race_clock
                && clock.near(counter, 110, 135)
                && (clock.center_y() - counter.center_y()).abs() >= 20
        })
    })
}

fn is_race_clock(text: &str) -> bool {
    let Some((minutes, remainder)) = text.trim().split_once(':') else {
        return false;
    };
    let Some((seconds, fraction)) = remainder.split_once('.') else {
        return false;
    };
    fn digits(text: &str, from: usize, to: usize) -> bool {
        (from..=to).contains(&text.len()) && text.bytes().all(|byte| byte.is_ascii_digit())
    }
    digits(minutes, 1, 2)
        && digits(seconds, 2, 2)
        && seconds.as_bytes()[0] <= b'5'
        && digits(fraction, 1, 3)
}

fn read_line(genre: GameGenre, line: &HudLine) -> Option<(u8, Situation)> {
    if line.in_chat() {
        return None;
    }
    let phrase = line.text.as_str();
    if genre == GameGenre::Shooter
        && let Some(reading) = shooter_round(line)
    {
        return Some(reading);
    }
    if line.banner() {
        if genre == GameGenre::Fighting && (260..=740).contains(&line.center_x()) {
            // A knockout may be either fighter's. Only player-relative results
            // carry enough information for a victory or recovery soundtrack.
            match phrase {
                "you win" => return Some((7, Situation::Victory)),
                "you lose" => return Some((7, Situation::Defeat)),
                _ => {}
            }
        }
        if matches!(
            phrase,
            "victory" | "victory royale" | "battle won" | "stage clear" | "stage cleared"
        ) || (matches!(
            genre,
            GameGenre::Shooter | GameGenre::Moba | GameGenre::Sports | GameGenre::Auto
        ) && matches!(
            phrase,
            "round won" | "match won" | "round victory" | "match victory"
        )) || (genre == GameGenre::Racing && matches!(phrase, "race won" | "you won the race"))
        {
            return Some((7, Situation::Victory));
        }
        if matches!(phrase, "defeat" | "game over" | "mission failed")
            || (matches!(
                genre,
                GameGenre::Shooter | GameGenre::Moba | GameGenre::Sports | GameGenre::Auto
            ) && matches!(
                phrase,
                "round lost" | "match lost" | "round defeat" | "match defeat"
            ))
        {
            return Some((7, Situation::Defeat));
        }
        if matches!(
            phrase,
            "you died" | "you were eliminated" | "you have been slain" | "you are dead"
        ) {
            return Some((7, Situation::Death));
        }
        if genre == GameGenre::Racing
            && matches!(
                phrase,
                "race over" | "race finished" | "race complete" | "race results"
            )
        {
            return Some((7, Situation::Results));
        }
    }
    if objective_warning(phrase) {
        return Some((6, Situation::ObjectiveDefense));
    }
    if matches!(
        phrase,
        "low health" | "critical health" | "health critical" | "health is critical"
    ) || (line.banner()
        && matches!(
            phrase,
            "health low" | "your health is low" | "you are bleeding out"
        ))
    {
        return Some((5, Situation::LowHealth));
    }
    if line.centered()
        && matches!(
            phrase,
            "boss fight" | "boss battle" | "boss encounter" | "boss health"
        )
    {
        return Some((4, Situation::Boss));
    }
    if (genre == GameGenre::Racing && is_final_lap(phrase))
        || (genre == GameGenre::Auto && line.banner() && matches!(phrase, "final lap" | "last lap"))
    {
        return Some((4, Situation::RacePressure));
    }
    if line.centered() && matches!(phrase, "battle start" | "battle begins" | "combat engaged")
        || genre == GameGenre::TurnBased
            && line.lower()
            && phrase.starts_with("a wild ")
            && phrase.ends_with(" appeared")
    {
        return Some((3, Situation::Combat));
    }
    None
}

fn shooter_round(line: &HudLine) -> Option<(u8, Situation)> {
    let phrase = line.text.as_str();
    // A player-relative match result carries an outcome. A team name in a round
    // banner identifies only which side won, since spectators can see it too.
    if line.banner() && (280..=720).contains(&line.center_x()) {
        match phrase {
            "your team won" => return Some((7, Situation::Victory)),
            "your team lost" => return Some((7, Situation::Defeat)),
            "your team tied" => return Some((6, Situation::Results)),
            _ => {}
        }
    }
    if !line.shooter_round_hud() {
        return None;
    }
    if matches!(
        phrase,
        "terrorists win" | "counter terrorists win" | "counterterrorists win" | "round draw"
    ) {
        return Some((6, Situation::Traversal));
    }
    if matches!(
        phrase,
        "buy phase"
            | "buy time remaining"
            | "buy time left"
            | "warmup"
            | "warmup ending"
            | "match starting"
            | "match restarting"
    ) || [
        "buy time remaining ",
        "buy time left ",
        "warmup ending ",
        "warmup ",
        "match starting in ",
        "match restarting in ",
    ]
    .into_iter()
    .any(|prefix| phrase.strip_prefix(prefix).is_some_and(is_round_countdown))
    {
        return Some((4, Situation::Preparation));
    }
    None
}

fn is_round_countdown(text: &str) -> bool {
    let mut parts = text.split_ascii_whitespace();
    let Some(first) = parts.next() else {
        return false;
    };
    if !(1..=2).contains(&first.len()) || !first.bytes().all(|byte| byte.is_ascii_digit()) {
        return false;
    }
    let Some(seconds) = parts.next() else {
        return true;
    };
    // Normalization replaces the colon in an M:SS or MM:SS timer with a space.
    parts.next().is_none()
        && seconds.len() == 2
        && seconds.bytes().all(|byte| byte.is_ascii_digit())
        && seconds.as_bytes()[0] <= b'5'
}

fn objective_warning(phrase: &str) -> bool {
    let Some(subject) = phrase
        .strip_suffix(" under attack")
        .or_else(|| phrase.strip_suffix(" being attacked"))
    else {
        return false;
    };
    let subject = subject
        .strip_suffix(" is")
        .or_else(|| subject.strip_suffix(" are"))
        .unwrap_or(subject);
    let subject = ["your ", "our ", "the "]
        .into_iter()
        .find_map(|prefix| subject.strip_prefix(prefix))
        .unwrap_or(subject);
    let mut words = subject.split_whitespace();
    let Some(first) = words.next() else {
        return false;
    };
    fn target(name: &str) -> bool {
        matches!(
            name,
            "tower"
                | "turret"
                | "base"
                | "objective"
                | "point"
                | "nexus"
                | "inhibitor"
                | "towers"
                | "turrets"
                | "objectives"
                | "inhibitors"
        )
    }
    match words.next() {
        None => target(first),
        Some(second) => {
            matches!(
                first,
                "inner" | "outer" | "top" | "mid" | "bottom" | "allied"
            ) && target(second)
                && words.next().is_none()
        }
    }
}

fn is_final_lap(phrase: &str) -> bool {
    if matches!(phrase, "final lap" | "last lap") {
        return true;
    }
    // Keep the Lap label so unrelated rounds, scores, and fractions cannot match.
    let Some(count) = phrase
        .strip_prefix("lap ")
        .or_else(|| phrase.strip_suffix(" lap"))
    else {
        return false;
    };
    equal_lap_count(count, 99)
}

fn equal_lap_count(count: &str, maximum: u8) -> bool {
    let Some((lap, total)) = count.split_once('/').or_else(|| count.split_once(" of ")) else {
        return false;
    };
    let (Ok(lap), Ok(total)) = (lap.trim().parse::<u8>(), total.trim().parse::<u8>()) else {
        return false;
    };
    lap == total && (2..=maximum).contains(&total)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{env, time::Instant};

    fn lines(input: &[&str]) -> impl Iterator<Item = HudLine> {
        input.iter().map(|text| hud(text, [300, 600, 700, 650]))
    }

    fn hud(text: &str, bounds: [i32; 4]) -> HudLine {
        HudLine::new(text, bounds).unwrap()
    }

    #[test]
    fn sidebar_details_need_a_complete_menu_and_cannot_establish_gameplay() {
        let controls = || {
            vec![
                hud("Truck configurator", [40, 30, 190, 50]),
                hud("Total to pay", [10, 890, 100, 915]),
                hud("Confirm order", [60, 940, 200, 965]),
            ]
        };
        assert_eq!(
            classify_region(GameGenre::Simulation, controls(), sidebar::VIEWPORT),
            HudText::Scene(Situation::Menu)
        );
        assert_eq!(
            classify_region(GameGenre::Shooter, controls(), sidebar::VIEWPORT),
            HudText::Unknown
        );
        assert_eq!(
            classify_region(
                GameGenre::Simulation,
                controls().into_iter().skip(1).collect(),
                sidebar::VIEWPORT
            ),
            HudText::Unknown
        );
        for text in ["Victory", "Boss", "Low health", "Searching"] {
            assert_eq!(
                classify_region(
                    GameGenre::Simulation,
                    vec![hud(text, [20, 100, 230, 160])],
                    sidebar::VIEWPORT
                ),
                HudText::Unknown
            );
        }
    }

    #[test]
    fn explicit_outcome_precedes_a_generic_results_heading() {
        for (label, expected) in [
            ("Victory", Situation::Victory),
            ("Defeat", Situation::Defeat),
        ] {
            assert_eq!(
                classify(
                    GameGenre::Shooter,
                    [
                        hud("Match results", [350, 100, 650, 150]),
                        hud(label, [300, 200, 700, 300]),
                        hud("Final score", [400, 500, 600, 540]),
                        hud("Play again", [420, 700, 580, 740]),
                    ]
                ),
                HudText::Scene(expected),
            );
        }
    }

    #[test]
    fn localized_publisher_labels_keep_genre_position_and_conflict_gates() {
        #[derive(serde::Deserialize)]
        struct LocalizedLabels {
            locale: String,
            final_lap: String,
            race_won: String,
            victory: String,
            defeat: String,
            restart: String,
            exit: String,
            resume: String,
            settings_title: String,
            graphics: String,
            audio: String,
            controls: String,
        }
        #[derive(serde::Deserialize)]
        struct Fixture {
            locales: Vec<LocalizedLabels>,
        }
        let fixture: Fixture =
            serde_json::from_str(include_str!("../tests/gameplay/localized-labels.json")).unwrap();
        assert_eq!(fixture.locales.len(), 6);
        for label in fixture.locales {
            for (text, genre, expected) in [
                (&label.final_lap, GameGenre::Racing, Situation::RacePressure),
                (&label.race_won, GameGenre::Racing, Situation::Victory),
                (&label.victory, GameGenre::TurnBased, Situation::Victory),
                (&label.defeat, GameGenre::TurnBased, Situation::Defeat),
            ] {
                assert_eq!(
                    classify(genre, [hud(text, [300, 300, 700, 355])]),
                    HudText::Scene(expected),
                    "{}: {text}",
                    label.locale
                );
                assert_eq!(
                    classify(genre, [hud(text, [10, 800, 220, 825])]),
                    HudText::Unknown,
                    "chat must not become a localized cue: {text}"
                );
            }
            assert_eq!(
                classify(GameGenre::Shooter, lines(&[&label.final_lap])),
                HudText::Unknown,
                "a localized lap label must keep its racing genre gate"
            );
            assert_eq!(
                classify(
                    GameGenre::TurnBased,
                    lines(&[&label.victory, &label.defeat])
                ),
                HudText::Unknown,
                "conflicting localized outcomes must abstain"
            );
            assert_eq!(
                classify(
                    GameGenre::Racing,
                    [
                        hud(&label.restart, [300, 350, 700, 400]),
                        hud(&label.exit, [300, 440, 700, 490]),
                        hud(&label.resume, [300, 530, 700, 580]),
                    ]
                ),
                HudText::Scene(Situation::Menu),
                "{} pause controls",
                label.locale
            );
            assert_eq!(
                classify(GameGenre::Racing, lines(&[&label.restart])),
                HudText::Unknown,
                "one race command must not suppress gameplay"
            );
            assert_eq!(
                classify(
                    GameGenre::Racing,
                    [
                        hud(&label.settings_title, [300, 2, 700, 88]),
                        hud(&label.graphics, [90, 263, 165, 302]),
                        hud(&label.audio, [98, 388, 151, 422]),
                        hud(&label.controls, [89, 780, 164, 808]),
                    ]
                ),
                HudText::Scene(Situation::Menu),
                "{} settings sidebar",
                label.locale
            );
        }
    }

    #[test]
    fn settings_sidebar_requires_title_distinct_controls_and_alignment() {
        let categories = || {
            [
                hud("Graphics", [89, 263, 165, 302]),
                hud("Audio", [98, 388, 151, 422]),
                hud("Controls", [89, 780, 164, 808]),
            ]
        };
        for title in ["SuperTuxKart Options", "Options", "Game Settings"] {
            let lines = std::iter::once(hud(title, [300, 2, 700, 88])).chain(categories());
            assert_eq!(
                classify(GameGenre::Auto, lines),
                HudText::Scene(Situation::Menu)
            );
        }
        assert_eq!(classify(GameGenre::Auto, categories()), HudText::Unknown);
        for (title, bounds) in [
            ("The graphics options are improving", [300, 2, 700, 88]),
            ("Settings", [300, 600, 700, 650]),
        ] {
            let lines = std::iter::once(hud(title, bounds)).chain(categories());
            assert_eq!(classify(GameGenre::Auto, lines), HudText::Unknown);
        }
        assert_eq!(
            classify(
                GameGenre::Auto,
                [
                    hud("Options", [300, 2, 700, 88]),
                    hud("Graphics", [89, 263, 165, 302]),
                    hud("Graphics", [89, 388, 165, 422]),
                    hud("Graphics", [89, 780, 165, 808]),
                ]
            ),
            HudText::Unknown
        );
        assert_eq!(
            classify(
                GameGenre::Auto,
                [
                    hud("Options", [300, 2, 700, 88]),
                    hud("Graphics", [20, 263, 80, 302]),
                    hud("Audio", [300, 388, 360, 422]),
                    hud("Controls", [600, 780, 680, 808]),
                ]
            ),
            HudText::Unknown
        );
    }

    #[test]
    fn sidebar_correction_needs_three_exact_categories_and_does_not_apply_to_events() {
        let frame = |control: &str| {
            [
                hud("Super TuxKart Options", [299, 0, 697, 92]),
                hud("graphics", [85, 259, 164, 296]),
                hud("interface", [85, 541, 166, 578]),
                hud("players", [88, 643, 158, 694]),
                hud("language", [80, 902, 169, 953]),
                hud(control, [85, 773, 164, 810]),
            ]
        };
        assert_eq!(
            classify(GameGenre::Racing, frame("cnntrols")),
            HudText::Scene(Situation::Menu)
        );
        assert_eq!(
            classify(GameGenre::Racing, frame("contrals")),
            HudText::Scene(Situation::Menu)
        );
        assert_eq!(
            classify(GameGenre::Racing, frame("cnntrals")),
            HudText::Unknown
        );
        assert_eq!(
            classify(
                GameGenre::Auto,
                [
                    hud("Options", [300, 0, 700, 92]),
                    hud("graphics", [85, 259, 164, 296]),
                    hud("language", [80, 902, 169, 953]),
                    hud("cnntrols", [85, 773, 164, 810]),
                ]
            ),
            HudText::Unknown
        );
        assert_eq!(
            classify(GameGenre::Auto, lines(&["Vctory"])),
            HudText::Unknown
        );
    }

    #[test]
    fn localized_labels_join_only_close_words_and_preserve_other_scripts() {
        assert_eq!(normalized_label("¡ÚLTIMA VUELTA!"), "final lap");
        assert_eq!(normalized_label("U\u{301}ltima vuelta"), "final lap");
        assert_eq!(normalized_label("勝利victory"), "勝利victory");
        assert_eq!(normalized_label("勝利 victory"), "勝利 victory");
        for label in [
            "Victory Gardens",
            "Victoria is under attack",
            "勝利 victory",
        ] {
            assert_eq!(classify(GameGenre::Auto, lines(&[label])), HudText::Unknown);
        }
        assert_eq!(
            classify(
                GameGenre::Racing,
                [
                    hud("Última", [300, 300, 440, 350]),
                    hud("vuelta", [450, 300, 590, 350]),
                ]
            ),
            HudText::Scene(Situation::RacePressure)
        );
        assert_eq!(
            classify(
                GameGenre::Racing,
                [
                    hud("Última", [300, 300, 440, 350]),
                    hud("vuelta", [700, 500, 900, 550]),
                ]
            ),
            HudText::Unknown
        );
    }

    #[test]
    fn classifies_visible_event_messages_and_prefers_outcomes() {
        assert_eq!(
            classify(GameGenre::ActionRpg, lines(&["BOSS FIGHT"])),
            HudText::Scene(Situation::Boss)
        );
        assert_eq!(
            classify(GameGenre::Moba, lines(&["Your turret is under attack!"])),
            HudText::Scene(Situation::ObjectiveDefense)
        );
        assert_eq!(
            classify(
                GameGenre::Shooter,
                lines(&["Low health!", "VICTORY ROYALE"])
            ),
            HudText::Scene(Situation::Victory)
        );
    }

    #[test]
    fn accounts_for_racing_and_turn_based_ui() {
        assert_eq!(
            classify(GameGenre::Racing, lines(&["Lap 3/3"])),
            HudText::Scene(Situation::RacePressure)
        );
        assert_eq!(
            classify(GameGenre::Racing, lines(&["LAP 4 / 4"])),
            HudText::Scene(Situation::RacePressure)
        );
        assert_eq!(
            classify(GameGenre::TurnBased, lines(&["Fight", "Pokémon", "Run"])),
            HudText::Scene(Situation::Combat)
        );
        assert_eq!(
            classify(GameGenre::TurnBased, lines(&["A wild bird appeared!"])),
            HudText::Scene(Situation::Combat)
        );
        assert_eq!(
            classify(GameGenre::Shooter, lines(&["Lap 3/3"])),
            HudText::Unknown
        );
    }

    #[test]
    fn ignores_ordinary_menu_text_and_partial_phrases() {
        for input in [
            &["Victory Road"][..],
            &["Fight the boss", "Return to town"],
            &["Final lap settings", "Lap 2/3"],
            &["Battle Tower", "Watch replay"],
            &["Low health warning settings"],
            &["Music 3/3"],
        ] {
            assert_eq!(classify(GameGenre::Racing, lines(input)), HudText::Unknown);
        }
    }

    #[test]
    fn shooter_round_banners_set_neutral_music() {
        let space = [342, 130, 670, 164];
        for (phrase, phase) in [
            ("BUY PHASE", Situation::Preparation),
            ("Buy Time Remaining 00:23", Situation::Preparation),
            ("Warmup Ending 0:09", Situation::Preparation),
            ("Match starting in 5...", Situation::Preparation),
            ("Counter-Terrorists Win", Situation::Traversal),
            ("TERRORISTS WIN", Situation::Traversal),
            ("Round Draw", Situation::Traversal),
        ] {
            assert_eq!(
                classify(GameGenre::Shooter, [hud(phrase, space)]),
                HudText::Scene(phase),
                "{phrase}"
            );
        }
        let split_buy_phase = [
            hud("BUY", [397, 149, 464, 182]),
            hud("PHASE", [480, 150, 595, 184]),
        ];
        assert_eq!(
            classify(GameGenre::Shooter, split_buy_phase),
            HudText::Scene(Situation::Preparation)
        );
        for (phrase, situation) in [
            ("Your team won", Situation::Victory),
            ("Your team lost", Situation::Defeat),
            ("Your team tied", Situation::Results),
        ] {
            let result = [
                hud("Counter-Terrorists Win", space),
                hud(phrase, [346, 350, 644, 402]),
            ];
            assert_eq!(
                classify(GameGenre::Shooter, result),
                HudText::Scene(situation)
            );
        }
    }

    #[test]
    fn shooter_round_banners_abstain_outside_the_gameplay_hud() {
        let space = [342, 130, 670, 164];
        for (genre, text, bounds) in [
            (GameGenre::Auto, "BUY PHASE", space),
            (GameGenre::Racing, "Counter-Terrorists Win", space),
            (
                GameGenre::Shooter,
                "Counter-Terrorists Win",
                [770, 125, 972, 158],
            ),
            (GameGenre::Shooter, "Buy Phase", [26, 708, 206, 744]),
            (GameGenre::Shooter, "Warmup", [420, 488, 610, 527]),
            (GameGenre::Shooter, "Round Draw", [422, 272, 590, 290]),
            (GameGenre::Shooter, "BUY PHASE SETTINGS", space),
            (GameGenre::Shooter, "Buy Time Remaining 00:72", space),
            (GameGenre::Shooter, "Warmup Ending 0:12 7", space),
            (GameGenre::Shooter, "Match starting in a moment", space),
        ] {
            assert_eq!(
                classify(genre, [hud(text, bounds)]),
                HudText::Unknown,
                "{text}"
            );
        }
        let unrelated = [
            hud("BUY", [365, 147, 429, 178]),
            hud("PHASE", [560, 149, 640, 180]),
        ];
        assert_eq!(classify(GameGenre::Shooter, unrelated), HudText::Unknown);
        let paused = [
            hud("MATCH PAUSED", space),
            hud("LOW HEALTH", [780, 62, 968, 105]),
        ];
        assert_eq!(
            classify(GameGenre::Shooter, paused),
            HudText::Scene(Situation::LowHealth)
        );
    }

    #[test]
    fn fighting_result_requires_an_explicit_player_relative_banner() {
        for (text, expected) in [
            ("YOU WIN!", HudText::Scene(Situation::Victory)),
            ("YOU LOSE!", HudText::Scene(Situation::Defeat)),
            ("K.O.", HudText::Unknown),
            ("DOUBLE K.O.", HudText::Unknown),
            ("PERFECT", HudText::Unknown),
            ("YOU WIN 2 REWARDS", HudText::Unknown),
        ] {
            assert_eq!(
                classify(GameGenre::Fighting, lines(&[text])),
                expected,
                "{text}"
            );
        }
        let small_label = [hud("YOU WIN", [384, 424, 595, 449])];
        assert_eq!(classify(GameGenre::Fighting, small_label), HudText::Unknown);
        assert_eq!(
            classify(GameGenre::Auto, lines(&["You Win"])),
            HudText::Unknown
        );
    }

    #[test]
    fn interprets_clustered_banners_with_unknown_executables() {
        let aligned = [
            hud("FINAL", [480, 160, 600, 208]),
            hud("LAP", [502, 222, 580, 270]),
        ];
        let far_apart = [
            hud("FINAL", [480, 160, 600, 208]),
            hud("LAP", [700, 222, 780, 270]),
        ];
        let far_below = [
            hud("FINAL", [480, 160, 600, 208]),
            hud("LAP", [502, 450, 580, 490]),
        ];
        assert_eq!(
            classify(GameGenre::Auto, aligned),
            HudText::Scene(Situation::RacePressure)
        );
        assert_eq!(classify(GameGenre::Auto, far_apart), HudText::Unknown);
        assert_eq!(classify(GameGenre::Auto, far_below), HudText::Unknown);
        assert_eq!(
            classify(GameGenre::Racing, [hud("3 / 3 LAP", [40, 70, 180, 95])]),
            HudText::Scene(Situation::RacePressure)
        );
        let split_counter = [
            hud("LAP", [40, 70, 85, 92]),
            hud("3 / 3", [98, 70, 168, 92]),
        ];
        assert_eq!(
            classify(GameGenre::Racing, split_counter),
            HudText::Scene(Situation::RacePressure)
        );
    }

    #[test]
    fn unlabeled_lap_needs_a_racing_hud_and_a_nearby_stopwatch() {
        let hud_lines =
            |counter, clock, clock_pos| [hud(counter, [876, 160, 950, 191]), hud(clock, clock_pos)];
        let clock_above = [829, 93, 951, 134];
        assert_eq!(
            classify(
                GameGenre::Racing,
                hud_lines("2/2", "00:32.750", clock_above)
            ),
            HudText::Scene(Situation::RacePressure)
        );
        for (genre, count, clock, position) in [
            (GameGenre::Auto, "2/2", "00:32.750", clock_above),
            (GameGenre::Racing, "1/2", "00:32.750", clock_above),
            (GameGenre::Racing, "2/2", "00:32", clock_above),
            (GameGenre::Racing, "2/2", "00:76.750", clock_above),
            (GameGenre::Racing, "2/2", "00:32.750", [30, 93, 170, 134]),
        ] {
            assert_eq!(
                classify(genre, hud_lines(count, clock, position)),
                HudText::Unknown
            );
        }
    }

    #[test]
    fn navigation_and_loading_text_override_incidental_game_labels() {
        let loading = [
            hud("BOSS HEALTH", [420, 32, 580, 62]),
            hud("Loading 68%", [760, 876, 960, 918]),
        ];
        let pause = [
            hud("PAUSE", [340, 180, 510, 225]),
            hud("RESUME GAME", [370, 290, 550, 324]),
            hud("RETURN TO MAIN MENU", [370, 352, 635, 400]),
            hud("LOW HEALTH", [780, 62, 968, 105]),
        ];
        let history = [
            hud("MATCH HISTORY", [80, 180, 330, 228]),
            hud("VICTORY", [400, 335, 700, 375]),
        ];
        let live_result = [
            hud("ROUND WON", [400, 221, 680, 280]),
            hud("RETURN TO MAIN MENU", [660, 800, 940, 822]),
        ];
        assert_eq!(
            classify(GameGenre::Auto, loading),
            HudText::Scene(Situation::Loading)
        );
        assert_eq!(
            classify(GameGenre::Shooter, pause),
            HudText::Scene(Situation::Menu)
        );
        assert_eq!(
            classify(GameGenre::Moba, history),
            HudText::Scene(Situation::Menu)
        );
        assert_eq!(
            classify(GameGenre::Shooter, live_result),
            HudText::Scene(Situation::Victory)
        );
        assert_eq!(
            classify(GameGenre::Auto, lines(&["Game paused", "Loading match"])),
            HudText::Scene(Situation::Loading)
        );
    }

    #[test]
    fn pause_status_needs_distinct_navigation_controls() {
        for title in [
            "Pause",
            "Paused",
            "Game paused",
            "Match paused",
            "Pause menu",
        ] {
            for genre in [GameGenre::Auto, GameGenre::Shooter] {
                assert_eq!(
                    classify(genre, [hud(title, [340, 180, 660, 230])]),
                    HudText::Unknown,
                    "a bare {title} status is not a menu"
                );
                for control in ["Continue", "Resume game"] {
                    assert_eq!(
                        classify(
                            genre,
                            [
                                hud(title, [340, 180, 660, 230]),
                                hud(control, [370, 290, 630, 330]),
                            ]
                        ),
                        HudText::Unknown,
                        "one {control} prompt does not establish menu navigation"
                    );
                }
                assert_eq!(
                    classify(
                        genre,
                        [
                            hud(title, [340, 180, 660, 230]),
                            hud("Resume", [370, 290, 630, 330]),
                            hud("Resume game", [370, 350, 630, 390]),
                        ]
                    ),
                    HudText::Unknown,
                    "repeated wording must not count as two separate controls"
                );
            }
        }
    }

    #[test]
    fn confirmed_pause_controls_keep_menu_and_loading_precedence() {
        for title in [
            "Pause",
            "Paused",
            "Game paused",
            "Match paused",
            "Pause menu",
        ] {
            for genre in [GameGenre::Auto, GameGenre::Shooter] {
                let controls = || {
                    [
                        hud(title, [340, 180, 660, 230]),
                        hud("Resume game", [370, 290, 630, 330]),
                        hud("Return to main menu", [370, 350, 670, 390]),
                        hud("Low health", [780, 62, 968, 105]),
                    ]
                };
                assert_eq!(
                    classify(genre, controls()),
                    HudText::Scene(Situation::Menu),
                    "confirmed {title} controls take precedence over the old HUD"
                );
                assert_eq!(
                    classify(
                        genre,
                        controls()
                            .into_iter()
                            .chain([hud("Loading match", [300, 600, 700, 650],)])
                    ),
                    HudText::Inactive,
                    "two confirmed interruptions must keep their conflict guard"
                );
            }
        }
    }

    #[test]
    fn paused_event_narration_is_not_a_navigation_menu() {
        assert_eq!(
            classify(
                GameGenre::Strategy,
                [
                    hud("Paused", [431, 736, 568, 794]),
                    hud("Continue", [350, 415, 470, 445]),
                    hud("Weapons", [276, 919, 362, 958]),
                    hud("Autofire", [495, 925, 590, 961]),
                    hud("A new message arrives at your ship", [154, 252, 593, 294]),
                ]
            ),
            HudText::Unknown
        );
    }

    #[test]
    fn recognizes_race_pause_controls_when_the_title_is_unreadable() {
        let menu_line = "Race RestartRace GiveUpRace Options Helo Exit Race";
        assert_eq!(
            classify(
                GameGenre::Racing,
                [
                    hud("Pansed", [450, 245, 550, 300]),
                    hud(menu_line, [198, 694, 852, 731]),
                ]
            ),
            HudText::Scene(Situation::Menu)
        );
        assert_eq!(
            classify(GameGenre::Shooter, [hud(menu_line, [198, 694, 852, 731])]),
            HudText::Unknown
        );
        assert_eq!(
            classify(
                GameGenre::Racing,
                [
                    hud("Race results", [360, 200, 640, 270]),
                    hud("Restart Race Exit Race", [198, 694, 852, 731]),
                ]
            ),
            HudText::Scene(Situation::Results)
        );
        assert_eq!(
            classify(
                GameGenre::Racing,
                [
                    hud("Back to race", [100, 260, 290, 305]),
                    hud("Restart Race", [690, 400, 900, 435]),
                    hud("Exit Race", [460, 810, 620, 845]),
                ]
            ),
            HudText::Unknown
        );
    }

    #[test]
    fn layout_prevents_independent_hud_labels_from_becoming_battle_commands() {
        let battle = [
            hud("Fight", [520, 680, 640, 725]),
            hud("Items", [695, 690, 820, 739]),
            hud("Party", [518, 810, 646, 854]),
            hud("Escape", [702, 829, 829, 874]),
        ];
        let unrelated = [
            hud("Fight", [30, 600, 120, 634]),
            hud("Items", [750, 600, 830, 634]),
            hud("Party", [390, 900, 481, 929]),
        ];
        assert_eq!(
            classify(GameGenre::Auto, battle),
            HudText::Scene(Situation::Combat)
        );
        assert_eq!(classify(GameGenre::TurnBased, unrelated), HudText::Unknown);
        assert_eq!(
            classify(
                GameGenre::TurnBased,
                lines(&["Join the fight", "Bag", "Party", "Flee"])
            ),
            HudText::Unknown
        );
    }

    #[test]
    fn ignores_chat_history_tiny_outcome_labels_and_conflicting_outcomes() {
        let chat = [hud("Your base is under attack", [20, 700, 360, 721])];
        let small_label = [hud("VICTORY", [410, 210, 560, 233])];
        assert_eq!(classify(GameGenre::Moba, chat), HudText::Unknown);
        assert_eq!(classify(GameGenre::Moba, small_label), HudText::Unknown);
        assert_eq!(
            classify(
                GameGenre::Shooter,
                lines(&["ROUND WON", "ROUND LOST", "ROUND WON"])
            ),
            HudText::Unknown
        );
        assert_eq!(
            classify(GameGenre::Auto, lines(&["The word tower is under attack"])),
            HudText::Unknown
        );
        assert_eq!(
            classify(
                GameGenre::Auto,
                [hud(
                    "Our outer turret is being attacked",
                    [663, 150, 960, 175]
                )]
            ),
            HudText::Scene(Situation::ObjectiveDefense)
        );
    }

    #[test]
    #[ignore = "requires the release OCR models"]
    fn bundled_models_read_final_lap() {
        let path = std::path::PathBuf::from(env::var_os("BARDWIDTH_TEST_VISION_DIR").unwrap());
        let start = Instant::now();
        let engine = load_engine(&path).expect("both OCR models should load");
        let model_load = start.elapsed();
        let recognition_started = Instant::now();
        for (width, height, left, top) in [
            (384, 216, 111, 51),
            (320, 240, 22, 25),
            (480, 176, 304, 126),
        ] {
            let frame = final_lap_frame(width, height, left, top);
            assert_eq!(
                read_situation(&engine, GameGenre::Racing, &frame),
                HudText::Scene(Situation::RacePressure),
                "{width}×{height} with banner at ({left}, {top})"
            );
        }
        eprintln!(
            "OCR models loaded in {:?}. Average HUD inference was {:?}.",
            model_load,
            recognition_started.elapsed() / 3
        );
    }

    pub(super) fn final_lap_frame(width: u32, height: u32, left: u32, top: u32) -> RgbImage {
        const A: [u8; 7] = [14, 17, 17, 31, 17, 17, 17];
        const F: [u8; 7] = [31, 16, 16, 30, 16, 16, 16];
        const I: [u8; 7] = [31, 4, 4, 4, 4, 4, 31];
        const L: [u8; 7] = [16, 16, 16, 16, 16, 16, 31];
        const N: [u8; 7] = [17, 25, 21, 19, 17, 17, 17];
        const P: [u8; 7] = [30, 17, 17, 30, 16, 16, 16];
        const WORDS: [[u8; 7]; 9] = [F, I, N, A, L, [0; 7], L, A, P];
        let mut frame = RgbImage::from_fn(width, height, |x, y| {
            if (left.saturating_sub(12)..=left + 170).contains(&x)
                && (top.saturating_sub(12)..=top + 35).contains(&y)
            {
                image::Rgb([54, 88, 126])
            } else {
                image::Rgb([23, 28, 42])
            }
        });
        for (index, glyph) in WORDS.iter().enumerate() {
            for (row, pattern) in glyph.iter().enumerate() {
                for column in 0..5 {
                    if pattern & (1 << (4 - column)) == 0 {
                        continue;
                    }
                    let x0 = left + (index as u32 * 6 + column) * 3;
                    let y0 = top + row as u32 * 3;
                    for x in x0..x0 + 3 {
                        for y in y0..y0 + 3 {
                            frame.put_pixel(x, y, image::Rgb([255, 255, 255]));
                        }
                    }
                }
            }
        }
        frame
    }
}
