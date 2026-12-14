//! Bardwidth v0.20.0 | Bounded, timestamped context and gameplay recognition.

use super::{HudText, load_engine, read_situation_region};
use crate::profile::GameGenre;
#[cfg(test)]
use crate::profile::Situation;
use image::RgbImage;
use std::{
    env,
    path::Path,
    sync::mpsc::{self, Receiver, SyncSender, TryRecvError, TrySendError},
    thread,
    time::{Duration, Instant},
};

const MIN_INTERVAL: Duration = Duration::from_millis(750);
const MAX_INTERVAL: Duration = Duration::from_secs(2);
const MIN_REST: Duration = Duration::from_millis(125);
const MAX_RESULT_AGE: Duration = Duration::from_secs(4);
const MAX_INTERRUPTION_AGE: Duration = Duration::from_millis(2500);
const MAX_PIXELS: u64 = 640 * 360;
const MAX_CONTEXT_PIXELS: u64 = MAX_PIXELS * 4;
const FULL_VIEWPORT: [u16; 4] = [0, 0, 1000, 1000];

struct Job {
    epoch: u64,
    captured: Instant,
    genre: GameGenre,
    frame: RgbImage,
    viewport: [u16; 4],
}

struct Reading {
    epoch: u64,
    captured: Instant,
    elapsed: Duration,
    text: HudText,
    viewport: [u16; 4],
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Observation {
    pub(crate) captured: Instant,
    pub(crate) text: HudText,
    pub(crate) viewport: [u16; 4],
}

enum WorkerEvent {
    Ready,
    Finished(Reading),
}

struct Worker {
    jobs: SyncSender<Job>,
    results: Receiver<WorkerEvent>,
}

/// One worker owns the models. Only one captured frame can be in flight.
#[derive(Default)]
pub struct Reader {
    worker: Option<Worker>,
    epoch: u64,
    ready: bool,
    last_submit: Option<Instant>,
    last_finished: Option<Instant>,
    interval: Option<Duration>,
    pending: bool,
    unavailable: bool,
}

impl Reader {
    /// Warm the models without requesting or retaining a screen capture.
    pub fn prepare(&mut self) {
        if self.worker.is_none() && !self.unavailable {
            self.worker = Worker::start();
            self.unavailable = self.worker.is_none();
        }
    }

    /// Wait for warmed models, an idle worker and a bounded sampling interval.
    pub fn wants_sample(&mut self) -> bool {
        self.prepare();
        self.wants_sample_at(Instant::now())
    }

    fn wants_sample_at(&self, now: Instant) -> bool {
        self.ready
            && !self.unavailable
            && !self.pending
            && self.last_submit.is_none_or(|previous| {
                now.saturating_duration_since(previous) >= self.interval.unwrap_or(MIN_INTERVAL)
            })
            && self
                .last_finished
                .is_none_or(|finished| now.saturating_duration_since(finished) >= MIN_REST)
    }

    pub fn submit_captured(&mut self, genre: GameGenre, frame: RgbImage, captured: Instant) {
        self.prepare();
        self.queue_at(genre, frame, captured, Instant::now(), FULL_VIEWPORT);
    }

    /// The viewport uses the original screen's bounds in thousandths.
    pub fn submit_region(
        &mut self,
        genre: GameGenre,
        frame: RgbImage,
        captured: Instant,
        viewport: [u16; 4],
    ) {
        if viewport == FULL_VIEWPORT {
            self.submit_captured(genre, frame, captured);
            return;
        }
        self.prepare();
        self.queue_at(genre, frame, captured, Instant::now(), viewport);
    }

    #[cfg(test)]
    fn submit_at(&mut self, genre: GameGenre, frame: RgbImage, captured: Instant) {
        self.queue_at(genre, frame, captured, captured, FULL_VIEWPORT);
    }

    fn queue_at(
        &mut self,
        genre: GameGenre,
        frame: RgbImage,
        captured: Instant,
        submitted: Instant,
        viewport: [u16; 4],
    ) {
        let pixels = u64::from(frame.width()) * u64::from(frame.height());
        let valid_bounds = viewport[0] < viewport[2]
            && viewport[1] < viewport[3]
            && viewport[2] <= 1000
            && viewport[3] <= 1000;
        let fresh_capture = submitted
            .checked_duration_since(captured)
            .is_some_and(|age| age <= MAX_RESULT_AGE);
        if !self.wants_sample_at(submitted)
            || pixels == 0
            || pixels
                > if viewport == FULL_VIEWPORT {
                    MAX_CONTEXT_PIXELS
                } else {
                    MAX_PIXELS
                }
            || !valid_bounds
            || !fresh_capture
        {
            return;
        }
        let Some(worker) = &self.worker else {
            return;
        };
        match worker.jobs.try_send(Job {
            epoch: self.epoch,
            captured,
            genre,
            frame,
            viewport,
        }) {
            Ok(()) => {
                self.pending = true;
                self.last_submit = Some(submitted);
            }
            Err(TrySendError::Full(_)) => {}
            Err(TrySendError::Disconnected(_)) => self.mark_unavailable(),
        }
    }

