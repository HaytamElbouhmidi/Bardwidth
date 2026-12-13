//! Bardwidth v0.13.0 | Regression checks for playback setup and automatic queues.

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
        "Discovered song",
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
fn discovered_playing_song_survives_restart_without_saving_the_temporary_library() {
    let (directory, mut session) = session();
    let song = online("abcdefghijk");
    Arc::make_mut(&mut session.view.db).add_discovered(vec![song.clone()], None);
    session.view.current = Some(song.id.clone());
    session.view.elapsed = 72.;
    session.view.seekable = false;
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
    assert_eq!(saved.resume.as_ref().unwrap().position, 0.);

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
            ordered_retries: 0,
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
            ordered_retries: 0,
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
