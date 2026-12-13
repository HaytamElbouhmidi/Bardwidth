//! Bardwidth 0.14.0 | Offline recognition for game HUD messages and menus.

use crate::{
    auto_cues,
    profile::{GameGenre, Situation},
};
use image::RgbImage;
use ocrs::{ImageSource, OcrEngine, OcrEngineParams, TextItem};
use rten::Model;
use std::{
    env, fs,
    path::Path,
    sync::mpsc::{self, Receiver, SyncSender, TryRecvError},
    thread,
    time::{Duration, Instant},
};

const MIN_INTERVAL: Duration = Duration::from_millis(1500);
const MAX_INTERVAL: Duration = Duration::from_secs(8);
const MAX_RESULT_AGE: Duration = Duration::from_secs(4);
const MAX_INTERRUPTION_AGE: Duration = Duration::from_millis(2500);
const MAX_PIXELS: u64 = 640 * 360;
const DETECTOR: (&str, u64) = ("text-detection.onnx", 2_499_479);
const RECOGNIZER: (&str, u64) = ("text-recognition.onnx", 9_713_177);

#[cfg(all(test, any(windows, target_os = "linux")))]
#[path = "../tests/gameplay/evaluator.rs"]
mod gameplay_evaluation;

struct Job {
    epoch: u64,
    captured: Instant,
    genre: GameGenre,
    frame: RgbImage,
}

/// OCR can identify an active scene, a visible interruption, or neither.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum HudText {
    Scene(Situation),
    Inactive,
    Unknown,
}

struct Reading {
    epoch: u64,
    captured: Instant,
    elapsed: Duration,
    text: HudText,
}

struct Worker {
    jobs: SyncSender<Job>,
    results: Receiver<Reading>,
}

/// Runs one queued reading at a time and keeps the playback thread independent.
#[derive(Default)]
pub struct Reader {
    worker: Option<Worker>,
    epoch: u64,
    last_submit: Option<Instant>,
    interval: Option<Duration>,
    pending: bool,
    unavailable: bool,
}

impl Reader {
    /// Read no frame from the game while OCR is busy, unavailable or cooling down.
    pub fn wants_sample(&self) -> bool {
        !self.unavailable
            && !self.pending
            && self
                .last_submit
                .is_none_or(|previous| previous.elapsed() >= self.interval.unwrap_or(MIN_INTERVAL))
    }

    pub fn submit(&mut self, genre: GameGenre, frame: RgbImage) {
        let pixels = u64::from(frame.width()) * u64::from(frame.height());
        let captured = Instant::now();
        if !self.wants_sample() || pixels == 0 || pixels > MAX_PIXELS {
            return;
        }
        if self.worker.is_none() {
            self.worker = Worker::start();
            self.unavailable = self.worker.is_none();
        }
        let Some(worker) = &self.worker else {
            return;
        };
        let submitted = worker.jobs.try_send(Job {
            epoch: self.epoch,
            captured,
            genre,
            frame,
        });
        if submitted.is_ok() {
            self.pending = true;
            self.last_submit = Some(captured);
        }
    }

    /// Return only a fresh reading from the current foreground game.
    pub fn take_result(&mut self) -> Option<HudText> {
        let worker = self.worker.as_ref()?;
        match worker.results.try_recv() {
            Ok(result) => {
                self.pending = false;
                // Scale back on slower CPUs without blocking the playback or capture threads.
                self.interval = Some(
                    result
                        .elapsed
                        .saturating_mul(8)
                        .clamp(MIN_INTERVAL, MAX_INTERVAL),
                );
                // A slow reading of a menu must not interrupt play that has already resumed.
                let max_age = if result.text == HudText::Inactive {
                    MAX_INTERRUPTION_AGE
                } else {
                    MAX_RESULT_AGE
                };
                (result.epoch == self.epoch && result.captured.elapsed() <= max_age)
                    .then_some(result.text)
            }
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => {
                self.worker = None;
                self.pending = false;
                self.unavailable = true;
                None
            }
        }
    }

    /// Ignore any outstanding reading from the previous window or game profile.
    pub fn reset(&mut self) {
        self.epoch = self.epoch.wrapping_add(1);
        self.last_submit = None;
    }
}

impl Worker {
    fn start() -> Option<Self> {
        let exe = env::current_exe().ok()?;
        let directory = exe.parent()?.join("vision");
        if !directory.is_dir() {
            return None;
        }
        let (jobs, incoming) = mpsc::sync_channel::<Job>(1);
        let (outgoing, results) = mpsc::sync_channel(1);
        thread::Builder::new()
            .name("bardwidth-hud-reader".into())
            .spawn(move || {
                #[cfg(windows)]
                unsafe {
                    use windows_sys::Win32::System::Threading::{
                        GetCurrentThread, SetThreadPriority, THREAD_MODE_BACKGROUND_BEGIN,
                    };
                    // The OCR worker can yield CPU and I/O to the foreground game.
                    SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN);
                }
                // On Windows the process environment can be changed safely.
                // RTen reads this before starting its inference thread pool.
                #[cfg(windows)]
                if env::var_os("RTEN_NUM_THREADS").is_none() {
                    // SAFETY: Windows serializes process environment access.
                    unsafe { env::set_var("RTEN_NUM_THREADS", "1") };
                }
                let Some(engine) = load_engine(&directory) else {
                    return;
                };
                while let Ok(job) = incoming.recv() {
                    let started = Instant::now();
                    let text = read_situation(&engine, job.genre, &job.frame);
                    if outgoing
                        .send(Reading {
                            epoch: job.epoch,
                            captured: job.captured,
                            elapsed: started.elapsed(),
                            text,
                        })
                        .is_err()
                    {
                        break;
                    }
                }
            })
            .ok()?;
        Some(Self { jobs, results })
    }
}

