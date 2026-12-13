//! Bardwidth v0.14.0 | Regression checks for playback setup and automatic queues.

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
    session.track_started(&songs[3], false);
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
    Arc::make_mut(&mut session.view.db).requests.clear();
    session.refill_auto_queue();
    assert!(session.view.auto_queue.is_empty());
    assert!(session.pick().is_none());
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
    session.handle(Command::GamesScanned(Ok(vec![
        first.clone(),
        second.clone(),
    ])));
    assert!(session.automatic_targets.contains(&"first.exe".to_owned()));
    session.handle(Command::RemoveDetectedGame(first.id.clone()));
    session.handle(Command::GamesScanned(Ok(vec![first.clone()])));
    session.handle(Command::GamesScanned(Ok(Vec::new())));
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
    session.handle(Command::GamesScanned(Ok(vec![first.clone(), second])));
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
            .map(|attempt| category_search(category, 2, "rock hip hop", attempt))
            .collect();
        assert_eq!(queries.len(), MAX_START_SEARCHES as usize);
        assert!(queries.iter().all(|query| !query.contains("hip hop")));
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
            .contains("searches found no playable matches")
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
    session.track_started(&song, false);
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
