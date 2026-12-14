//! Bardwidth v0.20.2 | Musical continuity, fresh recordings and delayed playback regressions.

use super::*;

fn session() -> (tempfile::TempDir, Session) {
    let directory = tempfile::tempdir().unwrap();
    let session = Session::load(&directory.path().join("library.json"));
    (directory, session)
}

fn local(id: &str, artist: &str, genre: &str, energy: u8, mood: Mood) -> Track {
    Track {
        id: id.into(),
        title: format!("Track {id}"),
        artist: artist.into(),
        genre: genre.into(),
        energy,
        mood_override: Some(mood),
        duration_secs: 180.,
        path: PathBuf::from(format!("/music/{id}.flac")),
        ..Track::default()
    }
}

fn online(id: &str) -> Track {
    Track::from_link(
        &format!("https://music.youtube.com/watch?v={id}"),
        &format!("Discovered song {id}"),
        "Example artist",
        "Ambient",
        0,
    )
    .unwrap()
}

fn pending_song(song: &Track) -> (Online, mpsc::Sender<Result<youtube::Clip, Failure>>) {
    let (sender, result) = mpsc::channel();
    (
        Online {
            id: song.id.clone(),
            state: OnlineState::Fetching(result),
            cancel: Arc::new(AtomicBool::new(false)),
            start: None,
        },
        sender,
    )
}

fn current_waiting(session: &mut Session) -> SceneTransition {
    session.update_scene_focus(Some(Window { handle: 1, pid: 9 }), None);
    session.view.scene = Some(Situation::Waiting);
    session.set_scene_music(
        Some(Situation::Waiting),
        Situation::Waiting.default_rule(GameGenre::Moba),
    );
    let now = Instant::now();
    session
        .scene_tracker
        .observe_text_at(now, now, HudText::Scene(Situation::Waiting));
    session.scene_tracker.update_after_capture(
        now,
        None,
        Some(None),
        None,
        crate::scenes::CaptureState::Fresh,
    );
    session.scene_transition().unwrap()
}

fn sustain_music_reading(
    session: &mut Session,
    scene: Situation,
    evidence: Evidence,
    seconds: u64,
) {
    let now = Instant::now();
    session.continuity_window = session.scene_window;
    let recent_staging = session.match_staging_seen.is_some();
    for second in 0..=seconds {
        session.music_continuity.observe(
            scene,
            session.desired_music(),
            evidence,
            recent_staging,
            now - Duration::from_secs(seconds - second),
        );
    }
}

fn fresh_local_scene(session: &mut Session, scene: Situation, baseline: bool) -> Evidence {
    let now = Instant::now();
    let signal = GameSignal {
        situation: scene,
        observed_at: now,
        expires_at: now + Duration::from_secs(2),
    };
    session
        .scene_tracker
        .observe_game_baseline(now, baseline.then_some(signal));
    session
        .scene_tracker
        .observe_game_signal(now, (!baseline).then_some(signal));
    let detection = session
        .scene_tracker
        .update_after_capture(now, None, None, None, CaptureState::Missing)
        .unwrap();
    assert_eq!(detection.situation, scene);
    session.view.scene = Some(scene);
    session.set_scene_music(Some(scene), scene.default_rule(GameGenre::Moba));
    detection.evidence
}

#[test]
fn verbose_logging_can_follow_a_playing_song_without_resetting_music_or_capture() {
    let (directory, mut session) = session();
    let current = local(
        "current-private",
        "First composer",
        "Ambient",
        0,
        Mood::Ambient,
    );
    let combat = local(
        "combat-private",
        "Second composer",
        "Battle",
        2,
        Mood::Tense,
    );
    let db = Arc::make_mut(&mut session.view.db);
    db.set_mode(SourceMode::Personal);
    db.merge(vec![current.clone(), combat.clone()]);
    session.update_scene_focus(
        Some(Window {
            handle: 51,
            pid: 501,
        }),
        None,
    );
    session.view.scene = Some(Situation::Traversal);
    session.track_started(&current, TrackStart::default());
    let evidence = fresh_local_scene(&mut session, Situation::Combat, false);
    sustain_music_reading(&mut session, Situation::Combat, evidence, 1);
    session.view.elapsed = 12.0;
    session.view.listened = 12.0;
    session.view.auto_queue = vec![combat.id.clone()];
    session.view.message = "Existing playback message".into();
    session.reselect = false;
    let capture_epoch = session.scene_content_epoch;
    let level_since = session.level_since;
    let songs = session.view.db.songs.clone();
    let tracks_started = session.view.tracks_started;

    session.handle(Command::VerboseLogging(true));
    assert!(session.view.db.verbose_logging);
    assert_eq!(session.view.current.as_deref(), Some(current.id.as_str()));
    assert_eq!(session.view.elapsed, 12.0);
    assert_eq!(session.view.auto_queue, [combat.id]);
    assert_eq!(session.view.message, "Existing playback message");
    assert_eq!(session.scene_content_epoch, capture_epoch);
    assert_eq!(session.level_since, level_since);
    assert_eq!(session.view.tracks_started, tracks_started);
    assert!(!session.reselect);
    assert!(Arc::ptr_eq(&songs, &session.view.db.songs));
    assert!(
        session
            .scene_transition_request(Some(evidence), Instant::now())
            .is_none()
    );
    assert_eq!(
        session.view.adaptive_response,
        AdaptiveStatus::HoldingPhrase
    );
    let detail = session.view.diagnostic_detail.as_ref().unwrap();
    assert!(detail.evidence_fresh);
    assert!(detail.current_fit.is_some());
    assert!(detail.candidate.is_none());
    assert_eq!(detail.timing.unwrap().minimum_listening_ms, 25_000);
    assert!(detail.timing.unwrap().confirmed_for_ms >= 1000);
    session.view.diagnostic_events = session.diagnostics.observe(&session.view);
    session.view.verbose_diagnostics = session.diagnostics.verbose_snapshot();
    let report: serde_json::Value =
        serde_json::from_str(&crate::diagnostics::report(&session.view)).unwrap();
    assert_eq!(report["verbose_logging"]["retained_events"], 1);
    assert_eq!(
        report["verbose_logging"]["events"][0]["status"],
        "HoldingPhrase"
    );
    session.requested = true;
    assert!(
        session
            .scene_transition_request(Some(evidence), Instant::now())
            .is_none()
    );
    assert_eq!(
        session.view.diagnostic_detail.as_ref().unwrap().reason,
        AdaptiveStatus::ManualSong.label()
    );
    let path = directory.path().join("library.json");
    session.save(&path);
    assert!(Session::load(&path).view.db.verbose_logging);

    session.handle(Command::VerboseLogging(false));
    assert!(session.view.diagnostic_detail.is_none());
    let report: serde_json::Value =
        serde_json::from_str(&crate::diagnostics::report(&session.view)).unwrap();
    assert_eq!(report["verbose_logging"]["enabled"], false);
    assert_eq!(report["verbose_logging"]["retained_events"], 0);
    assert_eq!(session.view.current, Some(current.id));
    assert_eq!(session.view.elapsed, 12.0);
    assert_eq!(session.view.tracks_started, tracks_started);
}

#[test]
fn play_starts_fresh_and_only_explicit_resume_restarts_the_saved_song() {
    let (_directory, mut session) = session();
    let previous = online("previous001");
    let fresh = online("fresh000001");
    let db = Arc::make_mut(&mut session.view.db);
    db.set_mode(SourceMode::YouTube);
    db.liked_only = true;
    db.merge(vec![previous.clone(), fresh.clone()]);
    db.set_liked(&previous.id, true);
    db.set_liked(&fresh.id, true);
    db.played(&previous.id);
    db.resume = Some(ResumePlayback {
        track: previous.clone(),
        position: 47.0,
    });
    let (pending, _sender) = pending_song(&fresh);
    session.online = Some(pending);
    session.start_from_context();
    let pending = session.online.as_ref().unwrap();
    assert_eq!(pending.id, fresh.id);
    assert!(!pending.start.unwrap().requested);
    assert!(session.resume_seek.is_none());
    session.clear_online_start();
    let (pending, _previous_sender) = pending_song(&previous);
    session.online = Some(pending);
    session.handle(Command::ResumePrevious);
    assert_eq!(session.online.as_ref().unwrap().id, previous.id);
    assert!(session.online.as_ref().unwrap().start.unwrap().requested);
    assert_eq!(session.resume_seek, Some((previous.id, 47.0)));
}

#[test]
fn a_new_scene_can_choose_a_song_outside_the_displayed_shortlist() {
    let (_directory, mut session) = session();
    let current = local("playing-ambient", "One", "Ambient", 0, Mood::Ambient);
    let old_suggestion = local("suggested-ambient", "Two", "Ambient", 0, Mood::Ambient);
    let battle = local("battle", "Three", "Battle", 2, Mood::Tense);
    let db = Arc::make_mut(&mut session.view.db);
    db.set_mode(SourceMode::Personal);
    db.merge(vec![
        current.clone(),
        old_suggestion.clone(),
        battle.clone(),
    ]);
    session.view.current = Some(current.id);
    session.view.auto_queue = vec![old_suggestion.id];
    session.set_scene_music(
        Some(Situation::Combat),
        Situation::Combat.default_rule(GameGenre::Moba),
    );
    assert_eq!(session.pick().unwrap().id, battle.id);
    assert!(!session.view.auto_queue.contains(&battle.id));
}

#[test]
fn confirmed_waiting_fades_mid_song_and_repeated_stage_labels_do_not_restart_it() {
    let (_directory, mut session) = session();
    let current = local("action", "One", "Battle", 2, Mood::Tense);
    let calm = online("waiting0001");
    let db = Arc::make_mut(&mut session.view.db);
    db.set_mode(SourceMode::Both);
    db.liked_only = true;
    db.merge(vec![current.clone(), calm.clone()]);
    db.set_liked(&current.id, true);
    db.set_liked(&calm.id, true);
    session.view.current = Some(current.id);
    session.view.elapsed = 9.0;
    session.view.listened = 9.0;
    session.view.length = 240.0;
    let context = current_waiting(&mut session);
    sustain_music_reading(&mut session, Situation::Waiting, Evidence::Text, 2);
    let (pending, _sender) = pending_song(&calm);
    session.online = Some(pending);
    session.try_scene_transition(Some(Evidence::Text), Instant::now());
    let start = session.online.as_ref().unwrap().start.unwrap();
    assert_eq!(start.scene, Some(context));
    assert_eq!(start.fade, session.view.db.fade);
    assert!(start.automatic && !start.requested);
    session.clear_online_start();
    session.track_started(&calm, start);
    assert_eq!(session.view.automatic_transitions, 1);
    session.view.scene = Some(Situation::ReadyCheck);
    session.set_scene_music(
        Some(Situation::ReadyCheck),
        Situation::ReadyCheck.default_rule(GameGenre::Moba),
    );
    assert!(!session.starts_new_match_phase(session.scene_transition().unwrap()));
}

#[test]
fn the_first_gameplay_after_loading_can_fade_from_a_motion_baseline() {
    let (_directory, mut session) = session();
    let calm = local("loading", "One", "Ambient", 0, Mood::Ambient);
    let mut gameplay = online("gameplay001");
    gameplay.energy = 1;
    gameplay.mood_override = Some(Mood::Any);
    let db = Arc::make_mut(&mut session.view.db);
    db.set_mode(SourceMode::Both);
    db.liked_only = true;
    db.merge(vec![calm.clone(), gameplay.clone()]);
    db.set_liked(&calm.id, true);
    db.set_liked(&gameplay.id, true);
    session.view.current = Some(calm.id);
    let waiting = current_waiting(&mut session);
    session.track_context = Some(waiting);
    let now = Instant::now();
    session.match_staging_seen = Some(now - Duration::from_secs(1));
    session.update_scene_focus(Some(Window { handle: 2, pid: 10 }), None);
    session.view.scene = Some(Situation::Traversal);
    session.set_scene_music(
        Some(Situation::Traversal),
        Situation::Traversal.default_rule(GameGenre::Moba),
    );
    session.level_since = now - Duration::from_secs(1);
    session.view.elapsed = 8.0;
    session.view.listened = 8.0;
    session.scene_tracker.update_after_capture(
        now,
        None,
        Some(None),
        Some(Situation::Traversal),
        CaptureState::Fresh,
    );
    sustain_music_reading(&mut session, Situation::Traversal, Evidence::Motion, 1);
    let (pending, _sender) = pending_song(&gameplay);
    session.online = Some(pending);
    session.try_scene_transition(Some(Evidence::Motion), Instant::now());
    let start = session.online.as_ref().unwrap().start.unwrap();
    assert_eq!(start.fade, session.view.db.fade);
    assert_eq!(start.scene.unwrap().situation, Some(Situation::Traversal));
}

#[test]
fn a_missing_better_match_does_not_permanently_disable_scene_reselection() {
    let (_directory, mut session) = session();
    let current = local("quiet", "One", "Ambient", 0, Mood::Ambient);
    let mut battle = online("battle00001");
    battle.energy = 2;
    battle.mood_override = Some(Mood::Tense);
    let db = Arc::make_mut(&mut session.view.db);
    db.set_mode(SourceMode::Both);
    db.liked_only = true;
    db.merge(vec![current.clone()]);
    db.set_liked(&current.id, true);
    session.view.current = Some(current.id);
    session.update_scene_focus(Some(Window { handle: 2, pid: 10 }), None);
    session.view.scene = Some(Situation::Combat);
    session.set_scene_music(
        Some(Situation::Combat),
        Situation::Combat.default_rule(GameGenre::Moba),
    );
    session.view.elapsed = 30.0;
    session.view.listened = 30.0;
    confirm_text_scene(&mut session, Situation::Combat);
    sustain_music_reading(&mut session, Situation::Combat, Evidence::Text, 1);
    session.try_scene_transition(Some(Evidence::Text), Instant::now());
    assert_eq!(session.view.adaptive_response, AdaptiveStatus::FindingMatch);
    let db = Arc::make_mut(&mut session.view.db);
    db.merge(vec![battle.clone()]);
    db.set_liked(&battle.id, true);
    let (pending, _sender) = pending_song(&battle);
    session.online = Some(pending);
    session.try_scene_transition(Some(Evidence::Text), Instant::now());
    assert_eq!(session.online.as_ref().unwrap().id, battle.id);
    assert!(session.online.as_ref().unwrap().start.is_some());
}

#[test]
fn optional_local_and_device_pending_starts_are_cancelled_after_capture_loss() {
    let (_directory, mut session) = session();
    let current = local("playing", "One", "Ambient", 0, Mood::Ambient);
    let incoming = local("combat-local", "Two", "Battle", 2, Mood::Tense);
    let db = Arc::make_mut(&mut session.view.db);
    db.set_mode(SourceMode::Personal);
    db.merge(vec![current.clone(), incoming.clone()]);
    session.view.current = Some(current.id.clone());
    session.update_scene_focus(Some(Window { handle: 4, pid: 40 }), None);
    session.view.scene = Some(Situation::Combat);
    session.set_scene_music(
        Some(Situation::Combat),
        Situation::Combat.default_rule(GameGenre::Moba),
    );
    confirm_text_scene(&mut session, Situation::Combat);
    let context = session.scene_transition().unwrap();
    assert!(session.scene_start_still_fits(context, &incoming));
    let start = TrackStart {
        scene: Some(context),
        fade: 0.75,
        automatic: true,
        ..TrackStart::default()
    };
    let cancel = Arc::new(AtomicBool::new(false));
    let (_sender, result) = mpsc::channel();
    session.local_preparation = Some(LocalPreparation {
        id: incoming.id.clone(),
        start,
        result,
        cancel: cancel.clone(),
    });
    session.pending_start = Some((incoming, start));
    session.view.pending_playback = true;
    let now = Instant::now();
    let held =
        session
            .scene_tracker
            .update_after_capture(now, None, None, None, CaptureState::Missing);
    assert_eq!(held.unwrap().evidence, Evidence::Held);
    session.cancel_stale_scene_starts();
    assert!(cancel.load(Ordering::Relaxed));
    assert!(session.local_preparation.is_none());
    assert!(session.pending_start.is_none());
    assert!(!session.view.pending_playback);
    assert_eq!(session.view.current, Some(current.id));
}

#[test]
fn response_prefetch_respects_disabled_automatic_queue() {
    let (_directory, mut session) = session();
    let current = local("playing", "One", "Ambient", 0, Mood::Ambient);
    let mut battle = online("reserve0001");
    battle.energy = 2;
    let db = Arc::make_mut(&mut session.view.db);
    db.set_mode(SourceMode::Both);
    db.merge(vec![current.clone(), battle]);
    db.auto_queue = false;
    session.view.current = Some(current.id);
    assert!(session.prefetch_response_candidate().is_none());
}