fn load_engine(directory: &Path) -> Option<OcrEngine> {
    fn model(directory: &Path, (name, bytes): (&str, u64)) -> Option<Model> {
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
        #[cfg(any(windows, target_os = "linux"))]
        {
            use sha2::{Digest, Sha256};
            // These are the unmodified ONNX assets distributed with Bardwidth.
            let expected = match name {
                "text-detection.onnx" => {
                    "a917b23dbd9524b465df7e922641b3ff2981623df4ded5a0234004ef2fee7cfe"
                }
                "text-recognition.onnx" => {
                    "86c145c2edb96c8caed5b1ebb8f44d706408922211451c309c625157dd6061c5"
                }
                _ => return None,
            };
            if format!("{:x}", Sha256::digest(&data)) != expected {
                return None;
            }
        }
        Model::load(data).ok()
    }

    OcrEngine::new(OcrEngineParams {
        detection_model: Some(model(directory, DETECTOR)?),
        recognition_model: Some(model(directory, RECOGNIZER)?),
        ..Default::default()
    })
    .ok()
}

fn read_situation(engine: &OcrEngine, genre: GameGenre, frame: &RgbImage) -> HudText {
    recognize_hud(engine, genre, frame).unwrap_or(HudText::Unknown)
}

fn recognize_hud(engine: &OcrEngine, genre: GameGenre, frame: &RgbImage) -> Option<HudText> {
    Some(classify(genre, recognize_hud_lines(engine, frame)?))
}

fn recognize_hud_lines(engine: &OcrEngine, frame: &RgbImage) -> Option<Vec<HudLine>> {
    let input = engine
        .prepare_input(ImageSource::from_bytes(frame.as_raw(), frame.dimensions()).ok()?)
        .ok()?;
    let words = engine.detect_words(&input).ok()?;
    // Keep the recognition pass bounded on text-heavy screens.
    if words.len() > 100 {
        return None;
    }
    let mut lines = engine.find_text_lines(&input, &words);
    if lines.len() > 36 {
        // Favor visible HUD banners over tiny labels in crowded frames.
        lines.sort_by_cached_key(|words| {
            let size = words.iter().map(|word| word.height() as i32).max();
            std::cmp::Reverse(size)
        });
        lines.truncate(36);
    }
    let recognized = engine.recognize_text(&input, &lines).ok()?;
    let (x, y, width, height) = auto_cues::viewport(frame);
    let (x, y, width, height) = (x as i32, y as i32, width as i32, height as i32);
    if width == 0 || height == 0 {
        return None;
    }
    let visible_lines = recognized.into_iter().flatten().filter_map(|line| {
        let bounds = line.bounding_rect();
        let left = bounds.left() - x;
        let top = bounds.top() - y;
        HudLine::new(
            &line.to_string(),
            [
                left * 1000 / width,
                top * 1000 / height,
                (left + bounds.width()) * 1000 / width,
                (top + bounds.height()) * 1000 / height,
            ],
        )
    });
    Some(visible_lines.collect())
}

/// OCR bounds in thousandths of the visible game viewport.
struct HudLine {
    text: String,
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
    line_height: i32,
    race_clock: bool,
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
        let text = normalized_label(text);
        (!text.is_empty()).then_some(Self {
            text,
            left,
            top,
            right,
            bottom,
            line_height: bottom - top,
            race_clock,
        })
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
        })
    }
}

