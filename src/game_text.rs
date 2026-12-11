//! Bardwidth 0.5.0 | Offline recognition for common English game HUD messages.

use crate::profile::{GameGenre, Situation};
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
const MAX_PIXELS: u64 = 640 * 360;
const DETECTOR: (&str, u64) = ("text-detection.onnx", 2_499_479);
const RECOGNIZER: (&str, u64) = ("text-recognition.onnx", 9_713_177);

struct Job {
    epoch: u64,
    captured: Instant,
    genre: GameGenre,
    frame: RgbImage,
}

struct Reading {
    epoch: u64,
    captured: Instant,
    elapsed: Duration,
    situation: Option<Situation>,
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

    /// A fresh reading may have found no recognized HUD message.
    pub fn take_result(&mut self) -> Option<Option<Situation>> {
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
                (result.epoch == self.epoch && result.captured.elapsed() <= MAX_RESULT_AGE)
                    .then_some(result.situation)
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
                    let situation = read_situation(&engine, job.genre, &job.frame);
                    if outgoing
                        .send(Reading {
                            epoch: job.epoch,
                            captured: job.captured,
                            elapsed: started.elapsed(),
                            situation,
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

fn read_situation(engine: &OcrEngine, genre: GameGenre, frame: &RgbImage) -> Option<Situation> {
    let input = engine
        .prepare_input(ImageSource::from_bytes(frame.as_raw(), frame.dimensions()).ok()?)
        .ok()?;
    let words = engine.detect_words(&input).ok()?;
    // Avoid recognizing hundreds of fragments on an unusual or text-heavy frame.
    if words.len() > 100 {
        return None;
    }
    let mut lines = engine.find_text_lines(&input, &words);
    lines.truncate(36);
    let recognized = engine.recognize_text(&input, &lines).ok()?;
    let screen_height = frame.height() as i32;
    let screen_width = frame.width() as i32;
    let visible_lines = recognized.into_iter().flatten().filter_map(|line| {
        let bounds = line.bounding_rect();
        let center_x = bounds.left() + bounds.width() / 2;
        let center_y = bounds.top() + bounds.height() / 2;
        let centered = center_x >= screen_width / 5 && center_x <= screen_width * 4 / 5;
        let lower = center_y >= screen_height * 11 / 20;
        let chat = lower && center_x < screen_width / 4;
        let text = line.to_string();
        (!chat && text.len() <= 110).then_some(HudLine {
            text,
            centered,
            lower,
        })
    });
    classify(genre, visible_lines)
}

struct HudLine {
    text: String,
    centered: bool,
    lower: bool,
}

fn classify(genre: GameGenre, lines: impl IntoIterator<Item = HudLine>) -> Option<Situation> {
    let mut strongest: Option<(u8, Option<Situation>)> = None;
    let mut commands = 0_u8;
    for line in lines {
        let text = line.text.replace(['é', 'É'], "e");
        let normalized = text
            .split(|c: char| !(c.is_ascii_alphanumeric() || c == '/'))
            .filter(|token| !token.is_empty())
            .map(str::to_ascii_lowercase)
            .collect::<Vec<_>>()
            .join(" ");
        let words = normalized.split_ascii_whitespace().collect::<Vec<_>>();
        let phrase = normalized.as_str();

        let reading = if line.centered
            && matches!(
                phrase,
                "victory" | "victory royale" | "battle won" | "stage clear"
            ) {
            Some((7, Situation::Victory))
        } else if line.centered
            && matches!(
                phrase,
                "defeat" | "game over" | "you died" | "you were eliminated" | "you have been slain"
            )
        {
            Some((7, Situation::Recovery))
        } else if words.len() <= 9
            && words.ends_with(&["under", "attack"])
            && words.iter().any(|word| {
                matches!(
                    *word,
                    "tower" | "turret" | "base" | "objective" | "point" | "nexus" | "inhibitor"
                )
            })
        {
            Some((6, Situation::ObjectiveDefense))
        } else if matches!(phrase, "low health" | "critical health" | "health critical") {
            Some((5, Situation::LowHealth))
        } else if line.centered
            && matches!(
                phrase,
                "boss fight" | "boss battle" | "boss encounter" | "boss health"
            )
        {
            Some((4, Situation::Boss))
        } else if genre == GameGenre::Racing && is_final_lap(phrase) {
            Some((4, Situation::RacePressure))
        } else if line.centered && matches!(phrase, "battle start" | "combat engaged")
            || genre == GameGenre::TurnBased
                && line.lower
                && phrase.starts_with("a wild ")
                && phrase.ends_with(" appeared")
        {
            Some((3, Situation::Combat))
        } else {
            None
        };

        if let Some((priority, situation)) = reading {
            match &mut strongest {
                Some((weight, selected)) if priority == *weight && *selected != Some(situation) => {
                    *selected = None;
                }
                Some((weight, _)) if priority <= *weight => {}
                _ => strongest = Some((priority, Some(situation))),
            }
        }
        if genre == GameGenre::TurnBased && line.lower && !words.is_empty() && words.len() <= 4 {
            for (index, command) in ["fight", "bag", "pokemon", "run"].into_iter().enumerate() {
                if words.contains(&command) {
                    commands |= 1 << index;
                }
            }
        }
    }
    strongest.map_or_else(
        || (commands.count_ones() >= 3 && commands & 1 != 0).then_some(Situation::Combat),
        |(_, situation)| situation,
    )
}

fn is_final_lap(phrase: &str) -> bool {
    if matches!(phrase, "final lap" | "last lap") {
        return true;
    }
    // Require the Lap label so a round, score, or unrelated fraction cannot match.
    let Some(count) = phrase.strip_prefix("lap ") else {
        return false;
    };
    let Some((lap, total)) = count.split_once('/').or_else(|| count.split_once(" of ")) else {
        return false;
    };
    let (Ok(lap), Ok(total)) = (lap.trim().parse::<u8>(), total.trim().parse::<u8>()) else {
        return false;
    };
    lap == total && (2..=99).contains(&total)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(input: &[&str]) -> impl Iterator<Item = HudLine> {
        input.iter().map(|text| HudLine {
            text: (*text).into(),
            centered: true,
            lower: true,
        })
    }

    #[test]
    fn classifies_visible_event_messages_and_prefers_outcomes() {
        assert_eq!(
            classify(GameGenre::ActionRpg, lines(&["BOSS FIGHT"])),
            Some(Situation::Boss)
        );
        assert_eq!(
            classify(GameGenre::Moba, lines(&["Your turret is under attack!"])),
            Some(Situation::ObjectiveDefense)
        );
        assert_eq!(
            classify(
                GameGenre::Shooter,
                lines(&["Low health!", "VICTORY ROYALE"])
            ),
            Some(Situation::Victory)
        );
    }

    #[test]
    fn accounts_for_racing_and_turn_based_ui() {
        assert_eq!(
            classify(GameGenre::Racing, lines(&["Lap 3/3"])),
            Some(Situation::RacePressure)
        );
        assert_eq!(
            classify(GameGenre::Racing, lines(&["LAP 4 / 4"])),
            Some(Situation::RacePressure)
        );
        assert_eq!(
            classify(GameGenre::TurnBased, lines(&["Fight", "Pokémon", "Run"])),
            Some(Situation::Combat)
        );
        assert_eq!(
            classify(GameGenre::TurnBased, lines(&["A wild bird appeared!"])),
            Some(Situation::Combat)
        );
        assert_eq!(classify(GameGenre::Shooter, lines(&["Lap 3/3"])), None);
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
            assert_eq!(classify(GameGenre::Racing, lines(input)), None);
        }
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
                situation: Some(Situation::Boss),
            })
            .unwrap();
        assert_eq!(reader.take_result(), None);
        assert_eq!(reader.interval, Some(Duration::from_millis(3200)));
        assert!(reader.wants_sample());
    }

    #[test]
    #[ignore = "requires the release OCR models"]
    fn bundled_models_read_final_lap() {
        let path = std::path::PathBuf::from(env::var_os("BARDWIDTH_TEST_VISION_DIR").unwrap());
        let frame = final_lap_frame();
        let start = Instant::now();
        let engine = load_engine(&path).expect("both OCR models should load");
        let model_load = start.elapsed();
        let recognition_started = Instant::now();
        for _ in 0..3 {
            assert_eq!(
                read_situation(&engine, GameGenre::Racing, &frame),
                Some(Situation::RacePressure)
            );
        }
        eprintln!(
            "OCR models loaded in {:?}. Average HUD inference was {:?}.",
            model_load,
            recognition_started.elapsed() / 3
        );
    }

    fn final_lap_frame() -> RgbImage {
        const A: [u8; 7] = [14, 17, 17, 31, 17, 17, 17];
        const F: [u8; 7] = [31, 16, 16, 30, 16, 16, 16];
        const I: [u8; 7] = [31, 4, 4, 4, 4, 4, 31];
        const L: [u8; 7] = [16, 16, 16, 16, 16, 16, 31];
        const N: [u8; 7] = [17, 25, 21, 19, 17, 17, 17];
        const P: [u8; 7] = [30, 17, 17, 30, 16, 16, 16];
        const WORDS: [[u8; 7]; 9] = [F, I, N, A, L, [0; 7], L, A, P];
        let mut frame = RgbImage::from_fn(384, 216, |x, y| {
            if (85..=299).contains(&x) && (35..=88).contains(&y) {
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
                    let left = 111 + (index as u32 * 6 + column) * 3;
                    let top = 51 + row as u32 * 3;
                    for x in left..left + 3 {
                        for y in top..top + 3 {
                            frame.put_pixel(x, y, image::Rgb([255, 255, 255]));
                        }
                    }
                }
            }
        }
        frame
    }
}