#[test]
fn match_staging_prepares_the_gameplay_baseline_before_the_match_starts() {
    let (_directory, mut session) = session();
    let current = local("current", "One", "Ambient", 0, Mood::Ambient);
    let waiting = online("waiting0002");
    let mut baseline = online("baseline001");
    baseline.energy = 1;
    baseline.mood_override = Some(Mood::Any);
    let mut combat = online("battle00002");
    combat.energy = 2;
    combat.mood_override = Some(Mood::Tense);
    let db = Arc::make_mut(&mut session.view.db);
    db.set_mode(SourceMode::Both);
    db.liked_only = true;
    for song in [&current, &waiting, &baseline, &combat] {
        db.merge(vec![song.clone()]);
        db.set_liked(&song.id, true);
    }
    session.view.current = Some(current.id);
    session.scene_genre = GameGenre::Moba;
    session.set_scene_music(
        Some(Situation::Waiting),
        Situation::Waiting.default_rule(GameGenre::Moba),
    );
    assert_eq!(session.pick().unwrap().id, waiting.id);
    assert_eq!(
        session.prefetch_response_candidate().unwrap().id,
        baseline.id
    );

    session.scene_profile = Some("league of legends.exe".into());
    Arc::make_mut(&mut Arc::make_mut(&mut session.view.db).profiles)
        .entry("league of legends.exe".into())
        .or_default()
        .profile
        .rules
        .insert(
            Situation::Traversal,
            SituationRule {
                energy: 2,
                mood: Mood::Tense,
            },
        );
    assert_eq!(session.prefetch_response_candidate().unwrap().id, combat.id);
}

#[test]
fn a_scene_change_during_initial_buffering_reselects_without_another_play_click() {
    let (_directory, mut session) = session();
    let quiet = online("quiet000001");
    let mut combat = online("combat00001");
    combat.energy = 2;
    combat.mood_override = Some(Mood::Tense);
    let db = Arc::make_mut(&mut session.view.db);
    db.set_mode(SourceMode::YouTube);
    db.liked_only = true;
    db.merge(vec![quiet.clone(), combat.clone()]);
    db.set_liked(&quiet.id, true);
    db.set_liked(&combat.id, true);
    let (mut first, _quiet_sender) = pending_song(&quiet);
    let cancelled = first.cancel.clone();
    first.start = Some(TrackStart::default());
    let (second, _combat_sender) = pending_song(&combat);
    session.online = Some(first);
    session.lookahead = Some(second);
    session.set_scene_music(
        Some(Situation::Combat),
        Situation::Combat.default_rule(GameGenre::Moba),
    );
    session.view.paused = true;
    session.collect_online();
    assert!(!cancelled.load(Ordering::Relaxed));
    assert_eq!(session.online.as_ref().unwrap().id, quiet.id);

    session.view.paused = false;
    session.collect_online();
    assert!(cancelled.load(Ordering::Relaxed));
    assert_eq!(session.online.as_ref().unwrap().id, combat.id);
    assert!(session.online.as_ref().unwrap().start.is_some());
    assert!(session.view.pending_playback);
    assert!(session.view.current.is_none());
}

#[test]
fn a_scene_change_cancels_old_automatic_local_analysis_without_waiting_for_it() {
    let (_directory, mut session) = session();
    let quiet = local("old-quiet", "One", "Ambient", 0, Mood::Ambient);
    let mut combat = online("combat00003");
    combat.energy = 2;
    combat.mood_override = Some(Mood::Tense);
    let db = Arc::make_mut(&mut session.view.db);
    db.set_mode(SourceMode::Both);
    db.liked_only = true;
    db.merge(vec![quiet.clone(), combat.clone()]);
    db.set_liked(&quiet.id, true);
    db.set_liked(&combat.id, true);
    let cancelled = Arc::new(AtomicBool::new(false));
    let (_quiet_sender, result) = mpsc::channel();
    session.local_preparation = Some(LocalPreparation {
        id: quiet.id,
        start: TrackStart::default(),
        result,
        cancel: cancelled.clone(),
    });
    session.view.pending_playback = true;
    let (ready, _combat_sender) = pending_song(&combat);
    session.online = Some(ready);
    session.set_scene_music(
        Some(Situation::Combat),
        Situation::Combat.default_rule(GameGenre::Moba),
    );
    session.cancel_stale_scene_starts();
    assert!(cancelled.load(Ordering::Relaxed));
    assert!(session.local_preparation.is_none());
    assert_eq!(session.online.as_ref().unwrap().id, combat.id);
    assert!(session.online.as_ref().unwrap().start.is_some());
    assert!(session.view.pending_playback);
    assert!(session.view.current.is_none());
}

#[test]
fn local_match_entry_is_quick_but_combat_and_respawn_sequences_keep_musical_phrases() {
    let (_directory, mut session) = session();
    let current = local("desktop", "One", "Ambient", 0, Mood::Ambient);
    let mut gameplay = online("gameplay002");
    gameplay.energy = 1;
    gameplay.mood_override = Some(Mood::Any);
    let mut combat = online("combat00002");
    combat.energy = 2;
    combat.mood_override = Some(Mood::Tense);
    let mut death = online("death000001");
    death.energy = 0;
    death.mood_override = Some(Mood::Somber);
    let db = Arc::make_mut(&mut session.view.db);
    db.set_mode(SourceMode::Both);
    db.liked_only = true;
    for song in [&current, &gameplay, &combat, &death] {
        db.merge(vec![song.clone()]);
        db.set_liked(&song.id, true);
    }
    session.view.current = Some(current.id);
    session.update_scene_focus(
        Some(Window {
            handle: 20,
            pid: 200,
        }),
        None,
    );
    session.scene_genre = GameGenre::Moba;
    session.view.length = 240.0;

    let evidence = fresh_local_scene(&mut session, Situation::Traversal, true);
    sustain_music_reading(&mut session, Situation::Traversal, evidence, 1);
    session.view.elapsed = 8.0;
    session.view.listened = 8.0;
    let (pending, _gameplay_sender) = pending_song(&gameplay);
    session.online = Some(pending);
    session.try_scene_transition(Some(evidence), Instant::now());
    let entry = session
        .online
        .as_ref()
        .unwrap()
        .start
        .expect("The first match enters promptly");
    assert_eq!(entry.fade, session.view.db.fade);
    session.clear_online_start();
    session.track_started(&gameplay, entry);

    let evidence = fresh_local_scene(&mut session, Situation::Combat, false);
    sustain_music_reading(&mut session, Situation::Combat, evidence, 1);
    let (pending, _combat_sender) = pending_song(&combat);
    session.online = Some(pending);
    session.view.elapsed = 2.0;
    session.view.listened = 2.0;
    session.try_scene_transition(Some(evidence), Instant::now());
    assert_eq!(
        session.view.adaptive_response,
        AdaptiveStatus::HoldingPhrase
    );
    assert!(session.online.as_ref().unwrap().start.is_none());
    assert_eq!(session.view.current, Some(gameplay.id.clone()));

    session.view.elapsed = 25.0;

    session.view.listened = 25.0;
    session.try_scene_transition(Some(evidence), Instant::now());
    let pressure = session
        .online
        .as_ref()
        .unwrap()
        .start
        .expect("Sustained pressure can change the song before its end");
    assert_eq!(pressure.fade, session.view.db.fade);
    session.clear_online_start();
    session.track_started(&combat, pressure);
    assert_eq!(session.view.automatic_transitions, 2);

    for (scene, elapsed, baseline, song) in [
        (Situation::Death, 2.0, false, &death),
        (Situation::Respawning, 5.0, false, &death),
        (Situation::Recovery, 8.0, false, &gameplay),
        (Situation::Traversal, 12.0, true, &gameplay),
        (Situation::Combat, 14.0, false, &combat),
    ] {
        let evidence = fresh_local_scene(&mut session, scene, baseline);
        sustain_music_reading(&mut session, scene, evidence, 1);
        session.view.elapsed = elapsed;
        session.view.listened = elapsed;
        let (pending, _sender) = pending_song(song);
        session.online = Some(pending);
        session.try_scene_transition(Some(evidence), Instant::now());
        assert_eq!(
            session.view.adaptive_response,
            if scene == Situation::Combat {
                AdaptiveStatus::CurrentFits
            } else {
                AdaptiveStatus::HoldingPhrase
            },
            "{scene:?}"
        );
        assert!(session.online.as_ref().unwrap().start.is_none());
        assert!(!session.starts_new_match_phase(session.scene_transition().unwrap()));
        assert_eq!(session.view.current, Some(combat.id.clone()));
        assert_eq!(session.view.automatic_transitions, 2);
    }
}

#[test]
fn the_reported_mayhem_sequence_preserves_phrases_and_changes_for_sustained_events() {
    let (_directory, mut session) = session();
    let playing = local(
        "initial-traversal",
        "Initial composer",
        "Exploration",
        1,
        Mood::Any,
    );
    let mut songs = vec![playing.clone()];
    for index in 0..6 {
        songs.push(local(
            &format!("fight-{index}"),
            &format!("Battle composer {index}"),
            "Battle",
            2,
            Mood::Tense,
        ));
        songs.push(local(
            &format!("travel-{index}"),
            &format!("Travel composer {index}"),
            "Exploration",
            1,
            Mood::Any,
        ));
        songs.push(local(
            &format!("rest-{index}"),
            &format!("Rest composer {index}"),
            "Ambient",
            0,
            Mood::Ambient,
        ));
    }
    let db = Arc::make_mut(&mut session.view.db);
    db.set_mode(SourceMode::Personal);
    db.merge(songs);
    session.update_scene_focus(
        Some(Window {
            handle: 31,
            pid: 301,
        }),
        None,
    );
    session.view.scene = Some(Situation::Traversal);
    session.set_scene_music(
        Some(Situation::Traversal),
        Situation::Traversal.default_rule(GameGenre::Moba),
    );
    session.track_started(&playing, TrackStart::default());
    let origin = Instant::now();
    let mut last_start = 491_u64;
    let mut starts = Vec::new();
    let mut recordings = BTreeSet::from([session
        .view
        .db
        .recording_key(&playing.id)
        .unwrap()
        .to_owned()]);
    // Scene changes from the submitted match, retaining the final cue within each second.
    let observations = [
        (521, Situation::Traversal),
        (527, Situation::Combat),
        (529, Situation::Traversal),
        (532, Situation::Combat),
        (535, Situation::Traversal),
        (543, Situation::Combat),
        (544, Situation::Traversal),
        (546, Situation::Combat),
        (547, Situation::Traversal),
        (567, Situation::Combat),
        (568, Situation::Traversal),
        (581, Situation::Combat),
        (584, Situation::Traversal),
        (601, Situation::Combat),
        (602, Situation::Traversal),
        (603, Situation::Combat),
        (604, Situation::LowHealth),
        (625, Situation::Death),
        (626, Situation::Respawning),
        (651, Situation::Recovery),
        (653, Situation::Traversal),
        (661, Situation::Combat),
        (662, Situation::Traversal),
        (685, Situation::Combat),
        (686, Situation::Traversal),
        (688, Situation::Combat),
        (696, Situation::Traversal),
        (700, Situation::Combat),
        (702, Situation::Respawning),
        (707, Situation::Recovery),
        (709, Situation::Traversal),
        (726, Situation::Combat),
        (728, Situation::Traversal),
    ];
    for second in 521..=750 {
        let scene = observations
            .iter()
            .rev()
            .find(|(at, _)| *at <= second)
            .unwrap()
            .1;
        let now = origin + Duration::from_secs(second - 521);
        let signal = GameSignal {
            situation: scene,
            observed_at: now,
            expires_at: now + Duration::from_secs(2),
        };
        let baseline = scene == Situation::Traversal;
        session
            .scene_tracker
            .observe_game_baseline(now, baseline.then_some(signal));
        session
            .scene_tracker
            .observe_game_signal(now, (!baseline).then_some(signal));
        let detection = session
            .scene_tracker
            .update_after_capture(now, None, None, None, CaptureState::Missing)
            .unwrap();
        assert_eq!(detection.situation, scene);
        session.view.scene = Some(scene);
        session.set_scene_music(Some(scene), scene.default_rule(GameGenre::Moba));
        session.view.elapsed = (second - last_start) as f32;
        session.view.listened = (second - last_start) as f32;
        if let Some((song, start)) = session.scene_transition_request(Some(detection.evidence), now)
        {
            assert!(second - last_start >= 25);
            if scene == Situation::Respawning {
                assert!(second - last_start >= 45);
            }
            assert_eq!(start.fade, session.view.db.fade);
            assert!(recordings.insert(session.view.db.recording_key(&song.id).unwrap().to_owned()));
            // This is the same completion handoff used by local and online audio playback.
            session.track_started(&song, start);
            last_start = second;
            starts.push((second, scene));
        }
    }
    assert_eq!(
        starts,
        vec![
            (528, Situation::Combat),
            (636, Situation::Respawning),
            (689, Situation::Combat)
        ]
    );
    assert_eq!(session.view.tracks_started, 4);
    assert_eq!(session.view.automatic_transitions, 3);
}

#[test]
fn seeking_after_a_long_pause_cannot_satisfy_actual_listening_residence() {
    for paused_seconds in [0, 3600] {
        let (_directory, mut session) = session();
        let current = local("new-song", "First", "Ambient", 0, Mood::Ambient);
        let combat = local("combat-song", "Second", "Battle", 2, Mood::Tense);
        let db = Arc::make_mut(&mut session.view.db);
        db.set_mode(SourceMode::Personal);
        db.merge(vec![current.clone(), combat.clone()]);
        session.update_scene_focus(
            Some(Window {
                handle: 28,
                pid: 280,
            }),
            None,
        );
        session.view.scene = Some(Situation::Traversal);
        session.set_scene_music(
            Some(Situation::Traversal),
            Situation::Traversal.default_rule(GameGenre::Moba),
        );
        session.track_started(&current, TrackStart::default());
        session.view.elapsed = 2.0;
        session.view.listened = 2.0;
        session.view.paused = true;
        let resumed_at = Instant::now() + Duration::from_secs(paused_seconds);
        session.view.elapsed = 120.0;
        session.view.paused = false;
        for now in [resumed_at - Duration::from_secs(1), resumed_at] {
            session.scene_tracker.observe_game_signal(
                now,
                Some(GameSignal {
                    situation: Situation::Combat,
                    observed_at: now,
                    expires_at: now + Duration::from_secs(2),
                }),
            );
            let detection = session
                .scene_tracker
                .update_after_capture(now, None, None, None, CaptureState::Missing)
                .unwrap();
            session.view.scene = Some(detection.situation);
            session.set_scene_music(
                Some(detection.situation),
                detection.situation.default_rule(GameGenre::Moba),
            );
            session.observe_music_continuity(Some(detection.evidence), now);
        }

        assert!(
            session
                .scene_transition_request(Some(Evidence::GameData), resumed_at)
                .is_none()
        );
        assert_eq!(
            session.view.adaptive_response,
            AdaptiveStatus::HoldingPhrase
        );
        assert_eq!(session.view.current.as_deref(), Some(current.id.as_str()));
        assert_eq!(session.view.elapsed, 120.0);
        assert_eq!(session.view.listened, 2.0);

        session.view.listened = 25.0;
        let (selected, _) = session
            .scene_transition_request(Some(Evidence::GameData), resumed_at)
            .expect("Actual listening can satisfy the unchanged residence floor");
        assert_eq!(selected.id, combat.id);
    }
}

#[test]
fn semantic_evidence_reset_requires_fresh_confirmation_without_rearming_match_entry() {
    let (_directory, mut session) = session();
    let current = local("current-calm", "One", "Ambient", 0, Mood::Ambient);
    let combat = local("new-combat", "Two", "Battle", 2, Mood::Tense);
    let db = Arc::make_mut(&mut session.view.db);
    db.set_mode(SourceMode::Personal);
    db.merge(vec![current.clone(), combat.clone()]);
    session.update_scene_focus(
        Some(Window {
            handle: 30,
            pid: 300,
        }),
        None,
    );
    session.view.scene = Some(Situation::Traversal);
    session.track_started(&current, TrackStart::default());
    session.view.elapsed = 120.0;
    session.view.listened = 30.0;
    let evidence = fresh_local_scene(&mut session, Situation::Combat, false);
    sustain_music_reading(&mut session, Situation::Combat, evidence, 1);
    let context = session.scene_transition().unwrap();
    assert!(!session.starts_new_match_phase(context));
    let response =
        adaptive_music::response(Situation::Combat, evidence, false, session.view.db.fade).unwrap();
    assert!(
        session
            .music_continuity
            .waiting(
                Detection {
                    situation: Situation::Combat,
                    evidence
                },
                context.rule,
                response,
                session.view.listened,
                Instant::now(),
            )
            .is_none()
    );

    session.handle(Command::FixedIntensity(
        "league of legends.exe".into(),
        None,
    ));
    assert!(
        session
            .scene_tracker
            .current_observation(Instant::now())
            .is_none()
    );
    let evidence = fresh_local_scene(&mut session, Situation::Combat, false);
    assert!(
        session
            .scene_transition_request(Some(evidence), Instant::now())
            .is_none()
    );
    assert_eq!(session.view.adaptive_response, AdaptiveStatus::Confirming);
    assert!(!session.starts_new_match_phase(session.scene_transition().unwrap()));
    assert_eq!(session.view.current.as_deref(), Some(current.id.as_str()));
    assert_eq!(session.view.listened, 30.0);

    let (selected, _) = session
        .scene_transition_request(Some(evidence), Instant::now() + Duration::from_secs(1))
        .expect("Freshly reacquired evidence can confirm without a new phase exception");
    assert_eq!(selected.id, combat.id);
}