fn classify(genre: GameGenre, lines: impl IntoIterator<Item = HudLine>) -> HudText {
    let lines: Vec<HudLine> = lines.into_iter().collect();
    if lines.iter().any(|line| inactive_banner(genre, line))
        || navigation_menu(&lines)
        || settings_menu(&lines)
        || (genre == GameGenre::Racing && racing_navigation_menu(&lines))
    {
        return HudText::Inactive;
    }

    let mut best = None;
    for line in &lines {
        let reading = read_line(genre, line);
        rank_reading(&mut best, reading);
        if reading.is_none() && split_prefix(&line.text) {
            for other in &lines {
                if let Some(joined) = line.joined(other) {
                    if inactive_banner(genre, &joined) {
                        return HudText::Inactive;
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
            && battle_menu(&lines, genre == GameGenre::Auto) =>
        {
            HudText::Scene(Situation::Combat)
        }
        None if genre == GameGenre::Racing && racing_hud(&lines) => {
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

fn inactive_banner(genre: GameGenre, line: &HudLine) -> bool {
    let phrase = line.text.as_str();
    if genre == GameGenre::Shooter && line.shooter_round_hud() && phrase == "match paused" {
        return true;
    }
    if line.banner()
        && matches!(
            phrase,
            "paused"
                | "game paused"
                | "pause menu"
                | "loading"
                | "now loading"
                | "loading game"
                | "loading level"
                | "loading match"
                | "loading next area"
                | "connecting to server"
                | "waiting for players"
                | "matchmaking in progress"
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

fn navigation_menu(lines: &[HudLine]) -> bool {
    lines.iter().any(|title| {
        let phrase = title.text.as_str();
        if !title.banner()
            || !matches!(
                phrase,
                "pause" | "main menu" | "settings" | "options" | "game menu" | "training menu"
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
                "you lose" => return Some((7, Situation::Recovery)),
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
        if matches!(
            phrase,
            "defeat" | "game over" | "you died" | "you were eliminated" | "you have been slain"
        ) || (matches!(
            genre,
            GameGenre::Shooter | GameGenre::Moba | GameGenre::Sports | GameGenre::Auto
        ) && matches!(
            phrase,
            "round lost" | "match lost" | "round defeat" | "match defeat"
        )) || (genre == GameGenre::Racing
            && matches!(
                phrase,
                "race over" | "race finished" | "race complete" | "race results"
            ))
        {
            return Some((7, Situation::Recovery));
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
            "your team lost" => return Some((7, Situation::Recovery)),
            "your team tied" => return Some((6, Situation::Traversal)),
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
        return Some((4, Situation::Traversal));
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

    fn lines(input: &[&str]) -> impl Iterator<Item = HudLine> {
        input.iter().map(|text| hud(text, [300, 600, 700, 650]))
    }

    fn hud(text: &str, bounds: [i32; 4]) -> HudLine {
        HudLine::new(text, bounds).unwrap()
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
                (&label.defeat, GameGenre::TurnBased, Situation::Recovery),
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
                HudText::Inactive,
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
                HudText::Inactive,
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
            assert_eq!(classify(GameGenre::Auto, lines), HudText::Inactive);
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
            HudText::Inactive
        );
        assert_eq!(
            classify(GameGenre::Racing, frame("contrals")),
            HudText::Inactive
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
        for phrase in [
            "BUY PHASE",
            "Buy Time Remaining 00:23",
            "Warmup Ending 0:09",
            "Match starting in 5...",
            "Counter-Terrorists Win",
            "TERRORISTS WIN",
            "Round Draw",
        ] {
            assert_eq!(
                classify(GameGenre::Shooter, [hud(phrase, space)]),
                HudText::Scene(Situation::Traversal),
                "{phrase}"
            );
        }
        let split_buy_phase = [
            hud("BUY", [397, 149, 464, 182]),
            hud("PHASE", [480, 150, 595, 184]),
        ];
        assert_eq!(
            classify(GameGenre::Shooter, split_buy_phase),
            HudText::Scene(Situation::Traversal)
        );
        for (phrase, situation) in [
            ("Your team won", Situation::Victory),
            ("Your team lost", Situation::Recovery),
            ("Your team tied", Situation::Traversal),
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
        assert_eq!(classify(GameGenre::Shooter, paused), HudText::Inactive);
    }

    #[test]
    fn fighting_result_requires_an_explicit_player_relative_banner() {
        for (text, expected) in [
            ("YOU WIN!", HudText::Scene(Situation::Victory)),
            ("YOU LOSE!", HudText::Scene(Situation::Recovery)),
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
        assert_eq!(classify(GameGenre::Auto, loading), HudText::Inactive);
        assert_eq!(classify(GameGenre::Shooter, pause), HudText::Inactive);
        assert_eq!(classify(GameGenre::Moba, history), HudText::Inactive);
        assert_eq!(
            classify(GameGenre::Shooter, live_result),
            HudText::Scene(Situation::Victory)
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
            HudText::Inactive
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
            HudText::Scene(Situation::Recovery)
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
    fn drops_recognition_when_the_game_changes_during_a_read() {
        let (jobs, _requests) = mpsc::sync_channel(1);
        let (reply, results) = mpsc::sync_channel(1);
        let mut reader = Reader {
            worker: Some(Worker { jobs, results }),
            pending: true,
            ..Default::default()
        };
        assert!(!reader.wants_sample());
        reader.reset();
        reply
            .send(Reading {
                epoch: 0,
                captured: Instant::now(),
                elapsed: Duration::from_millis(400),
                text: HudText::Scene(Situation::Boss),
            })
            .unwrap();
        assert_eq!(reader.take_result(), None);
        assert_eq!(reader.interval, Some(Duration::from_millis(3200)));
        assert!(reader.wants_sample());
        reply
            .send(Reading {
                epoch: reader.epoch,
                captured: Instant::now() - Duration::from_secs(3),
                elapsed: Duration::from_millis(300),
                text: HudText::Inactive,
            })
            .unwrap();
        assert_eq!(reader.take_result(), None);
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

    fn final_lap_frame(width: u32, height: u32, left: u32, top: u32) -> RgbImage {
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