    /// Preserve capture time so processing does not extend a reading's freshness.
    pub(crate) fn take_result(&mut self) -> Option<Observation> {
        self.take_result_at(Instant::now())
    }

    fn take_result_at(&mut self, now: Instant) -> Option<Observation> {
        let worker = self.worker.as_ref()?;
        match worker.results.try_recv() {
            Ok(WorkerEvent::Ready) => {
                self.ready = true;
                None
            }
            Ok(WorkerEvent::Finished(result)) => {
                self.pending = false;
                #[cfg(test)]
                if env::var("BARDWIDTH_READER_TRACE").as_deref() == Ok("1") {
                    let max_age = match result.text {
                        HudText::Inactive => MAX_INTERRUPTION_AGE,
                        HudText::Scene(scene) if scene.is_lifecycle() => MAX_INTERRUPTION_AGE,
                        _ => MAX_RESULT_AGE,
                    };
                    let capture_age = now.saturating_duration_since(result.captured);
                    eprintln!(
                        "reader_finished hud={:?} inference_ms={} capture_age_ms={} max_age_ms={} accepted={} epoch={} current_epoch={}",
                        result.text,
                        result.elapsed.as_millis(),
                        capture_age.as_millis(),
                        max_age.as_millis(),
                        result.epoch == self.epoch && capture_age <= max_age,
                        result.epoch,
                        self.epoch,
                    );
                }
                if result.epoch != self.epoch {
                    // Old work must not delay the first frame from the new game.
                    return None;
                }
                // A typical one-second reading can start again after 1.5 seconds.
                // A slow reading still leaves a short idle period before another capture.
                self.interval = Some(
                    result
                        .elapsed
                        .saturating_add(result.elapsed / 2)
                        .clamp(MIN_INTERVAL, MAX_INTERVAL),
                );
                self.last_finished = Some(now);
                let max_age = match result.text {
                    HudText::Inactive => MAX_INTERRUPTION_AGE,
                    HudText::Scene(scene) if scene.is_lifecycle() => MAX_INTERRUPTION_AGE,
                    _ => MAX_RESULT_AGE,
                };
                (now.saturating_duration_since(result.captured) <= max_age).then_some(Observation {
                    captured: result.captured,
                    text: result.text,
                    viewport: result.viewport,
                })
            }
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => {
                self.mark_unavailable();
                None
            }
        }
    }

    fn mark_unavailable(&mut self) {
        self.worker = None;
        self.pending = false;
        self.ready = false;
        self.unavailable = true;
    }

    /// Finish any in-flight read, reject its old epoch, then sample the new target.
    pub fn reset(&mut self) {
        self.epoch = self.epoch.wrapping_add(1);
        self.last_submit = None;
        self.last_finished = None;
        self.interval = None;
    }
}

impl Worker {
    fn start() -> Option<Self> {
        let exe = env::current_exe().ok()?;
        Self::start_in(&exe.parent()?.join("vision"))
    }