#[test]
fn an_already_fitting_song_does_not_search_for_an_unneeded_scene_change() {
    let (_directory, mut session) = session();
    let current = local("current-combat", "One", "Battle", 2, Mood::Tense);
    let db = Arc::make_mut(&mut session.view.db);
    db.set_mode(SourceMode::Personal);
    db.verbose_logging = true;
    db.merge(vec![current.clone()]);
    session.update_scene_focus(
        Some(Window {
            handle: 29,
            pid: 290,
        }),
        None,
    );
    session.view.scene = Some(Situation::Combat);
    session.set_scene_music(
        Some(Situation::Combat),
        Situation::Combat.default_rule(GameGenre::Moba),
    );
    session.track_started(&current, TrackStart::default());
    let evidence = fresh_local_scene(&mut session, Situation::Combat, false);
    sustain_music_reading(&mut session, Situation::Combat, evidence, 1);
    assert!(session.pick().is_none());

    assert!(
        session
            .scene_transition_request(Some(evidence), Instant::now())
            .is_none()
    );
    assert_eq!(session.view.adaptive_response, AdaptiveStatus::CurrentFits);
    assert_eq!(session.context_discovery_attempts, 0);
    assert!(session.discovery.is_none());
    assert!(session.transition_attempt_at.is_none());
    let detail = session.view.diagnostic_detail.as_ref().unwrap();
    assert!(detail.candidate.is_none());
    assert_eq!(detail.reason, AdaptiveStatus::CurrentFits.label());
}

#[test]
fn an_exact_current_fit_keeps_the_genuine_match_phase_entry_exception() {
    let (_directory, mut session) = session();
    let current = local("desktop-calm", "One", "Ambient", 0, Mood::Ambient);
    let next = local("queue-calm", "Two", "Ambient", 0, Mood::Ambient);
    let db = Arc::make_mut(&mut session.view.db);
    db.set_mode(SourceMode::Personal);
    db.merge(vec![current.clone(), next.clone()]);
    session.track_started(&current, TrackStart::default());
    current_waiting(&mut session);
    sustain_music_reading(&mut session, Situation::Waiting, Evidence::Text, 2);
    session.view.elapsed = 9.0;
    session.view.listened = 9.0;
    let context = session.scene_transition().unwrap();
    assert!(session.current_phrase_fits(context));
    assert!(session.starts_new_match_phase(context));

    let (selected, start) = session
        .scene_transition_request(Some(Evidence::Text), Instant::now())
        .expect("A genuine new phase retains its entry handoff");
    assert_eq!(selected.id, next.id);
    assert_eq!(start.scene, Some(context));
    assert_eq!(start.fade, session.view.db.fade);
}

#[test]
fn delayed_scene_buffers_cannot_interrupt_a_newly_started_track() {
    let (_directory, mut session) = session();
    let current = local("old-current", "First", "Ambient", 0, Mood::Ambient);
    let replacement = local("new-current", "Second", "Ambient", 0, Mood::Ambient);
    let incoming = local("late-local", "Third", "Battle", 2, Mood::Tense);
    let mut streamed = online("latebuffer1");
    streamed.energy = 2;
    streamed.mood_override = Some(Mood::Tense);
    let db = Arc::make_mut(&mut session.view.db);
    db.set_mode(SourceMode::Both);
    db.liked_only = true;
    for song in [&current, &replacement, &incoming, &streamed] {
        db.merge(vec![song.clone()]);
        db.set_liked(&song.id, true);
    }
    session.view.current = Some(current.id);
    session.update_scene_focus(
        Some(Window {
            handle: 33,
            pid: 303,
        }),
        None,
    );
    fresh_local_scene(&mut session, Situation::Combat, false);
    let old_context = session.scene_transition().unwrap();
    let start = TrackStart {
        scene: Some(old_context),
        fade: 4.0,
        automatic: true,
        ..TrackStart::default()
    };
    let cancel = Arc::new(AtomicBool::new(false));
    let (_sender, result) = mpsc::channel();
    session.local_preparation = Some(LocalPreparation {
        id: incoming.id.clone(),
        start,
        result,
        cancel: cancel.clone(),
    });
    session.pending_start = Some((incoming.clone(), start));
    let (mut task, _stream_sender) = pending_song(&streamed);
    task.start = Some(start);
    session.online = Some(task);
    session.track_started(&replacement, TrackStart::default());
    assert!(session.scene_start_still_fits(session.scene_transition().unwrap(), &incoming));
    assert!(!session.scene_start_still_fits(old_context, &incoming));
    session.cancel_stale_scene_starts();
    session.collect_online();
    assert!(cancel.load(Ordering::Relaxed));
    assert!(session.local_preparation.is_none());
    assert!(session.pending_start.is_none());
    assert!(session.online.is_none());
    assert_eq!(session.view.current, Some(replacement.id));
    assert_eq!(session.view.tracks_started, 1);
}

#[test]
fn late_audio_fingerprints_cannot_reintroduce_recent_recordings_during_a_song() {
    for buffered in 0..3 {
        let (_directory, mut session) = session();
        let current = local("quiet-playing", "Current", "Ambient", 0, Mood::Ambient);
        let heard = local("recent-battle", "Earlier", "Battle", 2, Mood::Tense);
        let mut incoming = if buffered == 0 {
            local("late-copy", "Unrecognized", "Battle", 2, Mood::Tense)
        } else {
            online("latecopy001")
        };
        incoming.energy = 2;
        incoming.mood_override = Some(Mood::Tense);
        let analysis: crate::audio_analysis::Analysis = serde_json::from_value(serde_json::json!({
            "level": crate::audio::AudioLevel::default(),
            "recording": {"version": 1, "words": (0..240_u32).map(|index| index.wrapping_mul(1_234_567)).collect::<Vec<_>>(), "duration": 180.0}
        })).unwrap();
        let db = Arc::make_mut(&mut session.view.db);
        db.set_mode(SourceMode::Both);
        db.merge(vec![current.clone(), heard.clone(), incoming.clone()]);
        db.record_analysis(&heard.id, analysis.clone());
        db.played(&heard.id);
        db.played(&current.id);
        session.view.current = Some(current.id.clone());
        session.update_scene_focus(
            Some(Window {
                handle: 34,
                pid: 304,
            }),
            None,
        );
        fresh_local_scene(&mut session, Situation::Combat, false);
        session.handle(Command::VerboseLogging(true));
        let context = session.scene_transition().unwrap();
        assert!(session.scene_start_still_fits(context, &incoming));
        let start = TrackStart {
            scene: Some(context),
            fade: 4.0,
            automatic: true,
            ..TrackStart::default()
        };
        if buffered == 0 {
            let (sender, result) = mpsc::channel();
            sender.send(Ok(analysis)).unwrap();
            session.local_preparation = Some(LocalPreparation {
                id: incoming.id.clone(),
                start,
                result,
                cancel: Arc::new(AtomicBool::new(false)),
            });
            session.collect_local();
            assert!(session.local_preparation.is_none());
        } else {
            let mut clip = youtube::Clip::from_bytes(
                include_bytes!("../tests/audio/aac-lc-flat.m4a").to_vec(),
            )
            .unwrap();
            clip.analysis = analysis;
            let (mut task, sender) = pending_song(&incoming);
            task.start = Some(start);
            if buffered == 1 {
                sender.send(Ok(clip)).unwrap();
            } else {
                task.state = OnlineState::Ready(Some(clip));
            }
            session.online = Some(task);
            session.collect_online();
            assert!(session.online.is_none());
        }
        assert!(session.view.db.recent_scene_repeat(&incoming));
        assert!(!session.automatic_repeat_blocked(&incoming));
        assert!(session.pending_start.is_none());
        assert!(session.audio.is_none());
        assert_eq!(session.view.current, Some(current.id));
        assert_eq!(session.view.tracks_started, 0);
        assert!(session.history.is_empty());
        session.view.diagnostic_detail = None;
        session.view.adaptive_response = AdaptiveStatus::HoldingPhrase;
        session.view.diagnostic_events = session.diagnostics.observe(&session.view);
        session.view.verbose_diagnostics = session.diagnostics.verbose_snapshot();
        let report: serde_json::Value =
            serde_json::from_str(&crate::diagnostics::report(&session.view)).unwrap();
        let rejection = &report["verbose_logging"]["events"][0]["deferred_rejections"][0];
        assert_eq!(rejection["candidate_recent_repeat"], true);
        assert_eq!(rejection["candidate_rejected"], true);
        assert_eq!(rejection["request_generation"], 0);
    }
}

#[test]
fn early_event_fades_keep_manual_song_and_play_next_priority() {
    let (_directory, mut session) = session();
    let current = local("chosen", "One", "Ambient", 0, Mood::Ambient);
    let next = online("manual00001");
    let db = Arc::make_mut(&mut session.view.db);
    db.set_mode(SourceMode::Both);
    db.merge(vec![current.clone(), next.clone()]);
    session.view.current = Some(current.id);
    session.view.elapsed = 30.0;
    current_waiting(&mut session);
    session.requested = true;
    session.try_scene_transition(Some(Evidence::Text), Instant::now());
    assert_eq!(session.view.adaptive_response, AdaptiveStatus::ManualSong);
    assert!(session.online.is_none());
    session.requested = false;
    Arc::make_mut(&mut session.view.db).queue(next.id, true);
    session.try_scene_transition(Some(Evidence::Text), Instant::now());
    assert_eq!(session.view.adaptive_response, AdaptiveStatus::ExplicitNext);
    assert!(session.online.is_none());
}

#[test]
fn automatic_local_preparation_obeys_queue_changes_and_explicit_play_keeps_priority() {
    for automatic in [true, false] {
        for change_mode in [true, false] {
            let (_directory, mut session) = session();
            let song = local("preparing", "One", "Ambient", 0, Mood::Ambient);
            Arc::make_mut(&mut session.view.db).merge(vec![song.clone()]);
            let cancel = Arc::new(AtomicBool::new(false));
            let (_sender, result) = mpsc::channel();
            session.local_preparation = Some(LocalPreparation {
                id: song.id,
                start: TrackStart {
                    automatic,
                    requested: !automatic,
                    ..TrackStart::default()
                },
                result,
                cancel: cancel.clone(),
            });
            session.view.preparing_local = Some(song.title);
            session.view.pending_playback = true;
            session.handle(if change_mode {
                Command::AutoQueueMode(AutoQueueMode::Related)
            } else {
                Command::AutoQueue(false)
            });
            assert_eq!(cancel.load(Ordering::Relaxed), automatic);
            assert_eq!(session.local_preparation.is_none(), automatic);
            assert_eq!(session.view.pending_playback, !automatic);
        }
    }
}

#[test]
fn removing_a_queued_local_song_cancels_its_preparation_before_it_can_start() {
    let (_directory, mut session) = session();
    let song = local("queued-local", "One", "Ambient", 0, Mood::Ambient);
    Arc::make_mut(&mut session.view.db).merge(vec![song.clone()]);
    session.handle(Command::Queue(song.id.clone(), true));
    let cancel = Arc::new(AtomicBool::new(false));
    let (_sender, result) = mpsc::channel();
    session.local_preparation = Some(LocalPreparation {
        id: song.id.clone(),
        start: TrackStart {
            requested: true,
            ..TrackStart::default()
        },
        result,
        cancel: cancel.clone(),
    });
    session.view.preparing_local = Some(song.title);
    session.view.pending_playback = true;
    session.handle(Command::Unqueue(song.id));
    assert!(cancel.load(Ordering::Relaxed));
    assert!(session.local_preparation.is_none());
    assert!(!session.view.pending_playback);
}

#[test]
fn restored_online_song_keeps_its_requested_origin_after_preparation() {
    let (_directory, mut session) = session();
    let mut song = online("resume00001");
    song.energy = 2;
    song.mood_override = Some(Mood::Energetic);
    let calmer = online("calmer00001");
    let db = Arc::make_mut(&mut session.view.db);
    db.set_mode(SourceMode::YouTube);
    db.merge(vec![song.clone(), calmer.clone()]);
    db.resume = Some(ResumePlayback {
        track: song.clone(),
        position: 0.,
    });
    let (task, _sender) = pending_song(&song);
    session.online = Some(task);

    assert!(session.view.db.requests.is_empty());
    assert!(session.resume_previous());
    let start = session.online.as_ref().unwrap().start.unwrap();
    assert!(start.requested);
    assert!(!start.automatic);
    assert!(session.audio.is_none());

    // Exercise the same completion handoff used after the audio device accepts a clip.
    session.clear_online_start();
    session.track_started(&song, start);
    assert!(session.requested);
    let waiting = current_waiting(&mut session);
    assert!(!session.scene_start_still_fits(waiting, &calmer));
    session.requested = false;
    assert!(session.scene_start_still_fits(waiting, &calmer));
}

#[test]
fn manual_online_selection_stays_distinct_from_an_automatic_startup_candidate() {
    for manual in [true, false] {
        let (_directory, mut session) = session();
        let mut song = online("choice00001");
        song.energy = 2;
        song.mood_override = Some(Mood::Energetic);
        let calmer = online("calmer00002");
        let db = Arc::make_mut(&mut session.view.db);
        db.set_mode(SourceMode::YouTube);
        db.merge(vec![song.clone()]);
        db.set_liked(&song.id, true);
        db.liked_only = true;
        db.refresh();
        let (task, _sender) = pending_song(&song);
        if manual {
            // A click can promote the second buffer without losing its origin.
            session.lookahead = Some(task);
            session.handle(Command::Play(song.id.clone()));
        } else {
            session.online = Some(task);
            session.start_with_context(None);
        }

        assert!(session.view.db.requests.is_empty());
        let pending = session.online.as_ref().unwrap();
        assert_eq!(pending.id, song.id);
        let start = pending.start.unwrap();
        assert_eq!(start.requested, manual);
        // Pressing Play to start automatic music also preserves explicit startup work.
        assert!(!start.automatic);
        assert!(session.audio.is_none());
        session.clear_online_start();
        session.track_started(&song, start);
        assert_eq!(session.requested, manual);

        let db = Arc::make_mut(&mut session.view.db);
        db.merge(vec![calmer.clone()]);
        db.set_liked(&calmer.id, true);
        let waiting = current_waiting(&mut session);
        assert_eq!(session.scene_start_still_fits(waiting, &calmer), !manual);
    }
}

#[test]
fn fresh_playback_can_discover_music_without_categories_or_saved_links() {
    let (_directory, mut session) = session();
    assert!(session.view.db.songs.is_empty());
    assert!(session.view.db.music_categories.is_empty());
    assert!(!session.view.db.surprise_me);
    assert!(session.view.db.auto_queue);
    assert!(session.can_discover());

    session.handle(Command::Mode(SourceMode::Personal));
    assert!(!session.can_discover());
    session.handle(Command::Mode(SourceMode::YouTube));
    assert!(session.can_discover());
    session.handle(Command::LikedOnly(true));
    assert!(!session.can_discover());
}

#[test]
fn league_starts_buffering_without_a_health_feed_or_hud_cue() {
    let (_directory, mut session) = session();
    let song = online("abcdefghijk");
    Arc::make_mut(&mut session.view.db).merge(vec![song.clone()]);
    let (_sender, result) = mpsc::channel();
    session.online = Some(Online {
        id: song.id.clone(),
        state: OnlineState::Fetching(result),
        cancel: Arc::new(AtomicBool::new(false)),
        start: None,
    });
    session.start_with_context(Some(StartContext {
        desktop: None,
        genre: GameGenre::Moba,
        tags: None,
        scene: None,
        name: "League of Legends".into(),
    }));
    assert_eq!(session.view.loading.as_deref(), Some(song.title.as_str()));
    assert!(session.online.as_ref().unwrap().start.is_some());
    assert_eq!(session.music_scene, Some(Situation::Traversal));
    assert!(session.scene_window.is_none());
    assert!(session.view.league_signal_ready.is_none());
    assert_eq!(session.view.game.as_deref(), Some("League of Legends"));
    let startup_music = session.desired_music();
    assert_eq!(session.resolve_scene(None, CaptureState::Missing), None);
    assert_eq!(session.desired_music(), startup_music);
}

#[test]
fn desktop_play_starts_with_the_reported_calm_context_without_waiting_for_game_cues() {
    let (_directory, mut session) = session();
    Arc::make_mut(&mut session.view.db).set_mode(SourceMode::Personal);
    let desktop = crate::desktop_context::classify(
        Some("winword.exe"),
        Some("Design.docx - Word"),
        false,
        None,
    );
    session.start_with_context(Some(StartContext {
        desktop: Some(desktop),
        genre: GameGenre::Auto,
        tags: None,
        scene: None,
        name: "Word".into(),
    }));
    assert_eq!(session.view.energy, 0);
    assert_eq!(session.view.mood, Mood::Ambient);
    assert_eq!(session.view.live_reading.activity, "Document work");
    assert_eq!(session.view.live_reading.energy, Some(0));
    assert!(session.music_scene.is_none());
    assert!(session.view.game.is_none());
    assert!(session.discovery.is_none());
}

#[test]
fn contextual_start_retries_other_tracks_with_a_finite_budget_and_keeps_the_error() {
    let (_directory, mut session) = session();
    let songs: Vec<_> = ["abcdefghij0", "abcdefghij1", "abcdefghij2", "abcdefghij3"]
        .into_iter()
        .map(online)
        .collect();
    Arc::make_mut(&mut session.view.db).merge(songs.clone());
    session.refill_auto_queue();
    let mut song = session.pick().unwrap().clone();
    let mut start = TrackStart {
        requested: false,
        queued_promotion: false,
        fade: 0.,
        startup_retries: MAX_START_RETRIES,
        scene: None,
        automatic: false,
    };
    for remaining in (0..MAX_START_RETRIES).rev() {
        let failed = song.id.clone();
        (song, start) = session
            .record_online_failure(&song, "Audio unavailable".into(), Some(start))
            .unwrap();
        assert_ne!(song.id, failed);
        assert_eq!(start.startup_retries, remaining);
        assert!(session.unavailable.contains(&failed));
    }
    assert!(
        session
            .record_online_failure(&song, "Could not decode this track".into(), Some(start))
            .is_none()
    );
    assert_eq!(session.unavailable.len(), 3);
    assert_eq!(session.view.playback_error, "Could not decode this track");
    assert!(session.view.loading.is_none());
    assert!(session.view.current.is_none());
    session.track_started(&songs[3], TrackStart::default());
    assert!(session.view.playback_error.is_empty());
}

#[test]
fn an_optional_prefetch_failure_keeps_current_playback_and_does_not_show_a_start_error() {
    let (_directory, mut session) = session();
    let current = local("playing", "Artist", "Ambient", 0, Mood::Ambient);
    let next = online("abcdefghijk");
    Arc::make_mut(&mut session.view.db).merge(vec![current.clone(), next.clone()]);
    session.view.current = Some(current.id.clone());
    session.view.elapsed = 35.;
    assert!(
        session
            .record_online_failure(&next, "Unavailable".into(), None)
            .is_none()
    );
    assert_eq!(session.view.current.as_ref(), Some(&current.id));
    assert_eq!(session.view.elapsed, 35.);
    assert!(session.view.playback_error.is_empty());
}

#[test]
fn related_queue_follows_the_playing_song_while_context_queue_follows_the_scene() {
    let (_directory, mut session) = session();
    let anchor = local("anchor", "Quiet Artist", "Jazz", 0, Mood::Ambient);
    let related = local("related", "Quiet Artist", "Jazz", 0, Mood::Ambient);
    let battle = local("battle", "Battle Artist", "Rock", 2, Mood::Epic);
    Arc::make_mut(&mut session.view.db).merge(vec![
        anchor.clone(),
        related.clone(),
        battle.clone(),
    ]);
    session.view.current = Some(anchor.id.clone());
    session.history.push_front(anchor.id);
    session.set_scene_music(
        Some(Situation::Boss),
        SituationRule {
            energy: 2,
            mood: Mood::Epic,
        },
    );
    session.refill_auto_queue();
    assert_eq!(session.view.auto_queue.first(), Some(&battle.id));
    assert_eq!(session.pick().map(|song| &song.id), Some(&battle.id));

    session.handle(Command::AutoQueueMode(AutoQueueMode::Related));
    session.refill_auto_queue();
    assert_eq!(session.view.auto_queue.first(), Some(&related.id));
    assert_eq!(session.pick().map(|song| &song.id), Some(&related.id));
    assert_eq!(session.view.energy, 2);
}

#[test]
fn generated_queue_preserves_manual_priority_and_disabling_it_leaves_only_requests() {
    let (_directory, mut session) = session();
    let songs: Vec<_> = (0..8)
        .map(|index| {
            local(
                &format!("song-{index}"),
                "Artist",
                "Ambient",
                0,
                Mood::Ambient,
            )
        })
        .collect();
    Arc::make_mut(&mut session.view.db).merge(songs.clone());
    session.view.current = Some(songs[0].id.clone());
    session.history.push_front(songs[0].id.clone());
    session.set_music(SituationRule {
        energy: 0,
        mood: Mood::Ambient,
    });
    session.handle(Command::Queue(songs[7].id.clone(), true));
    session.refill_auto_queue();
    assert_eq!(session.view.auto_queue.len(), AUTO_QUEUE_LENGTH);
    assert!(!session.view.auto_queue.contains(&songs[0].id));
    assert!(!session.view.auto_queue.contains(&songs[7].id));
    assert_eq!(
        session
            .view
            .auto_queue
            .iter()
            .collect::<BTreeSet<_>>()
            .len(),
        AUTO_QUEUE_LENGTH
    );
    assert_eq!(session.pick().map(|song| &song.id), Some(&songs[7].id));

    session.handle(Command::AutoQueue(false));
    assert!(session.view.auto_queue.is_empty());
    assert_eq!(session.pick().map(|song| &song.id), Some(&songs[7].id));
    session.handle(Command::Unqueue(songs[7].id.clone()));
    assert!(session.pick().is_none());
    session.advance_with_origin(0., true);
    assert!(session.view.current.is_none());
    assert!(session.discovery.is_none());
    assert!(session.online.is_none());
}

#[test]
fn manual_queue_and_playlist_actions_keep_one_copy_of_each_recording() {
    let (_directory, mut session) = session();
    let original = local("local-copy", "Example Artist", "Ambient", 0, Mood::Ambient);
    let mut upload = online("abcdefghij0");
    upload.title = original.title.clone();
    upload.artist = " example   ARTIST ".into();
    let other = online("abcdefghij1");
    Arc::make_mut(&mut session.view.db).merge(vec![
        original.clone(),
        upload.clone(),
        other.clone(),
    ]);
    session.handle(Command::Queue(original.id.clone(), false));
    session.handle(Command::Queue(upload.id.clone(), true));
    session.handle(Command::Queue(upload.id.clone(), true));
    assert_eq!(session.view.db.requests.len(), 1);
    assert_eq!(session.view.db.requests[0].id, upload.id);
    let db = Arc::make_mut(&mut session.view.db);
    assert_eq!(
        db.queue_playlist_next(&[
            original.id.clone(),
            upload.id.clone(),
            other.id.clone(),
            other.id.clone()
        ]),
        2
    );
    assert_eq!(
        db.requests
            .iter()
            .map(|request| request.id.as_str())
            .collect::<Vec<_>>(),
        [original.id.as_str(), other.id.as_str()]
    );
    db.played(&upload.id);
    assert_eq!(db.requests.len(), 1);
    assert_eq!(db.requests[0].id, other.id);
}

#[test]
fn automatic_queue_deduplicates_recordings_and_skips_current_and_recent_uploads() {
    let (_directory, mut session) = session();
    let mut songs = Vec::new();
    for recording in 0..7 {
        for copy in 0..2 {
            let mut song = online(&format!("a{recording:09}{copy}"));
            song.title = format!("Recording {recording}");
            songs.push(song);
        }
    }
    Arc::make_mut(&mut session.view.db).merge(songs.clone());
    session.view.current = Some(songs[0].id.clone());
    session
        .history
        .extend([songs[0].id.clone(), songs[2].id.clone()]);
    for song in [&songs[0], &songs[2]] {
        Arc::make_mut(&mut session.view.db).played(&song.id);
    }
    session.handle(Command::Queue(songs[4].id.clone(), true));
    for _ in 0..5 {
        session.refill_auto_queue();
        let queue = &session.view.auto_queue;
        assert_eq!(queue.len(), 4);
        let keys: BTreeSet<_> = queue
            .iter()
            .filter_map(|id| session.view.db.recording_key(id))
            .collect();
        assert_eq!(keys.len(), queue.len());
        for song in &songs[..6] {
            assert!(!queue.contains(&song.id));
        }
    }
    session.view.current = None;
    session.history.clear();
    session
        .history
        .extend(songs.iter().step_by(2).map(|song| song.id.clone()));
    for song in songs.iter().step_by(2) {
        Arc::make_mut(&mut session.view.db).played(&song.id);
    }
    Arc::make_mut(&mut session.view.db).requests.clear();
    session.refill_auto_queue();
    assert_eq!(session.view.auto_queue.len(), 1);
    let next = session.pick().unwrap();
    assert_ne!(
        session.view.db.recording_key(&next.id),
        session.view.db.recording_key(&songs[0].id)
    );
}

#[test]
fn old_saved_duplicate_requests_are_collapsed_on_reload() {
    let (directory, mut session) = session();
    let first = online("abcdefghij0");
    let mut second = online("abcdefghij1");
    second.title = first.title.clone();
    let db = Arc::make_mut(&mut session.view.db);
    db.merge(vec![first.clone(), second.clone()]);
    db.requests
        .extend([first.id.clone(), second.id, first.id.clone()].map(|id| {
            crate::catalog::Request {
                id,
                next: true,
                waited: 0,
            }
        }));
    let path = directory.path().join("library.json");
    session.save(&path);
    let restored = Session::load(&path);
    assert_eq!(restored.view.db.requests.len(), 1);
    assert_eq!(restored.view.db.requests[0].id, first.id);
}

#[test]
fn automatic_playback_finishes_the_suitable_pool_before_repeating_across_restart() {
    let (directory, mut session) = session();
    let mut songs = Vec::new();
    for number in 0..20 {
        let mut original = online(&format!("a{number:010}"));
        original.artist = "Example Band - Topic".into();
        original.title = format!("Specific recording number {number}");
        let mut reupload = online(&format!("b{number:010}"));
        reupload.artist = "Another uploader".into();
        reupload.title =
            format!("Example Band - Specific recording number {number} (Official Audio)");
        songs.extend([original, reupload]);
    }
    session.add_discovered(songs.clone());
    session.refill_auto_queue();
    let mut played = BTreeSet::new();
    let first = session.pick().unwrap().id.clone();
    for _ in 0..20 {
        let next = session.pick().cloned().expect("A fresh recording remains");
        assert!(played.insert(crate::catalog::playback_key(&next)));
        session.track_started(&next, TrackStart::default());
    }
    assert_eq!(session.history.len(), 12);
    assert_eq!(
        session.view.db.recording_key(&session.pick().unwrap().id),
        session.view.db.recording_key(&first)
    );

    // Saved recency survives the transient search cache and rotates from the oldest song.
    let path = directory.path().join("library.json");
    session.save(&path);
    let mut restored = Session::load(&path);
    restored.add_discovered(songs.clone());
    restored.refill_auto_queue();
    assert_eq!(
        restored.view.db.recording_key(&restored.pick().unwrap().id),
        restored.view.db.recording_key(&first)
    );
    restored.handle(Command::Queue(songs[0].id.clone(), true));
    assert_eq!(restored.pick().unwrap().id, songs[0].id);
    let (task, _sender) = pending_song(&songs[0]);
    restored.online = Some(task);
    restored.handle(Command::Play(songs[0].id.clone()));
    assert!(restored.online.as_ref().unwrap().start.unwrap().requested);
}

#[test]
fn skipping_buffering_music_blocks_its_alternate_upload_without_blocking_the_next_song() {
    let (_directory, mut session) = session();
    let mut first = online("abcdefghij0");
    first.artist = "Example Band - Topic".into();
    first.title = "The first specific song".into();
    let mut duplicate = online("abcdefghij1");
    duplicate.artist = "Another uploader".into();
    duplicate.title = "Example Band - The first specific song [Official Audio]".into();
    let next = online("abcdefghij2");
    Arc::make_mut(&mut session.view.db).merge(vec![first.clone(), duplicate.clone(), next.clone()]);
    let (first_task, _first_sender) = pending_song(&first);
    let (next_task, _next_sender) = pending_song(&next);
    session.online = Some(first_task);
    session.lookahead = Some(next_task);
    session
        .start_track(&first, false, TrackStart::default())
        .unwrap();
    session.handle(Command::Next);
    assert_eq!(session.online.as_ref().unwrap().id, next.id);
    assert!(session.view.db.recently_played(&first));
    assert!(session.view.db.recently_played(&duplicate));
    assert!(!session.view.auto_queue.contains(&first.id));
    assert!(!session.view.auto_queue.contains(&duplicate.id));
    assert!(!session.view.db.recently_played(&next));
}

#[test]
fn prepared_automatic_repeat_is_cancelled_but_explicit_replay_and_resume_are_kept() {
    for requested in [false, true] {
        let (_directory, mut session) = session();
        let song = online("abcdefghij0");
        let fresh = online("abcdefghij1");
        let current = local("current", "Another artist", "Ambient", 0, Mood::Ambient);
        let db = Arc::make_mut(&mut session.view.db);
        db.merge(vec![song.clone(), fresh, current.clone()]);
        db.played(&song.id);
        session.view.current = Some(current.id);
        let (mut task, _sender) = pending_song(&song);
        task.start = Some(TrackStart {
            requested,
            ..TrackStart::default()
        });
        session.online = Some(task);
        session.collect_online();
        assert_eq!(session.online.is_some(), requested);
        if requested {
            Arc::make_mut(&mut session.view.db).resume = Some(ResumePlayback {
                track: song.clone(),
                position: 5.,
            });
            assert!(session.resume_previous());
            assert!(session.online.as_ref().unwrap().start.unwrap().requested);
        }
    }
}

#[test]
fn fresh_search_filters_recent_and_pending_uploads_before_its_result_limit() {
    let (_directory, mut session) = session();
    let mut recent = online("abcdefghij0");
    recent.artist = "Example Band - Topic".into();
    recent.title = "A recent specific song".into();
    let pending = online("abcdefghij1");
    let db = Arc::make_mut(&mut session.view.db);
    db.merge(vec![recent.clone(), pending.clone()]);
    db.played(&recent.id);
    db.queue(pending.id.clone(), true);
    let mut rows: Vec<_> = (0..30)
        .map(|index| {
            let mut song = online(&format!("r{index:010}"));
            song.artist = format!("Uploader {index}");
            song.title = "Example Band - A recent specific song (Official Audio)".into();
            song
        })
        .collect();
    rows.push(pending);
    let fresh: Vec<_> = (0..5)
        .map(|index| online(&format!("f{index:010}")))
        .collect();
    rows.extend(fresh.clone());
    let mut calls = 0;
    let selected = discover_fresh_music(
        &["first query".into(), "unused second query".into()],
        &AtomicBool::new(false),
        session.discovery_selection(),
        |_, _, eligible| {
            calls += 1;
            Ok(rows
                .iter()
                .filter(|song| eligible(song))
                .take(24)
                .cloned()
                .collect())
        },
    )
    .unwrap();
    assert_eq!(calls, 1);
    assert_eq!(
        selected.iter().map(|song| &song.id).collect::<Vec<_>>(),
        fresh.iter().map(|song| &song.id).collect::<Vec<_>>()
    );
}

#[test]
fn depleted_discovery_varies_queries_and_stops_at_a_bounded_fresh_batch() {
    let (_directory, mut session) = session();
    Arc::make_mut(&mut session.view.db).music_categories =
        [MusicCategory::GameSoundtracks, MusicCategory::Anime].into();
    let queries: Vec<_> = (0..12).map(|_| session.next_discovery_query()).collect();
    assert_eq!(queries.iter().collect::<BTreeSet<_>>().len(), queries.len());
    let first_queries: BTreeSet<_> = (0..12)
        .map(|_| session.discovery_queries(false).remove(0))
        .collect();
    assert_eq!(first_queries.len(), 12);
    assert_eq!(session.startup_searches, 0);
    Arc::make_mut(&mut session.view.db).music_categories.clear();
    let mut calls = 0;
    let selected = discover_fresh_music(
        &queries,
        &AtomicBool::new(false),
        session.discovery_selection(),
        |_, _, eligible| {
            calls += 1;
            let rows: Vec<_> = if calls < 3 {
                Vec::new()
            } else {
                (0..5)
                    .map(|index| online(&format!("f{index:010}")))
                    .collect()
            };
            Ok(rows.into_iter().filter(eligible).collect())
        },
    )
    .unwrap();
    assert_eq!(calls, DISCOVERY_BATCH_SEARCHES);
    assert_eq!(selected.len(), AUTO_QUEUE_LENGTH);

    let mut calls = 0;
    let empty = discover_fresh_music(
        &queries,
        &AtomicBool::new(false),
        session.discovery_selection(),
        |_, _, _| {
            calls += 1;
            Ok(Vec::new())
        },
    )
    .unwrap();
    assert_eq!(calls, DISCOVERY_BATCH_SEARCHES);
    assert!(empty.is_empty());
}

#[test]
fn an_unrelated_status_message_cannot_suppress_fresh_discovery_after_queue_exhaustion() {
    let (_directory, mut session) = session();
    session.view.message = "Added 24 songs".into();
    let (_sender, result) = mpsc::channel();
    session.discovery = Some(Discovery {
        result,
        cancel: Arc::new(AtomicBool::new(false)),
        start_fade: None,
        automatic: true,
    });
    session.advance(0.);
    assert_eq!(session.discovery.as_ref().unwrap().start_fade, Some(0.));
    assert!(session.view.message.is_empty());
    assert!(session.view.playback_error.is_empty());
    assert_eq!(session.startup_searches, MAX_START_SEARCHES);
}

#[test]
fn a_search_batch_keeps_one_upload_per_recording_before_its_result_limit() {
    let (_directory, session) = session();
    let rows: Vec<_> = (0..30)
        .map(|index| {
            let mut song = online(&format!("a{index:010}"));
            song.title = "Example Band - One specific recording (Official Audio)".into();
            song.artist = format!("Uploader {index}");
            song
        })
        .chain((0..4).map(|index| online(&format!("b{index:010}"))))
        .collect();
    let selected = discover_fresh_music(
        &["one query".into()],
        &AtomicBool::new(false),
        session.discovery_selection(),
        |_, _, eligible| {
            Ok(rows
                .iter()
                .filter(|song| eligible(song))
                .take(24)
                .cloned()
                .collect())
        },
    )
    .unwrap();
    assert_eq!(selected.len(), AUTO_QUEUE_LENGTH);
    assert_eq!(
        selected
            .iter()
            .map(crate::catalog::playback_key)
            .collect::<BTreeSet<_>>()
            .len(),
        selected.len()
    );
}