    fn start_in(directory: &Path) -> Option<Self> {
        if !directory.is_dir() {
            return None;
        }
        let directory = directory.to_owned();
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
                    // Let the foreground game retain priority over the OCR worker.
                    SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN);
                }
                let Some(engine) = load_engine(&directory) else {
                    return;
                };
                if outgoing.send(WorkerEvent::Ready).is_err() {
                    return;
                }
                while let Ok(job) = incoming.recv() {
                    let started = Instant::now();
                    let deadline = job.captured.checked_add(Duration::from_millis(2400));
                    let text = read_situation_region(
                        &engine,
                        job.genre,
                        &job.frame,
                        job.viewport,
                        deadline,
                    );
                    if outgoing
                        .send(WorkerEvent::Finished(Reading {
                            epoch: job.epoch,
                            captured: job.captured,
                            elapsed: started.elapsed(),
                            text,
                            viewport: job.viewport,
                        }))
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

#[cfg(test)]
mod tests {
    use super::*;

    fn reader() -> (Reader, Receiver<Job>, SyncSender<WorkerEvent>) {
        let (jobs, requests) = mpsc::sync_channel(1);
        let (reply, results) = mpsc::sync_channel(1);
        (
            Reader {
                worker: Some(Worker { jobs, results }),
                ready: true,
                ..Default::default()
            },
            requests,
            reply,
        )
    }

    fn frame() -> RgbImage {
        let [width, height] = crate::game::text_sample_size(1920, 1080);
        RgbImage::new(width.into(), height.into())
    }

    fn result(captured: Instant, elapsed: Duration, text: HudText) -> WorkerEvent {
        WorkerEvent::Finished(Reading {
            epoch: 0,
            captured,
            elapsed,
            text,
            viewport: FULL_VIEWPORT,
        })
    }

    #[test]
    fn model_warmup_does_not_queue_a_frame_that_will_age_while_loading() {
        let (mut reader, requests, reply) = reader();
        reader.ready = false;
        let now = Instant::now();
        assert!(!reader.wants_sample_at(now));
        reader.submit_at(GameGenre::Moba, frame(), now);
        assert!(matches!(requests.try_recv(), Err(TryRecvError::Empty)));
        reply.send(WorkerEvent::Ready).unwrap();
        assert_eq!(reader.take_result_at(now), None);
        assert!(reader.wants_sample_at(now));
        reader.submit_at(GameGenre::Moba, frame(), now);
        let job = requests.try_recv().unwrap();
        assert_eq!(job.captured, now);
        assert_eq!(job.frame.dimensions(), (640, 360));
        assert!(!reader.wants_sample_at(now + Duration::from_secs(10)));
    }

    #[test]
    fn one_second_reads_can_confirm_within_three_seconds_without_a_backlog() {
        let (mut reader, requests, reply) = reader();
        let now = Instant::now();
        reader.submit_at(GameGenre::Moba, frame(), now);
        assert_eq!(requests.try_recv().unwrap().captured, now);
        reader.submit_at(GameGenre::Moba, frame(), now + Duration::from_millis(750));
        assert!(matches!(requests.try_recv(), Err(TryRecvError::Empty)));
        reply
            .send(result(
                now,
                Duration::from_secs(1),
                HudText::Scene(Situation::Waiting),
            ))
            .unwrap();
        let first = reader.take_result_at(now + Duration::from_secs(1)).unwrap();
        assert_eq!(first.captured, now);
        assert!(!reader.wants_sample_at(now + Duration::from_millis(1499)));
        let second_start = now + Duration::from_millis(1500);
        assert!(reader.wants_sample_at(second_start));
        reader.submit_at(GameGenre::Moba, frame(), second_start);
        assert_eq!(requests.try_recv().unwrap().captured, second_start);
        reply
            .send(result(
                second_start,
                Duration::from_secs(1),
                HudText::Scene(Situation::Waiting),
            ))
            .unwrap();
        let second = reader
            .take_result_at(now + Duration::from_millis(2500))
            .unwrap();
        assert_eq!(second.captured, second_start);
        assert_eq!(second.text, HudText::Scene(Situation::Waiting));
        assert!(!reader.pending);
    }

    #[test]
    fn fast_reads_and_slow_reads_both_keep_an_idle_budget() {
        for (elapsed, next_at) in [
            (Duration::from_millis(100), Duration::from_millis(750)),
            (Duration::from_secs(3), Duration::from_millis(3125)),
        ] {
            let (mut reader, requests, reply) = reader();
            let now = Instant::now();
            reader.submit_at(GameGenre::Shooter, frame(), now);
            requests.try_recv().unwrap();
            reply.send(result(now, elapsed, HudText::Unknown)).unwrap();
            reader.take_result_at(now + elapsed);
            assert!(!reader.wants_sample_at(now + elapsed));
            assert!(!reader.wants_sample_at(now + next_at - Duration::from_millis(1)));
            assert!(reader.wants_sample_at(now + next_at));
        }
    }

    #[test]
    fn an_old_target_cannot_queue_more_work_or_apply_its_cooldown_after_reset() {
        let (mut reader, requests, reply) = reader();
        let now = Instant::now();
        reader.submit_at(GameGenre::Moba, frame(), now);
        requests.try_recv().unwrap();
        reader.reset();
        assert!(reader.pending);
        reader.submit_at(GameGenre::Shooter, frame(), now + Duration::from_secs(1));
        assert!(matches!(requests.try_recv(), Err(TryRecvError::Empty)));
        reply
            .send(result(
                now,
                Duration::from_secs(5),
                HudText::Scene(Situation::Boss),
            ))
            .unwrap();
        let finished = now + Duration::from_secs(5);
        assert_eq!(reader.take_result_at(finished), None);
        assert_eq!(reader.interval, None);
        assert!(reader.wants_sample_at(finished));
        reader.submit_at(GameGenre::Shooter, frame(), finished);
        let next = requests.try_recv().unwrap();
        assert_eq!(next.epoch, 1);
        assert_eq!(next.captured, finished);
    }

    #[test]
    fn capture_time_is_preserved_and_old_lifecycle_frames_are_rejected() {
        for text in std::iter::once(HudText::Inactive).chain(
            Situation::ALL
                .into_iter()
                .filter(|scene| scene.is_lifecycle())
                .map(HudText::Scene),
        ) {
            let (mut reader, requests, reply) = reader();
            let now = Instant::now();
            reader.submit_at(GameGenre::Moba, frame(), now);
            requests.try_recv().unwrap();
            reply
                .send(result(now, Duration::from_secs(2), text))
                .unwrap();
            assert_eq!(
                reader.take_result_at(now + Duration::from_secs(2)),
                Some(Observation {
                    captured: now,
                    text,
                    viewport: FULL_VIEWPORT,
                })
            );
            let captured = now + Duration::from_secs(3);
            reader.submit_at(GameGenre::Moba, frame(), captured);
            requests.try_recv().unwrap();
            reply
                .send(result(captured, Duration::from_secs(3), text))
                .unwrap();
            assert_eq!(
                reader.take_result_at(captured + Duration::from_secs(3)),
                None
            );
        }
    }

    #[test]
    fn cached_capture_keeps_its_age_and_viewport_without_advancing_the_schedule() {
        let (mut reader, requests, reply) = reader();
        let submitted = Instant::now();
        let captured = submitted - Duration::from_millis(500);
        let viewport = [500, 780, 1000, 1000];
        reader.queue_at(GameGenre::Moba, frame(), captured, submitted, viewport);
        let job = requests.try_recv().unwrap();
        assert_eq!(job.captured, captured);
        assert_eq!(job.viewport, viewport);
        reply
            .send(WorkerEvent::Finished(Reading {
                epoch: job.epoch,
                captured: job.captured,
                elapsed: Duration::from_secs(1),
                text: HudText::Scene(Situation::Waiting),
                viewport: job.viewport,
            }))
            .unwrap();
        assert_eq!(
            reader.take_result_at(submitted + Duration::from_secs(1)),
            Some(Observation {
                captured,
                text: HudText::Scene(Situation::Waiting),
                viewport,
            })
        );
        assert!(!reader.wants_sample_at(submitted + Duration::from_millis(1499)));
        let next_submit = submitted + Duration::from_millis(1500);
        assert!(reader.wants_sample_at(next_submit));
        reader.queue_at(GameGenre::Moba, frame(), submitted, next_submit, viewport);
        let next_job = requests.try_recv().unwrap();
        reply
            .send(WorkerEvent::Finished(Reading {
                epoch: next_job.epoch,
                captured: next_job.captured,
                elapsed: Duration::from_millis(1100),
                text: HudText::Scene(Situation::Waiting),
                viewport: next_job.viewport,
            }))
            .unwrap();
        // Cached source age and inference time both count against freshness.
        assert_eq!(
            reader.take_result_at(next_submit + Duration::from_millis(1100)),
            None
        );
    }

    #[test]
    fn invalid_sources_do_not_use_the_worker() {
        let (mut reader, requests, _reply) = reader();
        let now = Instant::now();
        for captured in [
            now + Duration::from_millis(1),
            now - MAX_RESULT_AGE - Duration::from_millis(1),
        ] {
            reader.queue_at(GameGenre::Moba, frame(), captured, now, FULL_VIEWPORT);
        }
        for viewport in [
            [500, 0, 500, 1000],
            [0, 500, 1000, 500],
            [0, 0, 1001, 1000],
            [0, 0, 1000, 1001],
        ] {
            reader.queue_at(GameGenre::Moba, frame(), now, now, viewport);
        }
        for frame in [RgbImage::new(0, 360), RgbImage::new(1281, 720)] {
            reader.queue_at(GameGenre::Moba, frame, now, now, FULL_VIEWPORT);
        }
        reader.queue_at(
            GameGenre::Moba,
            RgbImage::new(641, 360),
            now,
            now,
            [500, 780, 1000, 1000],
        );
        assert!(matches!(requests.try_recv(), Err(TryRecvError::Empty)));
        assert!(reader.wants_sample_at(now));
        assert_eq!(reader.last_submit, None);
    }

    #[test]
    fn stale_active_reading_and_failed_worker_do_not_keep_capture_running() {
        let (mut reader, requests, reply) = reader();
        let now = Instant::now();
        reader.submit_at(GameGenre::Moba, frame(), now);
        requests.try_recv().unwrap();
        reply
            .send(result(
                now,
                Duration::from_secs(5),
                HudText::Scene(Situation::Boss),
            ))
            .unwrap();
        assert_eq!(reader.take_result_at(now + Duration::from_secs(5)), None);
        drop(reply);
        assert_eq!(reader.take_result_at(now + Duration::from_secs(6)), None);
        assert!(reader.unavailable);
        assert!(!reader.wants_sample_at(now + Duration::from_secs(7)));
    }

    #[test]
    #[ignore = "requires the release OCR models"]
    fn warmed_reader_emits_two_real_readings_with_capture_timestamps() {
        let [width, height] = crate::game::text_sample_size(1920, 1080).map(u32::from);
        measure_two_readings(
            super::super::tests::final_lap_frame(width, height, width / 2 - 81, height / 4),
            GameGenre::Racing,
            HudText::Scene(Situation::RacePressure),
            FULL_VIEWPORT,
            &format!("rendered Final Lap at production {width}x{height}"),
        );
    }

    #[test]
    #[ignore = "requires the original Dota2 queue screenshot and release OCR models"]
    fn warmed_reader_confirms_recorded_queue_with_original_viewport() {
        let original = recorded_queue_image();
        let region = crate::game::TextRegion::QueueBottom;
        measure_two_readings(
            sample_frame(&original, region),
            GameGenre::Moba,
            HudText::Scene(Situation::Waiting),
            region.viewport(),
            "original dota2-queue-2023 bottom-right region with production geometry",
        );
    }

    #[test]
    #[ignore = "requires the original shooter queue preview and release OCR models"]
    fn warmed_reader_confirms_recorded_shooter_queue_with_original_viewport() {
        use sha2::{Digest, Sha256};

        let directory = env::var_os("BARDWIDTH_QUEUE_DIR").expect("set BARDWIDTH_QUEUE_DIR");
        let bytes = std::fs::read(Path::new(&directory).join("valorant-interface-3.jpg")).unwrap();
        assert_eq!(bytes.len(), 175_544);
        assert_eq!(
            format!("{:x}", Sha256::digest(&bytes)),
            "4d4b7558c4363faa622d80ec6e6db08e5cfcbe57563cbaeb27178e265d43d4c8"
        );
        let original = image::load_from_memory(&bytes).unwrap().to_rgb8();
        assert_eq!(original.dimensions(), (1920, 1080));
        let region = crate::game::TextRegion::QueueCenter;
        measure_two_readings(
            sample_frame(&original, region),
            GameGenre::Shooter,
            HudText::Scene(Situation::Waiting),
            region.viewport(),
            "original VALORANT interface preview at production top-center geometry",
        );
    }

    #[test]
    #[ignore = "requires the original legacy League preview and release OCR models"]
    fn warmed_reader_confirms_legacy_league_queue_with_original_viewport() {
        use sha2::{Digest, Sha256};
        let directory =
            env::var_os("BARDWIDTH_LEAGUE_LEGACY_DIR").expect("set BARDWIDTH_LEAGUE_LEGACY_DIR");
        let bytes =
            std::fs::read(Path::new(&directory).join("league-designer-draft4.png")).unwrap();
        assert_eq!(
            format!("{:x}", Sha256::digest(&bytes)),
            "88d0c5b914da61db42c064023cfbbcbccffa4fb089c97e69eae83e49adfa22ce"
        );
        let original = image::load_from_memory(&bytes).unwrap().to_rgb8();
        let region = crate::game::TextRegion::QueueTop;
        measure_two_readings(
            sample_frame(&original, region),
            GameGenre::Moba,
            HudText::Scene(Situation::Waiting),
            region.viewport(),
            "original legacy League V7.20 designer preview at production top-right geometry",
        );
    }

    #[test]
    #[ignore = "requires the supplementary low-resolution League clip frames and release OCR models"]
    fn warmed_reader_confirms_supplementary_tiny_league_queue() {
        let original = supplementary_league_image(79);
        let region = crate::game::TextRegion::QueueTop;
        let frame = sample_frame(&original, region);
        assert_eq!(frame.dimensions(), (249, 61));
        measure_two_readings(
            frame,
            GameGenre::Moba,
            HudText::Scene(Situation::Waiting),
            region.viewport(),
            "supplementary low-resolution League frame 79, two top-region observations from one retained same-session clip frame",
        );
    }

    #[test]
    #[ignore = "requires the supplementary low-resolution League clip frames and release OCR models"]
    fn warmed_reader_rejects_supplementary_tiny_league_lobby_queue() {
        let original = supplementary_league_image(0);
        let region = crate::game::TextRegion::QueueTop;
        let frame = sample_frame(&original, region);
        assert_eq!(frame.dimensions(), (249, 61));
        measure_two_readings(
            frame,
            GameGenre::Moba,
            HudText::Unknown,
            region.viewport(),
            "supplementary low-resolution League frame 0 lobby control, two top-region observations from the same session as frame 79",
        );
    }

    #[test]
    #[ignore = "requires the original VALORANT result previews and release OCR models"]
    fn warmed_reader_confirms_recorded_valorant_results_one() {
        let original = recorded_reader_image(
            "valorant-interface-1.jpg",
            226_049,
            "7da301cf339a1dddcb613a88347d769931544e22cca6a63b8f233edf9154fd4b",
            (1920, 1080),
        );
        let region = crate::game::TextRegion::Full;
        measure_two_readings(
            sample_frame(&original, region),
            GameGenre::Shooter,
            HudText::Scene(Situation::Results),
            region.viewport(),
            "original VALORANT interface-1 result preview at production Full geometry, Results without inferring a winner",
        );
    }

    #[test]
    #[ignore = "requires the original VALORANT result previews and release OCR models"]
    fn warmed_reader_confirms_recorded_valorant_results_two() {
        let original = recorded_reader_image(
            "valorant-interface-2.jpg",
            216_732,
            "56437161b7cbaa6defea4e0fb17e75739c7a237dd524b3289b113c6545a23c31",
            (1920, 1080),
        );
        let region = crate::game::TextRegion::Full;
        measure_two_readings(
            sample_frame(&original, region),
            GameGenre::Shooter,
            HudText::Scene(Situation::Results),
            region.viewport(),
            "original VALORANT interface-2 result preview at production Full geometry, Results without inferring a winner",
        );
    }

    #[test]
    #[ignore = "requires the original card-game screenshots and release OCR models"]
    fn warmed_reader_confirms_recorded_monster_train_planning_one() {
        measure_recorded_card_game(
            "1102190-0.jpg",
            490_797,
            "09df738a9ea850e3924dab420f0cdc12fe2c5dad1ccc5729b5b64cb6d3a0c6d7",
            (1920, 1080),
            (1280, 720),
            HudText::Scene(Situation::Planning),
        );
    }

    #[test]
    #[ignore = "requires the original card-game screenshots and release OCR models"]
    fn warmed_reader_confirms_recorded_monster_train_planning_two() {
        measure_recorded_card_game(
            "1102190-3.jpg",
            519_725,
            "96820c2de4c6c3ccacd7b7a413fa22f5d097b0737bb422532d4444f676c1c6ef",
            (1920, 1080),
            (1280, 720),
            HudText::Scene(Situation::Planning),
        );
    }

    #[test]
    #[ignore = "requires the original card-game screenshots and release OCR models"]
    fn warmed_reader_confirms_recorded_monster_train_planning_three() {
        measure_recorded_card_game(
            "1102190-5.jpg",
            476_813,
            "629fecf1fdeb32bf38eb82658bd550b90ccdfe881e51bc30d9ba3037a07663a1",
            (1920, 1080),
            (1280, 720),
            HudText::Scene(Situation::Planning),
        );
    }

    #[test]
    #[ignore = "requires the original card-game screenshots and release OCR models"]
    fn warmed_reader_confirms_recorded_monster_train_collection() {
        measure_recorded_card_game(
            "1102190-1.jpg",
            463_071,
            "ab4423f65920fe87e092c6300ef942199903a591b8e6b1f0901f22c40a0b75bc",
            (1920, 1080),
            (1280, 720),
            HudText::Scene(Situation::Menu),
        );
    }

    #[test]
    #[ignore = "requires the original card-game screenshots and release OCR models"]
    fn warmed_reader_confirms_recorded_monster_train_reward_choice() {
        measure_recorded_card_game(
            "1102190-4.jpg",
            289_391,
            "8d11e771ed8e7d306a720a49ed409918c949260a3aabfb51ee0ffaddd60d5ca5",
            (1920, 1080),
            (1280, 720),
            HudText::Scene(Situation::Menu),
        );
    }

    #[test]
    #[ignore = "requires the original card-game screenshots and release OCR models"]
    fn warmed_reader_rejects_recorded_card_table_without_turn_controls() {
        measure_recorded_card_game(
            "1092790-0.jpg",
            637_184,
            "b034e3f4702d5c7a5298e58fe5237b550150e93fbcc4c9e64f5212224fdfe615",
            (1920, 1079),
            (1280, 719),
            HudText::Unknown,
        );
    }

    #[test]
    #[ignore = "requires the original menu screenshots and release OCR models"]
    fn warmed_reader_confirms_recorded_paused_decision_choices() {
        measure_recorded_game(
            "212680-2.jpg",
            228_689,
            "f6612aeb7c3094f9f60d42755172494576c07d68fac17f11e155183f80f6271f",
            (1280, 720),
            (1280, 720),
            GameGenre::Strategy,
            HudText::Scene(Situation::Menu),
        );
    }

    #[test]
    #[ignore = "requires the original menu screenshots and release OCR models"]
    fn warmed_reader_rejects_recorded_paused_single_continue() {
        measure_recorded_game(
            "212680-8.jpg",
            249_733,
            "b2a966aad2de42230cad0af3fb26a199125653dfac70a96460d131cec5b08044",
            (1280, 720),
            (1280, 720),
            GameGenre::Strategy,
            HudText::Unknown,
        );
    }

    #[test]
    #[ignore = "requires the original menu screenshots and release OCR models"]
    fn warmed_reader_confirms_recorded_run_configuration() {
        measure_recorded_card_game(
            "1102190-7.jpg",
            322_941,
            "0b93020f6986a2619a36f0949427ab1aaf2fe935edad5a21646c1796379a430c",
            (1920, 1080),
            (1280, 720),
            HudText::Scene(Situation::Menu),
        );
    }

    #[test]
    #[ignore = "requires the original menu screenshots and release OCR models"]
    fn warmed_reader_confirms_recorded_character_navigation() {
        measure_recorded_card_game(
            "1385380-10.jpg",
            389_908,
            "08d6e28703ce18a62bff83745538eee06d710b1f1c7138f445963829b9676f92",
            (1920, 1080),
            (1280, 720),
            HudText::Scene(Situation::Menu),
        );
    }

    #[test]
    #[ignore = "requires the original menu screenshots and release OCR models"]
    fn warmed_reader_confirms_recorded_collection_navigation() {
        measure_recorded_card_game(
            "681730-2.jpg",
            592_516,
            "3bf2589fbe292f2dd26051dbc52d2064085be974e4f0666a225676e2580341fe",
            (1920, 1080),
            (1280, 720),
            HudText::Scene(Situation::Menu),
        );
    }

    #[test]
    #[ignore = "requires the original menu screenshots and release OCR models"]
    fn warmed_reader_confirms_recorded_purchase_confirmation() {
        measure_recorded_card_game(
            "1075740-2.jpg",
            275_376,
            "5861ab3ae468dd60eb4c288a0e264b8c2d552b0ea3b3cc4e2bd4b3804997e4e1",
            (1920, 1080),
            (1280, 720),
            HudText::Scene(Situation::Menu),
        );
    }

    #[test]
    #[ignore = "requires the original menu screenshots and release OCR models"]
    fn warmed_reader_confirms_recorded_upgrade_grid() {
        measure_recorded_card_game(
            "1394130-6.jpg",
            632_666,
            "6d1346feac013f30a8c029153f175506e0bddd6e6cddf443ac8da7f0a973d512",
            (1920, 1080),
            (1280, 720),
            HudText::Scene(Situation::Menu),
        );
    }

    #[test]
    #[ignore = "requires the original menu screenshots and release OCR models"]
    fn warmed_reader_confirms_recorded_slay_hand_counters() {
        measure_recorded_card_game(
            "646570-1.jpg",
            308_360,
            "c17f51c280502584fd54e78a78c8b8c8e6567192a38b61e3a9227572c88a1b5a",
            (1920, 1080),
            (1280, 720),
            HudText::Scene(Situation::Planning),
        );
    }

    #[test]
    #[ignore = "requires the original menu screenshots and release OCR models"]
    fn warmed_reader_confirms_recorded_monster_train_two_hand_refinement() {
        measure_recorded_card_game(
            "2742830-2.jpg",
            621_119,
            "474dfafa8579ef9b6e3bbea7f509236ad16750f40fc46aecb031e84585abf27b",
            (1920, 1080),
            (1280, 720),
            HudText::Scene(Situation::Planning),
        );
    }

    fn measure_recorded_card_game(
        name: &str,
        expected_bytes: usize,
        expected_sha256: &str,
        dimensions: (u32, u32),
        capture_size: (u32, u32),
        expected: HudText,
    ) {
        measure_recorded_game(
            name,
            expected_bytes,
            expected_sha256,
            dimensions,
            capture_size,
            GameGenre::TurnBased,
            expected,
        );
    }

    fn measure_recorded_game(
        name: &str,
        expected_bytes: usize,
        expected_sha256: &str,
        dimensions: (u32, u32),
        capture_size: (u32, u32),
        genre: GameGenre,
        expected: HudText,
    ) {
        let original = recorded_reader_image(name, expected_bytes, expected_sha256, dimensions);
        let region = crate::game::TextRegion::Full;
        let frame = sample_frame(&original, region);
        assert_eq!(frame.dimensions(), capture_size);
        measure_two_readings(
            frame,
            genre,
            expected,
            region.viewport(),
            &format!(
                "original {name}, two Full observations at production {}x{} geometry",
                capture_size.0, capture_size.1
            ),
        );
    }

    fn recorded_reader_image(
        name: &str,
        expected_bytes: usize,
        expected_sha256: &str,
        dimensions: (u32, u32),
    ) -> RgbImage {
        use sha2::{Digest, Sha256};
        use std::io::Read;

        let directory = env::var_os("BARDWIDTH_QUEUE_DIR").expect("set BARDWIDTH_QUEUE_DIR");
        let file = std::fs::File::open(Path::new(&directory).join(name)).unwrap();
        assert_eq!(file.metadata().unwrap().len(), expected_bytes as u64);
        let mut bytes = Vec::with_capacity(expected_bytes);
        file.take(expected_bytes as u64 + 1)
            .read_to_end(&mut bytes)
            .unwrap();
        assert_eq!(bytes.len(), expected_bytes);
        assert_eq!(format!("{:x}", Sha256::digest(&bytes)), expected_sha256);
        let original = image::load_from_memory(&bytes).unwrap().to_rgb8();
        assert_eq!(original.dimensions(), dimensions);
        original
    }

    fn supplementary_league_image(frame: u8) -> RgbImage {
        use sha2::{Digest, Sha256};

        let (name, png_sha256, rgb_sha256) = match frame {
            0 => (
                "league-player-2026-frame-0.png",
                "7bcfa229f5a6da3acc46d17a04748b6fff69bc6daff888941218f86adbf3b083",
                "1f02ee56139c1179db5e03184cb958f7e0e1922319b8c33940b6a2f3df5d9aec",
            ),
            79 => (
                "league-player-2026-frame-79.png",
                "3866276a3b12baa73377ec18b357aa3ff89b2d421f7bef96503fa8f079da0efa",
                "f57250140cccb590197f2faf2fdefa55532c9cbbe2b51dddf38a98213990059e",
            ),
            _ => panic!("only the two pinned supplementary League frames are Reader fixtures"),
        };
        let original = recorded_reader_image(name, 420_193, png_sha256, (498, 281));
        assert_eq!(
            format!("{:x}", Sha256::digest(original.as_raw())),
            rgb_sha256
        );
        original
    }

    #[test]
    #[ignore = "requires the original Dota2 queue screenshot and release OCR models"]
    fn warmed_reader_discovers_recorded_queue_after_full_scan() {
        let original = recorded_queue_image();
        let full = crate::game::TextRegion::Full;
        let bottom = crate::game::TextRegion::QueueBottom;
        measure_sequence(
            &[
                ReplayStep {
                    frame: sample_frame(&original, full),
                    genre: GameGenre::Moba,
                    expected: HudText::Unknown,
                    viewport: full.viewport(),
                },
                ReplayStep {
                    frame: sample_frame(&original, bottom),
                    genre: GameGenre::Moba,
                    expected: HudText::Scene(Situation::Waiting),
                    viewport: bottom.viewport(),
                },
            ],
            "original dota2-queue-2023 production Full to QueueBottom discovery",
        );
    }

    fn recorded_queue_image() -> RgbImage {
        use sha2::{Digest, Sha256};

        let directory = env::var_os("BARDWIDTH_QUEUE_DIR").expect("set BARDWIDTH_QUEUE_DIR");
        let bytes = std::fs::read(Path::new(&directory).join("dota2-queue-2023.jpg")).unwrap();
        assert_eq!(
            format!("{:x}", Sha256::digest(&bytes)),
            "d75c0eeaad08642f3656dfc14681a47e9c7863567a1d79ad86afbe41c053d97f"
        );
        image::load_from_memory(&bytes).unwrap().to_rgb8()
    }

    fn sample_frame(original: &RgbImage, region: crate::game::TextRegion) -> RgbImage {
        let ([x, y, width, height], [target_width, target_height]) =
            crate::game::text_sample_geometry(original.width(), original.height(), region);
        let source = image::imageops::crop_imm(original, x, y, width, height).to_image();
        image::imageops::resize(
            &source,
            u32::from(target_width),
            u32::from(target_height),
            image::imageops::FilterType::Triangle,
        )
    }

    struct ReplayStep {
        frame: RgbImage,
        genre: GameGenre,
        expected: HudText,
        viewport: [u16; 4],
    }

    fn measure_two_readings(
        frame: RgbImage,
        genre: GameGenre,
        expected: HudText,
        viewport: [u16; 4],
        fixture: &str,
    ) {
        measure_sequence(
            &[
                ReplayStep {
                    frame: frame.clone(),
                    genre,
                    expected,
                    viewport,
                },
                ReplayStep {
                    frame,
                    genre,
                    expected,
                    viewport,
                },
            ],
            fixture,
        );
    }

    fn measure_sequence(steps: &[ReplayStep], fixture: &str) {
        assert_eq!(steps.len(), 2);
        let models = env::var_os("BARDWIDTH_TEST_VISION_DIR").unwrap();
        let started = Instant::now();
        let mut reader = Reader {
            worker: Worker::start_in(Path::new(&models)),
            ..Default::default()
        };
        assert!(reader.worker.is_some());
        while !reader.ready {
            reader.take_result();
            assert!(!reader.unavailable, "release models should load");
            assert!(started.elapsed() < Duration::from_secs(20));
            thread::sleep(Duration::from_millis(25));
        }
        let warmed = Instant::now();
        let mut captures = Vec::new();
        let mut observations = Vec::new();
        loop {
            if let Some(observation) = reader.take_result() {
                let step = &steps[observations.len()];
                assert_eq!(observation.text, step.expected);
                assert_eq!(observation.captured, captures[observations.len()]);
                assert_eq!(observation.viewport, step.viewport);
                observations.push(Instant::now());
                if observations.len() == steps.len() {
                    break;
                }
            }
            assert!(
                !reader.unavailable,
                "the OCR worker should remain available"
            );
            assert!(warmed.elapsed() < Duration::from_secs(20));
            if captures.len() < steps.len() && reader.wants_sample() {
                let step = &steps[captures.len()];
                let captured = Instant::now();
                reader.submit_region(step.genre, step.frame.clone(), captured, step.viewport);
                captures.push(captured);
            }
            // Match the active player loop's polling interval.
            thread::sleep(Duration::from_millis(125));
        }
        eprintln!(
            "{}",
            serde_json::json!({
                "version": env!("CARGO_PKG_VERSION"),
                "fixture": fixture,
                "steps": steps.iter().map(|step| serde_json::json!({
                    "viewport": step.viewport,
                    "genre": format!("{:?}", step.genre),
                    "ocr_size": [step.frame.width(), step.frame.height()],
                    "expected": format!("{:?}", step.expected),
                })).collect::<Vec<_>>(),
                "model_load_ms": warmed.duration_since(started).as_secs_f64() * 1000.0,
                "capture_ms": captures.iter().map(|at| at.duration_since(warmed).as_secs_f64() * 1000.0).collect::<Vec<_>>(),
                "observation_ms": observations.iter().map(|at| at.duration_since(warmed).as_secs_f64() * 1000.0).collect::<Vec<_>>(),
                "first_reading_ms": observations[0].duration_since(captures[0]).as_secs_f64() * 1000.0,
                "second_reading_ms": observations[1].duration_since(captures[0]).as_secs_f64() * 1000.0,
                "first_waiting_ms": steps.iter().position(|step| step.expected == HudText::Scene(Situation::Waiting)).map(|index| observations[index].duration_since(captures[0]).as_secs_f64() * 1000.0),
                "one_in_flight": true,
            })
        );
    }
}