#[test]
fn a_small_personal_pool_rotates_across_sessions_without_expiring_listen_history() {
    let (directory, mut session) = session();
    let first = local("first", "Artist", "Ambient", 0, Mood::Ambient);
    let second = local("second", "Artist", "Ambient", 0, Mood::Ambient);
    let db = Arc::make_mut(&mut session.view.db);
    db.set_mode(SourceMode::Personal);
    db.merge(vec![first.clone(), second.clone()]);
    db.played(&first.id);
    db.played(&second.id);
    assert_eq!(session.pick().unwrap().id, first.id);
    assert!(session.discovery.is_none());

    let mut saved = serde_json::to_value(session.view.db.as_ref()).unwrap();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    for entry in saved["recent"].as_array_mut().unwrap() {
        entry["played_at"] = (now - 4 * 60 * 60 - 1).into();
    }
    let path = directory.path().join("expired.json");
    fs::write(&path, serde_json::to_vec(&saved).unwrap()).unwrap();
    let mut restored = Session::load(&path);
    restored.refill_auto_queue();
    assert_eq!(restored.pick().unwrap().id, first.id);
    assert!(restored.view.db.recently_played(&first));
    assert!(restored.view.db.recently_played(&second));

    // The currently playing recording stays excluded even in a two-song pool.
    session.view.db = Arc::new(serde_json::from_value(saved).unwrap());
    Arc::make_mut(&mut session.view.db).refresh();
    session.view.current = Some(second.id.clone());
    session.history.extend([second.id, first.id.clone()]);
    session.refill_auto_queue();
    assert_eq!(session.pick().unwrap().id, first.id);
}

#[test]
fn old_long_youtube_discoveries_are_not_selected_automatically() {
    let (_directory, mut session) = session();
    let mut long = online("abcdefghij0");
    long.title = "ADHD Focus Music for Work and Productivity (1 Hour)".into();
    long.duration_secs = 0.;
    let short = online("abcdefghij1");
    Arc::make_mut(&mut session.view.db).merge(vec![long.clone(), short.clone()]);
    session.refill_auto_queue();
    assert_eq!(session.view.auto_queue, [short.id]);
    assert_ne!(session.pick().unwrap().id, long.id);
    session.handle(Command::Queue(long.id.clone(), true));
    assert_eq!(session.pick().unwrap().id, long.id);
}

#[test]
fn clearing_the_queue_cancels_a_pending_playlist_before_it_can_refill_it() {
    let (_directory, mut session) = session();
    let token = Arc::new(AtomicBool::new(false));
    session.playlist_import = Some(token.clone());
    session.view.importing_playlist = true;
    session.handle(Command::ClearQueue);
    assert!(token.load(Ordering::Relaxed));
    session.handle(Command::PlaylistImported(PlaylistImport {
        id: "PL_fixture".into(),
        token,
        placement: PlaylistPlacement::Next,
        result: Ok(youtube_playlist::Playlist {
            title: "Example".into(),
            tracks: vec![online("abcdefghijk")],
            skipped: 0,
        }),
    }));
    assert!(session.view.db.requests.is_empty());
    assert!(session.view.auto_queue.is_empty());
    assert!(session.online.is_none());
    assert!(!session.view.importing_playlist);
}

#[test]
fn discovered_playing_song_survives_restart_without_saving_the_temporary_library() {
    let (directory, mut session) = session();
    let song = online("abcdefghijk");
    Arc::make_mut(&mut session.view.db).add_discovered(vec![song.clone()], None);
    session.view.current = Some(song.id.clone());
    session.view.elapsed = 72.;
    session.view.seekable = true;
    session.remember_playback();
    let path = directory.path().join("library.json");
    session.save(&path);
    assert!(session.view.storage_error.is_empty());
    let saved: Catalog = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert!(saved.songs.is_empty());
    assert_eq!(
        saved.resume.as_ref().map(|resume| &resume.track.id),
        Some(&song.id)
    );
    assert_eq!(saved.resume.as_ref().unwrap().position, 72.);

    let restarted = Session::load(&path);
    assert_eq!(
        restarted
            .view
            .db
            .playable(&song.id)
            .map(|track| &track.title),
        Some(&song.title)
    );
    assert!(restarted.audio.is_none());
    assert!(restarted.online.is_none());
    assert!(restarted.discovery.is_none());
    assert!(restarted.view.current.is_none());
}

#[test]
fn local_resume_position_and_queue_preferences_survive_restart() {
    let (directory, mut session) = session();
    let song = local("resume", "Artist", "Ambient", 0, Mood::Ambient);
    Arc::make_mut(&mut session.view.db).merge(vec![song.clone()]);
    session.view.current = Some(song.id.clone());
    session.view.elapsed = 31.25;
    session.view.length = 180.;
    session.view.seekable = true;
    session.handle(Command::AutoQueueMode(AutoQueueMode::Related));
    session.handle(Command::AutoQueue(false));
    session.remember_playback();
    let path = directory.path().join("library.json");
    session.save(&path);

    let restarted = Session::load(&path);
    let resume = restarted.view.db.resume.as_ref().unwrap();
    assert_eq!(resume.track.id, song.id);
    assert_eq!(resume.position, 31.25);
    assert!(!restarted.view.db.auto_queue);
    assert_eq!(restarted.view.db.auto_queue_mode, AutoQueueMode::Related);
    assert!(restarted.audio.is_none());
}

#[test]
fn removed_scan_results_stay_removed_across_partial_scans_and_restart_until_restored() {
    let (directory, mut session) = session();
    let first = DetectedGame {
        id: "steam:440".into(),
        name: "First game".into(),
        executables: vec!["first.exe".into()],
        install_paths: vec![directory.path().join("first-game")],
    };
    let second = DetectedGame {
        id: "steam:570".into(),
        name: "Second game".into(),
        executables: vec!["second.exe".into()],
        install_paths: vec![directory.path().join("second-game")],
    };
    session.handle(Command::GamesScanned(Ok(ScanReport {
        games: vec![first.clone(), second.clone()],
        ..ScanReport::default()
    })));
    assert!(session.automatic_targets.contains(&"first.exe".to_owned()));
    session.handle(Command::RemoveDetectedGame(first.id.clone()));
    session.handle(Command::GamesScanned(Ok(ScanReport {
        games: vec![first.clone()],
        ..ScanReport::default()
    })));
    session.handle(Command::GamesScanned(Ok(ScanReport::default())));
    session.handle(Command::GamesScanned(Err("Drive is unavailable".into())));
    assert_eq!(session.view.db.detected_games.len(), 2);
    assert!(session.view.db.excluded_games.contains(&first.id));
    assert!(!session.automatic_targets.contains(&"first.exe".to_owned()));
    assert!(session.automatic_targets.contains(&"second.exe".to_owned()));
    let path = directory.path().join("library.json");
    session.save(&path);

    let mut restarted = Session::load(&path);
    assert!(restarted.view.db.excluded_games.contains(&first.id));
    assert!(
        !restarted
            .automatic_targets
            .contains(&"first.exe".to_owned())
    );
    restarted.handle(Command::RestoreDetectedGame(first.id));
    assert!(
        restarted
            .automatic_targets
            .contains(&"first.exe".to_owned())
    );
    assert!(restarted.view.db.excluded_games.is_empty());
}

fn pending_online(session: &mut Session, automatic: bool) -> Arc<AtomicBool> {
    let song = online("mnopqrstuvw");
    Arc::make_mut(&mut session.view.db).merge(vec![song.clone()]);
    let (_sender, result) = mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    session.online = Some(Online {
        id: song.id,
        state: OnlineState::Fetching(result),
        cancel: cancel.clone(),
        start: Some(TrackStart {
            requested: false,
            queued_promotion: false,
            fade: 1.,
            startup_retries: 0,
            scene: None,
            automatic,
        }),
    });
    session.view.loading = Some(song.title);
    cancel
}

#[test]
fn removing_one_game_does_not_remove_a_different_game_with_the_same_program_name() {
    let (directory, mut session) = session();
    let first = DetectedGame {
        id: "steam:111".into(),
        name: "First game".into(),
        executables: vec!["game.exe".into()],
        install_paths: vec![directory.path().join("first-game")],
    };
    let second = DetectedGame {
        id: "steam:222".into(),
        name: "Second game".into(),
        executables: vec!["game.exe".into()],
        install_paths: vec![directory.path().join("second-game")],
    };
    session.handle(Command::GamesScanned(Ok(ScanReport {
        games: vec![first.clone(), second],
        ..ScanReport::default()
    })));
    session.handle(Command::RemoveDetectedGame(first.id.clone()));
    assert!(session.view.db.excluded_games.contains(&first.id));
    assert!(session.automatic_targets.contains(&"game.exe".to_owned()));
    assert!(session.view.targets.contains(&"game.exe".to_owned()));
}

#[test]
fn disabling_auto_queue_cancels_automatic_track_starts_but_keeps_explicit_starts() {
    for automatic in [true, false] {
        let (_directory, mut session) = session();
        let cancellation = pending_online(&mut session, automatic);
        session.handle(Command::AutoQueue(false));
        assert_eq!(session.online.is_none(), automatic);
        assert_eq!(cancellation.load(Ordering::Relaxed), automatic);
        assert_eq!(session.view.loading.is_none(), automatic);
    }
}

#[test]
fn changing_queue_mode_cancels_old_automatic_work_and_keeps_a_manual_song_request() {
    for automatic in [true, false] {
        let (_directory, mut session) = session();
        let cancellation = pending_online(&mut session, automatic);
        session.handle(Command::AutoQueueMode(AutoQueueMode::Related));
        assert_eq!(session.online.is_none(), automatic);
        assert_eq!(cancellation.load(Ordering::Relaxed), automatic);
    }
}

#[test]
fn disabling_auto_queue_cancels_background_discovery_but_keeps_the_play_button_request() {
    for automatic in [true, false] {
        let (_directory, mut session) = session();
        let (_sender, result) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        session.discovery = Some(Discovery {
            result,
            cancel: cancel.clone(),
            start_fade: Some(0.),
            automatic,
        });
        session.view.discovering = true;
        session.handle(Command::AutoQueue(false));
        assert_eq!(session.discovery.is_none(), automatic);
        assert_eq!(cancel.load(Ordering::Relaxed), automatic);
        assert_eq!(!session.view.discovering, automatic);
    }
}

#[test]
fn queue_mode_change_keeps_explicit_discovery_and_cancels_automatic_discovery() {
    for automatic in [true, false] {
        let (_directory, mut session) = session();
        let (_sender, result) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        session.discovery = Some(Discovery {
            result,
            cancel: cancel.clone(),
            start_fade: Some(0.),
            automatic,
        });
        session.view.discovering = true;
        session.handle(Command::AutoQueueMode(AutoQueueMode::Related));
        assert_eq!(session.discovery.is_none(), automatic);
        assert_eq!(cancel.load(Ordering::Relaxed), automatic);
        assert_eq!(!session.view.discovering, automatic);
    }
}

#[test]
fn failed_saved_video_clears_resume_attempt_and_stays_excluded_from_fallback() {
    let (_directory, mut session) = session();
    let song = online("zyxwvutsrqp");
    let db = Arc::make_mut(&mut session.view.db);
    db.add_discovered(vec![song.clone()], None);
    db.set_liked(&song.id, true);
    db.liked_only = true;
    db.resume = Some(ResumePlayback {
        track: song.clone(),
        position: 0.,
    });
    db.refresh();
    session.resume_seek = Some((song.id.clone(), 0.));
    let (sender, result) = mpsc::channel();
    session.online = Some(Online {
        id: song.id.clone(),
        state: OnlineState::Fetching(result),
        cancel: Arc::new(AtomicBool::new(false)),
        start: Some(TrackStart {
            requested: false,
            queued_promotion: false,
            fade: 0.,
            startup_retries: 0,
            scene: None,
            automatic: false,
        }),
    });
    sender
        .send(Err("Saved video is no longer available".into()))
        .unwrap();
    session.collect_online();
    assert!(session.resume_seek.is_none());
    assert!(session.unavailable.contains(&song.id));
    assert!(session.online.is_none());
    assert!(session.discovery.is_none());
    assert!(session.audio.is_none());
    assert!(session.view.current.is_none());
}

#[test]
fn online_prefetch_starts_early_and_does_not_require_known_track_duration() {
    let (_directory, mut session) = session();
    let current = local("current", "Artist", "Ambient", 0, Mood::Ambient);
    let next = online("abcdefghijk");
    Arc::make_mut(&mut session.view.db).merge(vec![current.clone(), next.clone()]);
    session.view.current = Some(current.id);
    session.view.length = 0.;
    session.handle(Command::Queue(next.id.clone(), true));
    session.view.elapsed = 1.9;
    assert!(session.prefetch_candidate().is_none());
    session.view.elapsed = 2.;
    assert_eq!(
        session.prefetch_candidate().map(|song| &song.id),
        Some(&next.id)
    );
    session.view.paused = true;
    assert!(session.prefetch_candidate().is_none());
    session.view.paused = false;
    session.handle(Command::AutoQueue(false));
    assert_eq!(
        session.prefetch_candidate().map(|song| &song.id),
        Some(&next.id)
    );
    session.handle(Command::Unqueue(next.id));
    assert!(session.prefetch_candidate().is_none());
}

#[test]
fn repeated_prefetch_keeps_useful_buffers_when_a_local_song_is_queued_ahead() {
    let (_directory, mut session) = session();
    let current = local("current", "Artist", "Ambient", 0, Mood::Ambient);
    let local_next = local("manual", "Artist", "Ambient", 0, Mood::Ambient);
    let next = online("abcdefghijk");
    Arc::make_mut(&mut session.view.db).merge(vec![
        current.clone(),
        local_next.clone(),
        next.clone(),
    ]);
    session.view.current = Some(current.id);
    session.view.elapsed = 5.;
    session.handle(Command::AutoQueue(false));
    session.handle(Command::Queue(next.id.clone(), true));
    let (_sender, result) = mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    session.online = Some(Online {
        id: next.id.clone(),
        state: OnlineState::Fetching(result),
        cancel: cancel.clone(),
        start: None,
    });
    session.prefetch_next();
    session.prefetch_next();
    assert!(!cancel.load(Ordering::Relaxed));
    assert_eq!(session.online.as_ref().map(|task| &task.id), Some(&next.id));
    session.handle(Command::Queue(local_next.id, true));
    session.prefetch_next();
    assert!(!cancel.load(Ordering::Relaxed));
    assert_eq!(session.online.as_ref().map(|task| &task.id), Some(&next.id));
    assert_eq!(session.pick().unwrap().id, "manual");
    session.handle(Command::Unqueue(next.id));
    session.prefetch_next();
    assert!(cancel.load(Ordering::Relaxed));
    assert!(session.online.is_none());
    assert!(session.discovery.is_none());
}

#[test]
fn failed_prefetch_selects_another_song_while_current_track_keeps_playing() {
    let (_directory, mut session) = session();
    let current = local("current", "Artist", "Ambient", 0, Mood::Ambient);
    let failed = online("abcdefghijk");
    let next = online("zyxwvutsrqp");
    Arc::make_mut(&mut session.view.db).merge(vec![current.clone(), failed.clone(), next.clone()]);
    session.view.current = Some(current.id.clone());
    session.view.elapsed = 10.;
    session.handle(Command::Queue(next.id.clone(), true));
    session.handle(Command::Queue(failed.id.clone(), true));
    let (sender, result) = mpsc::channel();
    session.online = Some(Online {
        id: failed.id.clone(),
        state: OnlineState::Fetching(result),
        cancel: Arc::new(AtomicBool::new(false)),
        start: None,
    });
    sender.send(Err("Video is unavailable".into())).unwrap();
    session.collect_online();
    assert_eq!(session.view.current, Some(current.id));
    assert_eq!(session.view.elapsed, 10.);
    assert!(!session.view.paused);
    assert!(session.unavailable.contains(&failed.id));
    assert_eq!(
        session.prefetch_candidate().map(|song| &song.id),
        Some(&next.id)
    );
}

#[test]
fn clear_queue_removes_hidden_and_generated_entries_without_stopping_current_song() {
    let (_directory, mut session) = session();
    let current = local("current", "Artist", "Ambient", 0, Mood::Ambient);
    let next = local("next", "Artist", "Ambient", 0, Mood::Ambient);
    let hidden = online("abcdefghijk");
    Arc::make_mut(&mut session.view.db).merge(vec![current.clone(), next.clone(), hidden.clone()]);
    session.handle(Command::Queue(next.id.clone(), true));
    session.handle(Command::Queue(hidden.id, true));
    session.handle(Command::Mode(SourceMode::Personal));
    session.view.current = Some(current.id.clone());
    session.view.elapsed = 43.;
    session.refill_auto_queue();
    session.handle(Command::ClearQueue);
    session.refill_auto_queue();
    assert!(session.view.db.requests.is_empty());
    assert!(session.view.auto_queue.is_empty());
    assert!(!session.view.db.auto_queue);
    assert_eq!(session.view.current, Some(current.id));
    assert_eq!(session.view.elapsed, 43.);
    assert!(!session.view.paused);
    assert_eq!(session.view.db.songs.len(), 3);
    assert!(session.pick().is_none());
    session.handle(Command::Queue(next.id.clone(), true));
    assert_eq!(session.pick().map(|song| &song.id), Some(&next.id));
}

#[test]
fn clear_queue_cancels_pending_queued_audio_but_keeps_an_explicit_play_request() {
    for queued in [true, false] {
        let (_directory, mut session) = session();
        let song = online("abcdefghijk");
        Arc::make_mut(&mut session.view.db).merge(vec![song.clone()]);
        if queued {
            session.handle(Command::Queue(song.id.clone(), true));
        }
        let (_sender, result) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        session.online = Some(Online {
            id: song.id,
            state: OnlineState::Fetching(result),
            cancel: cancel.clone(),
            start: Some(TrackStart {
                requested: false,
                queued_promotion: false,
                fade: 0.,
                startup_retries: 0,
                scene: None,
                automatic: false,
            }),
        });
        session.handle(Command::ClearQueue);
        assert_eq!(cancel.load(Ordering::Relaxed), queued);
        assert_eq!(session.online.is_none(), queued);
    }
}

#[test]
fn monitor_choice_persists_and_main_display_is_the_default() {
    let (directory, mut session) = session();
    assert!(session.view.db.capture_monitor.is_none());
    session.handle(Command::SelectMonitor(Some("display-two".into())));
    let path = directory.path().join("library.json");
    session.save(&path);
    let mut restored = Session::load(&path);
    assert_eq!(
        restored.view.db.capture_monitor.as_deref(),
        Some("display-two")
    );
    restored.handle(Command::SelectMonitor(None));
    restored.save(&path);
    assert!(Session::load(&path).view.db.capture_monitor.is_none());
}

fn prepared(song: &Track) -> Online {
    Online {
        id: song.id.clone(),
        state: OnlineState::Ready(Some(
            youtube::Clip::from_bytes(include_bytes!("../tests/audio/aac-lc-flat.m4a").to_vec())
                .unwrap(),
        )),
        cancel: Arc::new(AtomicBool::new(false)),
        start: None,
    }
}

#[test]
fn a_buffered_song_stays_ready_through_lock_and_cannot_bypass_a_manual_pause() {
    let (_directory, mut session) = session();
    let song = online("locked00001");
    Arc::make_mut(&mut session.view.db).merge(vec![song.clone()]);
    let mut task = prepared(&song);
    task.start = Some(TrackStart {
        requested: true,
        ..TrackStart::default()
    });
    let cancel = task.cancel.clone();
    session.online = Some(task);
    session.system_snapshot.locked = Some(true);
    session.apply_playback_response();
    session.collect_online();
    assert!(session.audio.is_none());
    assert!(session.view.playback_response.paused());
    assert!(matches!(
        session.online.as_ref().unwrap().state,
        OnlineState::Ready(Some(_))
    ));

    session.system_snapshot.locked = Some(false);
    session.apply_playback_response();
    session.collect_online();
    assert!(session.audio.is_none());
    assert_eq!(
        session.view.playback_response.reason,
        crate::playback_policy::Reason::ResumeRequired
    );
    session.view.paused = true;
    session.playback_controller.request_play();
    session.apply_playback_response();
    assert!(!session.view.playback_response.paused());
    session.collect_online();
    assert!(session.view.paused);
    assert!(session.audio.is_none());
    assert!(!cancel.load(Ordering::Relaxed));
    session.handle(Command::Stop);
    assert!(cancel.load(Ordering::Relaxed));
    assert!(session.online.is_none());
}

#[test]
fn a_missing_output_keeps_the_song_pending_and_stop_cancels_its_future_start() {
    let (_directory, mut session) = session();
    let song = local("output-wait", "Artist", "Ambient", 0, Mood::Ambient);
    Arc::make_mut(&mut session.view.db).merge(vec![song.clone()]);
    session.output_missing = true;
    session.last_output_retry = Some(Instant::now());
    session.view.audio_device_error = "The saved device is disconnected.".into();
    session.local_prepared = Some(song.id.clone());
    session
        .start_track(&song, true, TrackStart::default())
        .unwrap();
    assert_eq!(session.pending_start.as_ref().unwrap().0.id, song.id);
    assert!(session.view.playback_response.paused());
    assert!(!session.unavailable.contains(&song.id));
    assert!(session.view.playback_error.is_empty());
    session.handle(Command::Stop);
    assert!(session.pending_start.is_none());
    assert!(!session.view.pending_playback);
    assert!(session.view.current.is_none());
}

#[test]
fn changing_filters_cancels_a_deferred_song_without_clearing_repeat_history() {
    let (_directory, mut session) = session();
    let song = local("deferred", "Artist", "Ambient", 0, Mood::Ambient);
    Arc::make_mut(&mut session.view.db).merge(vec![song.clone()]);
    session.pending_start = Some((
        song.clone(),
        TrackStart {
            requested: true,
            ..TrackStart::default()
        },
    ));
    session.handle(Command::Dislike(song.id.clone(), true));
    assert!(session.pending_start.is_none());
    assert!(session.view.db.playable(&song.id).is_none());
}

#[test]
fn interruption_preferences_and_output_safety_defaults_survive_restart() {
    let (directory, mut session) = session();
    let mut preferences = session.view.db.playback.clone();
    assert!(!preferences.allow_default_fallback);
    assert!(!preferences.resume_after_unlock);
    assert_eq!(preferences.idle_after_minutes, 0);
    preferences.speech = crate::playback_policy::Action::Pause;
    preferences.other_audio = crate::playback_policy::Action::Keep;
    preferences.lowered_volume = 0.4;
    preferences.context_continuity = false;
    session.handle(Command::PlaybackPreferences(preferences.clone()));
    session.handle(Command::Variety(false));
    let path = directory.path().join("preferences.json");
    session.save(&path);
    let restored = Session::load(&path);
    assert_eq!(restored.view.db.playback, preferences);
    assert!(!restored.view.db.variety);
}

#[test]
fn manual_energy_keeps_unattributed_game_audio_out_of_other_app_decisions() {
    let (_directory, mut session) = session();
    session.handle(Command::Level(2));
    assert!(!session.view.db.adaptive);
    assert_eq!(session.audio_attribution(), (None, true));
    session.system_snapshot.communications_active = Some(true);
    session.apply_playback_response();
    assert_eq!(
        session.view.playback_response.reason,
        crate::playback_policy::Reason::Communications
    );
    assert_eq!(session.view.playback_response.gain, 0.25);
}

#[test]
fn two_prepared_tracks_survive_reordering_and_promoting_the_second_track() {
    let (_directory, mut session) = session();
    let current = local("current", "Artist", "Ambient", 0, Mood::Ambient);
    let first = online("abcdefghij0");
    let second = online("abcdefghij1");
    Arc::make_mut(&mut session.view.db).merge(vec![current.clone(), first.clone(), second.clone()]);
    session.handle(Command::AutoQueue(false));
    session.view.current = Some(current.id);
    session.view.elapsed = 10.;
    session.handle(Command::Queue(second.id.clone(), true));
    session.handle(Command::Queue(first.id.clone(), true));
    let a = prepared(&first);
    let b = prepared(&second);
    let first_cancel = a.cancel.clone();
    let second_cancel = b.cancel.clone();
    session.online = Some(a);
    session.lookahead = Some(b);

    session.prefetch_next();
    session.handle(Command::Queue(second.id.clone(), true));
    session.prefetch_next();
    assert_eq!(session.online.as_ref().unwrap().id, second.id);
    assert_eq!(session.lookahead.as_ref().unwrap().id, first.id);
    assert!(Arc::ptr_eq(
        &session.online.as_ref().unwrap().cancel,
        &second_cancel
    ));
    assert!(Arc::ptr_eq(
        &session.lookahead.as_ref().unwrap().cancel,
        &first_cancel
    ));
    assert!(!first_cancel.load(Ordering::Relaxed));
    assert!(!second_cancel.load(Ordering::Relaxed));

    // Pausing leaves the real decoded fixture ready without opening a system audio device.
    session.view.paused = true;
    session
        .fetch_online(
            &first,
            Some(TrackStart {
                requested: false,
                queued_promotion: false,
                fade: 0.,
                startup_retries: 0,
                scene: None,
                automatic: false,
            }),
        )
        .unwrap();
    assert!(Arc::ptr_eq(
        &session.online.as_ref().unwrap().cancel,
        &first_cancel
    ));
    assert!(matches!(
        session.online.as_ref().unwrap().state,
        OnlineState::Ready(Some(_))
    ));
    assert!(Arc::ptr_eq(
        &session.lookahead.as_ref().unwrap().cancel,
        &second_cancel
    ));
    assert!(!second_cancel.load(Ordering::Relaxed));
}

#[test]
fn a_second_skip_moves_past_the_pending_song_to_the_next_existing_buffer() {
    let (_directory, mut session) = session();
    let current = local("current", "Artist", "Ambient", 0, Mood::Ambient);
    let first = online("abcdefghij0");
    let second = online("abcdefghij1");
    Arc::make_mut(&mut session.view.db).merge(vec![current.clone(), first.clone(), second.clone()]);
    session.handle(Command::AutoQueue(false));
    session.view.current = Some(current.id.clone());
    session.handle(Command::Queue(second.id.clone(), true));
    session.handle(Command::Queue(first.id.clone(), true));
    let (_first_sender, first_result) = mpsc::channel();
    let (_second_sender, second_result) = mpsc::channel();
    let first_cancel = Arc::new(AtomicBool::new(false));
    let second_cancel = Arc::new(AtomicBool::new(false));
    session.online = Some(Online {
        id: first.id.clone(),
        state: OnlineState::Fetching(first_result),
        cancel: first_cancel.clone(),
        start: Some(TrackStart {
            requested: false,
            queued_promotion: false,
            fade: 0.,
            startup_retries: 0,
            scene: None,
            automatic: false,
        }),
    });
    session.lookahead = Some(Online {
        id: second.id.clone(),
        state: OnlineState::Fetching(second_result),
        cancel: second_cancel.clone(),
        start: None,
    });
    session.handle(Command::Next);
    assert!(first_cancel.load(Ordering::Relaxed));
    assert!(!second_cancel.load(Ordering::Relaxed));
    assert_eq!(session.online.as_ref().unwrap().id, second.id);
    assert!(session.online.as_ref().unwrap().start.is_some());
    assert!(
        session
            .view
            .db
            .requests
            .iter()
            .all(|request| request.id != first.id)
    );
    assert_eq!(session.view.current, Some(current.id));
    assert_eq!(session.view.loading.as_deref(), Some(second.title.as_str()));
}

#[test]
fn removing_a_queued_song_cancels_its_pending_start_without_interrupting_current_audio() {
    let (_directory, mut session) = session();
    let current = local("current", "Artist", "Ambient", 0, Mood::Ambient);
    let queued = online("abcdefghij0");
    let direct = online("abcdefghij1");
    Arc::make_mut(&mut session.view.db).merge(vec![
        current.clone(),
        queued.clone(),
        direct.clone(),
    ]);
    session.view.current = Some(current.id.clone());
    session.view.elapsed = 48.;
    session.handle(Command::Queue(queued.id.clone(), true));
    let mut task = prepared(&queued);
    task.start = Some(TrackStart {
        requested: false,
        queued_promotion: false,
        fade: 0.,
        startup_retries: 0,
        scene: None,
        automatic: false,
    });
    let cancel = task.cancel.clone();
    session.online = Some(task);
    session.handle(Command::Unqueue(queued.id.clone()));
    assert!(cancel.load(Ordering::Relaxed));
    assert!(session.online.is_none());
    assert_eq!(session.view.current.as_ref(), Some(&current.id));
    assert_eq!(session.view.elapsed, 48.);

    let mut task = prepared(&direct);
    task.start = Some(TrackStart {
        requested: false,
        queued_promotion: false,
        fade: 0.,
        startup_retries: 0,
        scene: None,
        automatic: false,
    });
    session.online = Some(task);
    session.handle(Command::Unqueue(queued.id));
    assert_eq!(session.online.as_ref().unwrap().id, direct.id);
}

#[test]
fn search_cache_rotation_preserves_both_buffers_and_recent_recording_identity() {
    let (_directory, mut session) = session();
    let recent = online("abcdefghij0");
    let first = online("abcdefghij1");
    let second = online("abcdefghij2");
    session.add_discovered(vec![recent.clone(), first.clone(), second.clone()]);
    session.history.push_front(recent.id.clone());
    Arc::make_mut(&mut session.view.db).played(&recent.id);
    session.online = Some(prepared(&first));
    session.lookahead = Some(prepared(&second));
    session.add_discovered(
        (0..80)
            .map(|index| online(&format!("{index:011}")))
            .collect(),
    );
    for song in [&recent, &first, &second] {
        assert!(session.view.db.find(&song.id).is_some());
    }
    let mut reupload = online("abcdefghij3");
    reupload.title = recent.title.clone();
    reupload.artist = recent.artist.clone();
    session.add_discovered(vec![reupload.clone()]);
    session.refill_auto_queue();
    assert!(!session.view.auto_queue.contains(&reupload.id));
    assert!(!session.view.auto_queue.contains(&recent.id));
    assert!(session.view.db.songs.len() <= 48);
}

#[test]
fn rejected_lookahead_is_dropped_without_stopping_the_current_track_or_first_buffer() {
    let (_directory, mut session) = session();
    let current = local("current", "Artist", "Ambient", 0, Mood::Ambient);
    let first = online("abcdefghij1");
    let second = online("abcdefghij2");
    Arc::make_mut(&mut session.view.db).merge(vec![current.clone(), first.clone(), second.clone()]);
    session.view.current = Some(current.id.clone());
    session.view.elapsed = 24.;
    session.online = Some(prepared(&first));
    let (sender, receiver) = mpsc::channel();
    session.lookahead = Some(Online {
        id: second.id.clone(),
        state: OnlineState::Fetching(receiver),
        cancel: Arc::new(AtomicBool::new(false)),
        start: None,
    });
    sender.send(Err("Unavailable".into())).unwrap();
    session.collect_lookahead();
    assert!(session.lookahead.is_none());
    assert_eq!(session.online.as_ref().unwrap().id, first.id);
    assert!(session.unavailable.contains(&second.id));
    assert_eq!(session.view.current, Some(current.id));
    assert_eq!(session.view.elapsed, 24.);
    assert!(session.view.playback_error.is_empty());
}

#[test]
fn game_and_anime_filters_have_real_candidates_without_a_saved_youtube_library() {
    let (_directory, mut session) = session();
    Arc::make_mut(&mut session.view.db).music_categories =
        [MusicCategory::GameSoundtracks, MusicCategory::Anime].into();
    session.apply_filters();
    session.refill_auto_queue();
    assert!(session.pick().is_some());
    assert_eq!(session.view.auto_queue.len(), AUTO_QUEUE_LENGTH);
    let game = crate::music_policy::curated_category_candidates(MusicCategory::GameSoundtracks);
    let anime = crate::music_policy::curated_category_candidates(MusicCategory::Anime);
    assert!(
        game.iter()
            .all(|song| session.view.db.playable(&song.id).is_some())
    );
    assert!(
        anime
            .iter()
            .all(|song| session.view.db.playable(&song.id).is_some())
    );
    assert!(session.view.db.songs.iter().all(|song| {
        let music = crate::music_match::MusicMatch::classify(song);
        music.includes(MusicCategory::GameSoundtracks) || music.includes(MusicCategory::Anime)
    }));

    Arc::make_mut(&mut session.view.db).music_categories = [MusicCategory::Anime].into();
    session.apply_filters();
    session.refill_auto_queue();
    assert!(session.pick().is_some());
    assert!(
        session
            .view
            .auto_queue
            .iter()
            .all(|id| anime.iter().any(|song| song.id == *id))
    );
}

#[test]
fn rejected_search_batches_cannot_displace_the_reviewed_category_fallbacks() {
    let (_directory, mut session) = session();
    Arc::make_mut(&mut session.view.db).music_categories =
        [MusicCategory::GameSoundtracks, MusicCategory::Anime].into();
    session.apply_filters();
    for batch in 0..4 {
        session.add_discovered(
            (0..24)
                .map(|index| online(&format!("{:011}", batch * 24 + index)))
                .collect(),
        );
        session.refill_auto_queue();
        assert_eq!(session.view.auto_queue.len(), AUTO_QUEUE_LENGTH);
        assert!(session.pick().is_some());
        assert!(session.view.auto_queue.iter().all(|id| {
            let song = session.view.db.playable(id).unwrap();
            crate::music_policy::reviewed_category(song).is_some()
        }));
        assert!(session.view.db.songs.len() <= 48);
    }
}

#[test]
fn startup_can_retry_immediately_but_cannot_search_forever() {
    let (_directory, mut session) = session();
    let now = Instant::now();
    session.last_discovery = Some(now);
    for attempts in 0..MAX_START_SEARCHES {
        session.startup_searches = attempts;
        assert!(session.discovery_is_due(true, now));
        assert!(!session.discovery_is_due(false, now));
    }
    session.startup_searches = MAX_START_SEARCHES;
    assert!(!session.discovery_is_due(true, now));
    assert!(session.discovery_is_due(false, now + DISCOVERY_INTERVAL));
    for category in [MusicCategory::GameSoundtracks, MusicCategory::Anime] {
        let queries: BTreeSet<_> = (0..MAX_START_SEARCHES)
            .map(|attempt| category_search(category, 0, "somber reflective", attempt))
            .collect();
        assert_eq!(queries.len(), MAX_START_SEARCHES as usize);
        assert!(
            queries
                .iter()
                .all(|query| query.contains("somber reflective"))
        );
    }
}

#[test]
fn failed_start_keeps_a_reason_when_auto_queue_is_off_but_an_empty_manual_queue_finishes_normally()
{
    let (_directory, mut session) = session();
    session.handle(Command::AutoQueue(false));
    session.startup_searches = MAX_START_SEARCHES;
    session.advance(0.);
    assert!(
        session
            .view
            .playback_error
            .contains("No playable matches were returned")
    );

    session.view.message.clear();
    session.view.playback_error.clear();
    session.view.current = Some("finished".into());
    session.advance(0.);
    assert!(session.view.current.is_none());
    assert!(session.view.playback_error.is_empty());
}

#[test]
fn streaming_and_game_only_filters_persist_and_keep_their_permission_requirements() {
    let (directory, mut session) = session();
    assert!(!session.view.db.stream_safe);
    assert!(!session.view.db.youtube_game_music_only);
    session.handle(Command::StreamSafe(true));
    session.handle(Command::YouTubeGameMusicOnly(true));
    session.refill_auto_queue();
    assert!(session.pick().is_some());
    assert!(session.view.auto_queue.iter().all(|id| {
        let song = session.view.db.playable(id).unwrap();
        crate::music_policy::streaming_allowed(song)
            && crate::music_policy::youtube_game_music(song)
    }));
    let path = directory.path().join("library.json");
    session.save(&path);
    let restored = Session::load(&path);
    assert!(restored.view.db.stream_safe);
    assert!(restored.view.db.youtube_game_music_only);
    assert!(!restored.view.db.visible.is_empty());
}

#[test]
fn selection_reasons_follow_the_selection_origin_and_freeze_when_playback_starts() {
    let (_directory, mut session) = session();
    let song = local("boss", "Composer", "Orchestral", 2, Mood::Epic);
    Arc::make_mut(&mut session.view.db).merge(vec![song.clone()]);
    session.set_scene_music(
        Some(Situation::Boss),
        SituationRule {
            energy: 2,
            mood: Mood::Epic,
        },
    );
    let selected = session.selection_explanation(&song);
    assert!(selected.contains("intense"));
    assert!(selected.contains("Boss"));
    session.pending_selection_reason = Some((song.id.clone(), selected.clone()));
    session.set_music(SituationRule {
        energy: 0,
        mood: Mood::Ambient,
    });
    session.track_started(&song, TrackStart::default());
    assert_eq!(session.view.current_selection_reason, selected);
    session.handle(Command::Queue(song.id.clone(), true));
    assert_eq!(
        session.selection_explanation(&song),
        "You queued this song next"
    );
    session.selection_origin = Some("You chose this song");
    assert_eq!(session.selection_explanation(&song), "You chose this song");
    session.selection_origin = None;
    session.stop();
    assert!(session.view.current_selection_reason.is_empty());
    assert!(session.view.stream_credit.is_empty());
}

#[test]
fn the_live_reading_distinguishes_current_observation_from_a_held_music_decision() {
    let (_directory, mut session) = session();
    session.update_scene_focus(Some(Window { handle: 1, pid: 5 }), None);
    let now = Instant::now();
    let boss = Detection {
        situation: Situation::Boss,
        evidence: Evidence::Hud,
    };
    session.scene_tracker.update(
        now - Duration::from_millis(200),
        None,
        Some(Some(boss)),
        None,
    );
    assert_eq!(
        session
            .scene_tracker
            .update(now, None, Some(Some(boss)), None),
        Some(boss)
    );
    session.view.scene = Some(Situation::Boss);
    session.view.scene_reason = Evidence::Hud.label();
    session.set_scene_music(
        Some(Situation::Boss),
        SituationRule {
            energy: 2,
            mood: Mood::Epic,
        },
    );
    session.update_live_reading(Some(Evidence::Hud));
    assert!(session.view.live_reading.active);
    assert_eq!(session.view.live_reading.scene, Some(Situation::Boss));
    assert_eq!(session.view.live_reading.mood, Some(Mood::Epic));

    let held = session.scene_tracker.update(now, None, Some(None), None);
    assert_eq!(held, Some(boss));
    session.update_live_reading(held.map(|detection| detection.evidence));
    assert!(!session.view.live_reading.active);
    assert_eq!(session.music_scene, Some(Situation::Boss));
    session
        .scene_tracker
        .update(now, None, Some(Some(boss)), None);
    session.update_live_reading(Some(Evidence::Fixed));
    assert!(!session.view.live_reading.active);
}

#[test]
#[ignore = "Requires public YouTube metadata access and verified playback helpers"]
fn public_game_and_anime_searches_find_eligible_music() {
    for category in [MusicCategory::GameSoundtracks, MusicCategory::Anime] {
        let query = category_search(category, 1, "", 0);
        let tracks =
            youtube_playlist::search_for_music_matching(&query, &AtomicBool::new(false), |track| {
                crate::music_match::MusicMatch::classify(track).includes(category)
            })
            .expect("public category metadata search");
        let eligible = tracks
            .iter()
            .filter(|track| crate::music_match::MusicMatch::classify(track).includes(category))
            .count();
        println!(
            "{}: {} songs returned, {} eligible",
            category.label(),
            tracks.len(),
            eligible
        );
        if eligible == 0 {
            for track in tracks.iter().take(8) {
                println!(
                    "{} | {} | {} | {}",
                    track.id,
                    track.title,
                    track.artist,
                    track
                        .music_provenance
                        .youtube_description
                        .chars()
                        .take(160)
                        .collect::<String>()
                );
            }
        }
        assert!(
            eligible > 0,
            "No songs met the selected category: {category:?}"
        );
    }
}

#[test]
fn temporary_playback_failure_retries_after_pause_and_stop_cancels_the_intent() {
    let (_directory, mut session) = session();
    let song = local("temporary-source", "Artist", "Ambient", 0, Mood::Ambient);
    let db = Arc::make_mut(&mut session.view.db);
    db.set_mode(SourceMode::Personal);
    db.merge(vec![song.clone()]);
    let start = TrackStart {
        requested: true,
        ..TrackStart::default()
    };
    session.record_online_failure(
        &song,
        Failure::new(FailureKind::Temporary, "Connection reset"),
        Some(start),
    );
    let due = session.retries.next_due().unwrap();
    session.view.paused = true;
    session.retry_pending(due);
    assert!(session.unavailable.contains(&song.id));
    assert!(session.retry_intent.is_some());
    assert!(session.local_preparation.is_none());
    session.view.paused = false;
    session.retry_pending(due);
    assert!(!session.unavailable.contains(&song.id));
    assert!(session.local_preparation.is_some());
    let cancel = session.local_preparation.as_ref().unwrap().cancel.clone();
    session.handle(Command::Stop);
    assert!(cancel.load(Ordering::Relaxed));
    assert!(session.retry_intent.is_none());
    assert!(session.local_preparation.is_none());
    session.retry_pending(due + Duration::from_secs(600));
    assert!(session.local_preparation.is_none());
}

#[test]
fn temporary_prefetch_failures_expire_without_restarting_a_stopped_player() {
    let (_directory, mut session) = session();
    let song = online("retrybuff01");
    Arc::make_mut(&mut session.view.db).merge(vec![song.clone()]);
    let (task, sender) = pending_song(&song);
    session.lookahead = Some(task);
    sender
        .send(Err(Failure::new(
            FailureKind::Temporary,
            "Network unavailable",
        )))
        .unwrap();
    session.collect_lookahead();
    assert!(session.unavailable.contains(&song.id));
    let due = session.retries.next_due().unwrap();
    session.retry_pending(due);
    assert!(!session.unavailable.contains(&song.id));
    assert!(session.online.is_none());
    assert!(session.retry_intent.is_none());
    assert!(session.discovery.is_none());
}

#[test]
fn cancelled_and_permanently_unavailable_tracks_do_not_arm_network_retries() {
    let (_directory, mut session) = session();
    let song = online("retryperm01");
    Arc::make_mut(&mut session.view.db).merge(vec![song.clone()]);
    let start = TrackStart {
        requested: true,
        ..TrackStart::default()
    };
    session.record_online_failure(
        &song,
        Failure::new(FailureKind::Cancelled, "Cancelled"),
        Some(start),
    );
    assert!(!session.unavailable.contains(&song.id));
    session.record_online_failure(
        &song,
        Failure::new(FailureKind::Permanent, "Private video"),
        Some(start),
    );
    assert!(session.unavailable.contains(&song.id));
    assert!(session.retry_intent.is_none());
    assert!(session.retries.next_due().is_none());
}

#[test]
fn library_recovery_keeps_writer_lock_and_preserves_valid_preferences() {
    let (directory, mut session) = session();
    let path = directory.path().join("library.json");
    Arc::make_mut(&mut session.view.db).volume = 0.42;
    session.save(&path);
    Arc::make_mut(&mut session.view.db).volume = 0.63;
    session.save(&path);
    assert!(session.view.backup.is_some());
    session.view.library_writable = false;
    session.handle(Command::RestoreLibrary);
    assert_eq!(session.view.db.volume, 0.63);
    session.view.library_writable = true;
    session.handle(Command::RestoreLibrary);
    assert_eq!(session.view.db.volume, 0.42);
    assert!(session.view.library_writable);
    assert!(!session.read_only);
    assert!(
        std::fs::read_dir(directory.path())
            .unwrap()
            .flatten()
            .any(|file| file
                .file_name()
                .to_string_lossy()
                .contains("before-restore"))
    );
}

#[test]
fn corrupt_library_is_not_overwritten_until_an_explicit_restore() {
    let (directory, mut session) = session();
    let path = directory.path().join("library.json");
    Arc::make_mut(&mut session.view.db).volume = 0.37;
    session.save(&path);
    std::fs::write(&path, b"broken private library").unwrap();
    let mut session = Session::load(&path);
    assert!(session.read_only);
    assert!(session.view.library_writable);
    session.save(&path);
    assert_eq!(std::fs::read(&path).unwrap(), b"broken private library");
    session.handle(Command::RestoreLibrary);
    assert_eq!(session.view.db.volume, 0.37);
    assert!(!session.read_only);
    assert!(session.view.storage_error.is_empty());
}

#[test]
fn filter_report_explains_an_impossible_game_only_category_without_relaxing_it() {
    let (_directory, mut session) = session();
    session.handle(Command::YouTubeGameMusicOnly(true));
    session.handle(Command::SetMusicCategories(BTreeSet::from([
        MusicCategory::Anime,
    ])));
    assert!(session.view.filter_explanation.contains("conflicts"));
    assert!(!session.can_discover());
    assert!(session.view.db.youtube_game_music_only);
    assert_eq!(
        session.view.db.music_categories,
        BTreeSet::from([MusicCategory::Anime])
    );
    session.handle(Command::SetMusicCategories(BTreeSet::from([
        MusicCategory::Anime,
        MusicCategory::GameSoundtracks,
    ])));
    assert!(session.view.filter_explanation.is_empty());
    assert!(session.can_discover());
}

#[test]
fn backup_export_cannot_replace_the_live_library_backup_or_writer_lock() {
    let (directory, mut session) = session();
    let path = directory.path().join("library.json");
    session.save(&path);
    let before = std::fs::read(&path).unwrap();
    let backup_before = std::fs::read(path.with_extension("backup.json")).unwrap();
    let _lock = lock_storage(&path).unwrap();
    session.view.library_writable = false;
    Arc::make_mut(&mut session.view.db).volume = 0.12;
    for destination in [
        &path,
        &path.with_extension("backup.json"),
        &path.with_extension("lock"),
    ] {
        session.handle(Command::ExportLibrary(destination.clone()));
        assert!(session.view.message.contains("outside"));
        assert_eq!(std::fs::read(&path).unwrap(), before);
        assert_eq!(
            std::fs::read(path.with_extension("backup.json")).unwrap(),
            backup_before
        );
        assert!(lock_storage(&path).is_err());
    }
}

#[test]
fn playlist_import_finishes_without_restarting_after_stop_or_pause() {
    for stopped in [true, false] {
        let (_directory, mut session) = session();
        let token = Arc::new(AtomicBool::new(false));
        session.playlist_import = Some(token.clone());
        session.view.importing_playlist = true;
        if stopped {
            session.handle(Command::Stop);
        } else {
            session.view.paused = true;
        }
        let song = online("playlist001");
        session.apply_playlist(PlaylistImport {
            id: "PLsaved-after-stop".into(),
            token,
            placement: PlaylistPlacement::Next,
            result: Ok(youtube_playlist::Playlist {
                title: "Saved playlist".into(),
                tracks: vec![song.clone()],
                skipped: 0,
            }),
        });
        assert!(session.view.db.find(&song.id).is_some());
        assert_eq!(session.view.db.requests.len(), 1);
        assert!(session.online.is_none());
        assert!(session.audio.is_none());
        assert!(session.local_preparation.is_none());
        if !stopped {
            assert!(session.view.paused);
        }
    }
}

#[test]
fn local_preparation_keeps_the_lock_resume_policy_engaged() {
    let (_directory, mut session) = session();
    let song = local("locked-preparation", "Artist", "Ambient", 0, Mood::Ambient);
    Arc::make_mut(&mut session.view.db).merge(vec![song.clone()]);
    let (_sender, result) = mpsc::channel();
    session.local_preparation = Some(LocalPreparation {
        id: song.id,
        start: TrackStart::default(),
        result,
        cancel: Arc::new(AtomicBool::new(false)),
    });
    session.system_snapshot.locked = Some(true);
    session.apply_playback_response();
    assert!(session.view.playback_response.paused());
    assert!(session.view.pending_playback);
    session.system_snapshot.locked = Some(false);
    session.apply_playback_response();
    assert_eq!(
        session.view.playback_response.reason,
        crate::playback_policy::Reason::ResumeRequired
    );
    assert!(session.view.pending_playback);
}

#[test]
fn a_rate_limit_does_not_block_an_already_buffered_song() {
    let (_directory, mut session) = session();
    let song = online("readybuff01");
    Arc::make_mut(&mut session.view.db).merge(vec![song.clone()]);
    let clip = youtube::Clip::from_bytes(
        crate::ytm_mp4::prepare(include_bytes!("../tests/audio/aac-lc-flat.m4a").to_vec()).unwrap(),
    )
    .unwrap();
    session.lookahead = Some(Online {
        id: song.id.clone(),
        state: OnlineState::Ready(Some(clip)),
        start: None,
        cancel: Arc::new(AtomicBool::new(false)),
    });
    session.retries.failed(
        "another-track",
        &Failure::new(FailureKind::RateLimited, "Rate limit"),
        Instant::now(),
    );
    session.view.paused = true;
    session
        .fetch_online(
            &song,
            Some(TrackStart {
                requested: true,
                ..TrackStart::default()
            }),
        )
        .unwrap();
    assert_eq!(session.online.as_ref().unwrap().id, song.id);
    assert!(matches!(
        session.online.as_ref().unwrap().state,
        OnlineState::Ready(Some(_))
    ));
    assert!(session.online.as_ref().unwrap().start.is_some());
    assert!(session.retry_intent.is_none());
}

#[test]
fn missing_primary_preserves_its_backup_until_explicit_restore() {
    let (directory, mut session) = session();
    let path = directory.path().join("library.json");
    Arc::make_mut(&mut session.view.db).volume = 0.28;
    session.save(&path);
    std::fs::remove_file(&path).unwrap();
    let mut restarted = Session::load(&path);
    assert!(restarted.read_only);
    assert!(restarted.view.backup.is_some());
    restarted.save(&path);
    assert!(!path.exists());
    restarted.handle(Command::RestoreLibrary);
    assert_eq!(restarted.view.db.volume, 0.28);
    assert!(!restarted.read_only);
}

#[test]
fn resume_after_local_analysis_preserves_the_song_the_user_chose() {
    let (_directory, mut session) = session();
    let chosen = local("chosen-local", "Chosen artist", "Ambient", 0, Mood::Ambient);
    let previous = local("old-session", "Earlier artist", "Ambient", 0, Mood::Ambient);
    let db = Arc::make_mut(&mut session.view.db);
    db.merge(vec![chosen.clone(), previous.clone()]);
    db.resume = Some(ResumePlayback {
        track: previous,
        position: 30.,
    });
    session.pending_start = Some((
        chosen.clone(),
        TrackStart {
            requested: true,
            ..TrackStart::default()
        },
    ));
    session.local_prepared = Some(chosen.id.clone());
    session.view.paused = true;
    session.handle(Command::Toggle);
    assert!(!session.view.paused);
    assert_eq!(session.pending_start.as_ref().unwrap().0.id, chosen.id);
    assert!(session.pending_start.as_ref().unwrap().1.requested);
    assert_eq!(session.local_prepared, Some(chosen.id));
    assert!(session.online.is_none());
}

#[test]
fn prepared_local_song_does_not_advance_history_while_the_session_is_locked() {
    let (_directory, mut session) = session();
    let song = local("held-local", "Artist", "Ambient", 0, Mood::Ambient);
    Arc::make_mut(&mut session.view.db).merge(vec![song.clone()]);
    session.local_prepared = Some(song.id.clone());
    session.pending_start = Some((
        song.clone(),
        TrackStart {
            requested: true,
            ..TrackStart::default()
        },
    ));
    session.system_snapshot.locked = Some(true);
    session.apply_playback_response();
    session.recover_output();
    assert!(session.pending_start.is_some());
    assert!(session.view.current.is_none());
    assert!(!session.view.db.recently_played(&song));
    assert!(session.audio.is_none());
}

fn finish_local_preparation(session: &mut Session) {
    let deadline = Instant::now() + Duration::from_secs(6);
    while session.local_preparation.is_some() {
        if session.output_missing {
            session.last_output_retry = Some(Instant::now());
        }
        session.collect_local();
        assert!(
            Instant::now() < deadline,
            "local preparation did not complete"
        );
        if session.local_preparation.is_some() {
            thread::sleep(Duration::from_millis(5));
        }
    }
}

#[test]
fn automatic_local_start_skips_unreadable_files_and_prepares_the_next_song() {
    for corrupt in [false, true] {
        let (directory, mut session) = session();
        let mut bad = local("unreadable", "Artist", "Ambient", 0, Mood::Ambient);
        bad.path = directory.path().join("unreadable.m4a");
        if corrupt {
            std::fs::write(&bad.path, b"This is not an audio file").unwrap();
        }
        let mut good = local("playable", "Artist", "Ambient", 1, Mood::Ambient);
        good.path = directory.path().join("playable.m4a");
        std::fs::write(&good.path, include_bytes!("../tests/audio/aac-lc-flat.m4a")).unwrap();
        let db = Arc::make_mut(&mut session.view.db);
        db.set_mode(SourceMode::Personal);
        db.merge(vec![bad.clone(), good.clone()]);
        session.set_music(SituationRule {
            energy: 0,
            mood: Mood::Ambient,
        });
        session.view.auto_queue = vec![bad.id.clone(), good.id.clone()];
        session.output_missing = true;
        session.last_output_retry = Some(Instant::now());
        session.view.audio_device_error = "No physical output is part of this regression.".into();

        session.advance_with_origin(0., true);
        assert_eq!(session.local_preparation.as_ref().unwrap().id, bad.id);
        finish_local_preparation(&mut session);

        assert!(session.unavailable.contains(&bad.id));
        assert!(!session.unavailable.contains(&good.id));
        let (pending, start) = session.pending_start.as_ref().unwrap();
        assert_eq!(pending.id, good.id);
        assert_eq!(start.startup_retries, MAX_START_RETRIES - 1);
        assert!(start.automatic);
        assert!(!start.requested);
        assert_eq!(session.local_prepared.as_deref(), Some(good.id.as_str()));
        assert!(session.view.db.track_level(&good.id).is_some());
        assert!(session.view.current.is_none());
        assert!(session.history.is_empty());
        assert!(!session.view.db.recently_played(&good));
        assert!(session.audio.is_none());
    }
}

#[test]
fn explicit_local_file_failure_keeps_its_error_without_selecting_another_song() {
    let (directory, mut session) = session();
    let mut chosen = local("chosen-bad", "Artist", "Ambient", 0, Mood::Ambient);
    chosen.path = directory.path().join("chosen-bad.m4a");
    std::fs::write(&chosen.path, b"Unreadable audio").unwrap();
    let other = local("other", "Artist", "Ambient", 0, Mood::Ambient);
    let db = Arc::make_mut(&mut session.view.db);
    db.set_mode(SourceMode::Personal);
    db.merge(vec![chosen.clone(), other.clone()]);
    session.view.auto_queue = vec![other.id.clone()];
    session.resume_seek = Some((chosen.id.clone(), 42.));

    session.handle(Command::Play(chosen.id.clone()));
    assert!(session.local_preparation.as_ref().unwrap().start.requested);
    finish_local_preparation(&mut session);

    assert!(
        session
            .view
            .playback_error
            .contains("Could not read this audio format")
    );
    assert!(session.view.message.contains(&chosen.title));
    assert!(session.unavailable.contains(&chosen.id));
    assert!(!session.unavailable.contains(&other.id));
    assert!(session.pending_start.is_none());
    assert!(session.local_prepared.is_none());
    assert!(session.resume_seek.is_none());
    assert!(!session.view.pending_playback);
    assert!(session.view.current.is_none());
    assert!(session.audio.is_none());
}

#[test]
fn unreadable_local_start_retries_are_bounded_and_stop_when_paused() {
    for paused in [false, true] {
        let (directory, mut session) = session();
        let songs: Vec<_> = (0..MAX_START_RETRIES + 2)
            .map(|index| {
                let mut song = local(
                    &format!("missing-{index}"),
                    "Artist",
                    "Ambient",
                    0,
                    Mood::Ambient,
                );
                song.path = directory.path().join(format!("missing-{index}.m4a"));
                song
            })
            .collect();
        let db = Arc::make_mut(&mut session.view.db);
        db.set_mode(SourceMode::Personal);
        db.merge(songs.clone());
        session.view.auto_queue = songs.iter().map(|song| song.id.clone()).collect();
        session.advance_with_origin(0., true);
        session.view.paused = paused;
        let deadline = Instant::now() + Duration::from_secs(6);
        let mut attempts = Vec::new();
        while let Some(task) = &session.local_preparation {
            if attempts.last().is_none_or(|(id, _)| id != &task.id) {
                attempts.push((task.id.clone(), task.start.startup_retries));
            }
            session.collect_local();
            assert!(Instant::now() < deadline, "local retry did not complete");
            if session.local_preparation.is_some() {
                thread::sleep(Duration::from_millis(5));
            }
        }

        let expected = if paused {
            1
        } else {
            usize::from(MAX_START_RETRIES) + 1
        };
        assert_eq!(attempts.len(), expected);
        assert_eq!(session.unavailable.len(), expected);
        for (index, (id, remaining)) in attempts.iter().enumerate() {
            assert_eq!(*remaining, MAX_START_RETRIES - index as u8);
            assert!(session.unavailable.contains(id));
        }
        assert_eq!(
            attempts
                .iter()
                .map(|(id, _)| id)
                .collect::<BTreeSet<_>>()
                .len(),
            expected
        );
        let remaining = session.pick().expect("An eligible untried file remains");
        assert!(!session.unavailable.contains(&remaining.id));
        assert!(songs.iter().any(|song| song.id == remaining.id));
        session.collect_local();
        assert_eq!(session.unavailable.len(), expected);
        assert!(
            session
                .view
                .playback_error
                .contains("Could not open the track")
        );
        assert!(session.pending_start.is_none());
        assert!(!session.view.pending_playback);
        assert_eq!(session.view.paused, paused);
        assert!(session.audio.is_none());
    }
}

#[test]
fn manual_local_selection_cancels_superseded_online_start_and_keeps_prefetch() {
    for active_start in [false, true] {
        let (_directory, mut session) = session();
        let previous = online("oldstart001");
        let chosen = local("new-local", "Artist", "Ambient", 0, Mood::Ambient);
        Arc::make_mut(&mut session.view.db).merge(vec![previous.clone(), chosen.clone()]);
        let (mut task, sender) = pending_song(&previous);
        task.start = active_start.then_some(TrackStart {
            requested: true,
            ..TrackStart::default()
        });
        let cancelled = task.cancel.clone();
        session.online = Some(task);

        session.handle(Command::Play(chosen.id.clone()));

        assert_eq!(cancelled.load(Ordering::Relaxed), active_start);
        assert_eq!(session.online.is_none(), active_start);
        let local = session.local_preparation.as_ref().unwrap();
        assert_eq!(local.id, chosen.id);
        assert!(local.start.requested);
        assert!(session.view.loading.is_none());
        assert!(session.view.pending_playback);
        if active_start {
            assert!(sender.send(Err("Superseded request".into())).is_err());
        }
        session.collect_online();
        assert!(session.view.current.is_none());
        assert!(session.audio.is_none());
    }
}

#[test]
fn deleted_saved_local_resume_falls_back_to_a_playable_contextual_song() {
    let (directory, mut session) = session();
    let mut saved = local("deleted-resume", "Artist", "Ambient", 0, Mood::Ambient);
    saved.path = directory.path().join("deleted-resume.m4a");
    let mut replacement = local("replacement", "Artist", "Ambient", 0, Mood::Ambient);
    replacement.path = directory.path().join("replacement.m4a");
    std::fs::write(
        &replacement.path,
        include_bytes!("../tests/audio/aac-lc-flat.m4a"),
    )
    .unwrap();
    let db = Arc::make_mut(&mut session.view.db);
    db.set_mode(SourceMode::Personal);
    db.adaptive = false;
    db.merge(vec![saved.clone(), replacement.clone()]);
    db.resume = Some(ResumePlayback {
        track: saved.clone(),
        position: 42.,
    });
    session.output_missing = true;
    session.last_output_retry = Some(Instant::now());
    session.view.audio_device_error = "No physical output is part of this regression.".into();

    assert!(session.resume_previous());
    assert!(session.local_preparation.as_ref().unwrap().start.requested);
    finish_local_preparation(&mut session);

    assert!(session.unavailable.contains(&saved.id));
    assert!(session.resume_seek.is_none());
    let (pending, start) = session.pending_start.as_ref().unwrap();
    assert_eq!(pending.id, replacement.id);
    assert!(!start.requested);
    assert_eq!(start.startup_retries, MAX_START_RETRIES);
    assert_eq!(
        session.local_prepared.as_deref(),
        Some(replacement.id.as_str())
    );
    assert!(session.view.current.is_none());
    assert!(session.history.is_empty());
    assert!(session.audio.is_none());
}

#[test]
fn queueing_a_preparing_automatic_song_preserves_its_buffer_and_explicit_intent() {
    let (_directory, mut session) = session();
    let song = online("abcdefghij0");
    Arc::make_mut(&mut session.view.db).merge(vec![song.clone()]);
    let context = current_waiting(&mut session);
    let (mut pending, _sender) = pending_song(&song);
    pending.start = Some(TrackStart {
        automatic: true,
        scene: Some(context),
        ..TrackStart::default()
    });
    let cancellation = Arc::clone(&pending.cancel);
    session.online = Some(pending);
    session.handle(Command::Queue(song.id.clone(), true));
    session.scene_tracker = Tracker::default();
    session.cancel_stale_scene_starts();
    session.collect_online();

    let pending = session.online.as_ref().unwrap();
    assert_eq!(pending.id, song.id);
    assert!(Arc::ptr_eq(&pending.cancel, &cancellation));
    assert!(!cancellation.load(Ordering::Relaxed));
    let start = pending.start.unwrap();
    assert!(start.requested);
    assert!(!start.automatic);
    assert!(start.scene.is_none());
}

#[test]
fn promoting_a_prepared_suggestion_never_jumps_a_different_play_next_request() {
    let (_directory, mut session) = session();
    let automatic = online("abcdefghij0");
    let explicit = online("abcdefghij1");
    Arc::make_mut(&mut session.view.db).merge(vec![automatic.clone(), explicit.clone()]);
    let context = current_waiting(&mut session);
    let (mut pending, _sender) = pending_song(&automatic);
    pending.start = Some(TrackStart {
        automatic: true,
        scene: Some(context),
        ..TrackStart::default()
    });
    session.online = Some(pending);
    session.handle(Command::Queue(automatic.id.clone(), false));
    session.handle(Command::Queue(explicit.id.clone(), true));
    session.collect_online();

    assert!(session.online.is_none());
    assert_eq!(session.pick().unwrap().id, explicit.id);
    assert!(session.view.current.is_none());
}

#[test]
fn later_play_next_reorders_a_promoted_buffer_but_preserves_direct_play() {
    for direct in [false, true] {
        let (_directory, mut session) = session();
        let current = local("current", "Artist", "Ambient", 0, Mood::Ambient);
        let first = online("abcdefghij0");
        let next = online("abcdefghij1");
        Arc::make_mut(&mut session.view.db).merge(vec![
            current.clone(),
            first.clone(),
            next.clone(),
        ]);
        session.view.current = Some(current.id.clone());
        session.view.elapsed = 48.;
        let (mut pending, _sender) = pending_song(&first);
        pending.start = Some(TrackStart {
            requested: direct,
            automatic: !direct,
            ..TrackStart::default()
        });
        let cancellation = Arc::clone(&pending.cancel);
        session.online = Some(pending);
        session.handle(Command::Queue(first.id.clone(), true));
        session.promote_queued_starts();
        assert_eq!(
            session
                .online
                .as_ref()
                .unwrap()
                .start
                .unwrap()
                .queued_promotion,
            !direct
        );

        session.handle(Command::Queue(next.id.clone(), true));
        session.collect_online();
        let pending = session.online.as_ref().unwrap();
        assert_eq!(pending.id, first.id);
        assert_eq!(pending.start.is_some(), direct);
        assert!(!cancellation.load(Ordering::Relaxed));
        assert_eq!(session.pick().unwrap().id, next.id);
        assert_eq!(session.view.current.as_ref(), Some(&current.id));
        assert_eq!(session.view.elapsed, 48.);
    }
}

#[test]
fn an_idle_promoted_start_moves_to_the_new_request_without_losing_its_other_buffer() {
    let (_directory, mut session) = session();
    let first = online("abcdefghij0");
    let next = online("abcdefghij1");
    Arc::make_mut(&mut session.view.db).merge(vec![first.clone(), next.clone()]);
    let (mut first_task, _first_sender) = pending_song(&first);
    first_task.start = Some(TrackStart::default());
    let cancellation = Arc::clone(&first_task.cancel);
    session.online = Some(first_task);
    let (next_task, _next_sender) = pending_song(&next);
    session.lookahead = Some(next_task);
    session.handle(Command::Queue(first.id.clone(), true));
    session.promote_queued_starts();
    assert!(
        session
            .online
            .as_ref()
            .unwrap()
            .start
            .unwrap()
            .queued_promotion
    );

    session.handle(Command::Queue(next.id.clone(), true));
    session.collect_online();
    assert_eq!(session.online.as_ref().unwrap().id, next.id);
    assert!(session.online.as_ref().unwrap().start.unwrap().requested);
    let retained = session.lookahead.as_ref().unwrap();
    assert_eq!(retained.id, first.id);
    assert!(retained.start.is_none());
    assert!(!cancellation.load(Ordering::Relaxed));
    assert!(session.view.current.is_none());
}

#[test]
fn later_play_next_cancels_only_adopted_local_or_pending_starts() {
    for pending_output in [false, true] {
        for direct in [false, true] {
            let (_directory, mut session) = session();
            let current = local("current", "One", "Ambient", 0, Mood::Ambient);
            let first = local("adopted", "Two", "Ambient", 0, Mood::Ambient);
            let next = local("explicit-next", "Three", "Ambient", 0, Mood::Ambient);
            Arc::make_mut(&mut session.view.db).merge(vec![
                current.clone(),
                first.clone(),
                next.clone(),
            ]);
            session.view.current = Some(current.id.clone());
            let start = TrackStart {
                requested: direct,
                automatic: !direct,
                ..TrackStart::default()
            };
            let (_sender, result) = mpsc::channel();
            let cancelled = Arc::new(AtomicBool::new(false));
            if pending_output {
                session.pending_start = Some((first.clone(), start));
                session.local_prepared = Some(first.id.clone());
            } else {
                session.local_preparation = Some(LocalPreparation {
                    id: first.id.clone(),
                    start,
                    result,
                    cancel: Arc::clone(&cancelled),
                });
                session.view.preparing_local = Some(first.title.clone());
            }
            session.view.pending_playback = true;
            session.handle(Command::Queue(first.id.clone(), true));
            session.promote_queued_starts();
            session.handle(Command::Queue(next.id.clone(), true));
            session.promote_queued_starts();

            assert_eq!(session.view.pending_playback, direct);
            if pending_output {
                assert_eq!(session.pending_start.is_some(), direct);
                assert_eq!(session.local_prepared.is_some(), direct);
            } else {
                assert_eq!(session.local_preparation.is_some(), direct);
                assert_eq!(session.view.preparing_local.is_some(), direct);
                assert_eq!(cancelled.load(Ordering::Relaxed), !direct);
            }
            assert_eq!(session.pick().unwrap().id, next.id);
            assert_eq!(session.view.current.as_ref(), Some(&current.id));
        }
    }
}

#[test]
fn removing_a_queued_local_song_cancels_preparation_after_explicit_promotion() {
    let (_directory, mut session) = session();
    let current = local("current", "Artist", "Ambient", 0, Mood::Ambient);
    let queued = local("queued-local", "Artist", "Ambient", 0, Mood::Ambient);
    Arc::make_mut(&mut session.view.db).merge(vec![current.clone(), queued.clone()]);
    session.view.current = Some(current.id.clone());
    session.view.elapsed = 48.;
    let context = current_waiting(&mut session);
    let (_sender, result) = mpsc::sync_channel(1);
    let cancel = Arc::new(AtomicBool::new(false));
    session.local_preparation = Some(LocalPreparation {
        id: queued.id.clone(),
        start: TrackStart {
            automatic: true,
            scene: Some(context),
            ..TrackStart::default()
        },
        result,
        cancel: Arc::clone(&cancel),
    });
    session.view.preparing_local = Some(queued.title.clone());
    session.view.pending_playback = true;
    session.handle(Command::Queue(queued.id.clone(), true));
    session.cancel_stale_scene_starts();
    assert!(session.local_preparation.as_ref().unwrap().start.requested);

    session.handle(Command::Unqueue(queued.id));
    session.collect_local();
    assert!(cancel.load(Ordering::Relaxed));
    assert!(session.local_preparation.is_none());
    assert!(session.view.preparing_local.is_none());
    assert!(!session.view.pending_playback);
    assert_eq!(session.view.current.as_ref(), Some(&current.id));
    assert_eq!(session.view.elapsed, 48.);
}
