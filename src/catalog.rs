//! Bardwidth 0.6.0 | Library, playback settings, exclusions and queue priority.
use crate::{
    engine::SceneSettings,
    import::{LibraryScan, Track, path_key, tagged_id, under, unique_paths},
    profile::{Mood, SituationRule},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque},
    path::{Path, PathBuf},
    sync::Arc,
};
use url::Url;

pub const ENERGY: [&str; 3] = ["Calm", "Steady", "Intense"];
const MAX_WAIT: u8 = 3;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SourceMode {
    #[default]
    Both,
    Personal,
    YouTube,
}

impl SourceMode {
    fn includes(self, id: &str) -> bool {
        match self {
            Self::Both => true,
            Self::Personal => !id.starts_with("yt:"),
            Self::YouTube => id.starts_with("yt:"),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Request {
    pub id: String,
    pub next: bool,
    pub waited: u8,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Catalog {
    pub songs: Arc<Vec<Track>>,
    pub mode: SourceMode,
    pub folders: Vec<PathBuf>,
    pub singles: Vec<PathBuf>,
    pub requests: VecDeque<Request>,
    pub disliked: BTreeSet<String>,
    dislike_labels: Arc<BTreeMap<String, Track>>,
    pub genres: BTreeSet<String>,
    pub volume: f32,
    pub output_device: Option<String>,
    pub fade: f32,
    pub adaptive: bool,
    pub game: String,
    #[serde(default)]
    pub target_mode: Option<crate::game::TargetMode>,
    pub away: crate::engine::AwayMode,
    pub manual: u8,
    pub profiles: Arc<BTreeMap<String, SceneSettings>>,
    #[serde(skip)]
    pub visible: Arc<Vec<usize>>,
    #[serde(skip)]
    by_id: Arc<HashMap<String, usize>>,
    #[serde(skip)]
    disliked_recordings: Arc<BTreeSet<String>>,
}

impl Default for Catalog {
    fn default() -> Self {
        Self {
            songs: Arc::default(),
            mode: SourceMode::default(),
            folders: Vec::new(),
            singles: Vec::new(),
            requests: VecDeque::new(),
            disliked: BTreeSet::new(),
            dislike_labels: Arc::default(),
            genres: BTreeSet::new(),
            volume: 0.65,
            output_device: None,
            fade: 4.0,
            adaptive: true,
            game: String::new(),
            target_mode: Some(crate::game::TargetMode::Automatic),
            away: crate::engine::AwayMode::Continue,
            manual: 1,
            profiles: Arc::default(),
            visible: Arc::default(),
            by_id: Arc::default(),
            disliked_recordings: Arc::default(),
        }
    }
}

pub fn genres(value: &str) -> impl Iterator<Item = String> + '_ {
    value
        .split([',', ';'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_lowercase)
}

impl Track {
    fn keep_edits(&mut self, previous: &Self) {
        if previous.edited {
            self.genre.clone_from(&previous.genre);
            self.energy = previous.energy;
            self.edited = true;
        }
        if self.mood_override.is_none() {
            self.mood_override = previous.mood_override;
        }
        if previous.bpm_override {
            self.bpm = previous.bpm;
            self.bpm_override = true;
        }
    }

    pub fn soundtrack_mood(&self) -> Mood {
        self.mood_override.unwrap_or_else(|| {
            if self.tagged_mood == Mood::Any {
                Mood::infer("", &self.genre)
            } else {
                self.tagged_mood
            }
        })
    }

    pub fn fit(&self, rule: SituationRule) -> (u8, u8) {
        let mood_distance = if rule.mood == Mood::Any {
            0
        } else {
            rule.mood.distance(self.soundtrack_mood())
        };
        (self.energy.abs_diff(rule.energy), mood_distance)
    }

    pub fn video_id(&self) -> Option<&str> {
        self.id
            .strip_prefix("yt:")
            .filter(|key| valid_video_id(key))
    }

    pub fn link(&self) -> Option<String> {
        self.video_id()
            .map(|key| format!("https://music.youtube.com/watch?v={key}"))
    }

    pub fn from_link(
        raw: &str,
        title: &str,
        artist: &str,
        genre: &str,
        energy: u8,
    ) -> Option<Self> {
        let url = Url::parse(raw.trim()).ok()?;
        if url.scheme() != "https" || title.trim().is_empty() {
            return None;
        }
        let key = match (url.host_str()?, url.path()) {
            (
                "music.youtube.com" | "youtube.com" | "www.youtube.com" | "m.youtube.com",
                "/watch",
            ) => url.query_pairs().find(|(k, _)| k == "v")?.1.into_owned(),
            ("youtu.be", path) => path.strip_prefix('/')?.to_owned(),
            _ => return None,
        };
        valid_video_id(&key).then(|| Self {
            id: format!("yt:{key}"),
            title: title.trim().into(),
            artist: artist.trim().into(),
            genre: genre.trim().into(),
            energy: energy.min(2),
            ..Self::default()
        })
    }
}

fn valid_video_id(key: &str) -> bool {
    key.len() == 11
        && key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

impl Catalog {
    pub fn find(&self, id: &str) -> Option<&Track> {
        self.by_id.get(id).and_then(|&i| self.songs.get(i))
    }

    pub fn disliked_track(&self, id: &str) -> Option<&Track> {
        self.find(id).or_else(|| self.dislike_labels.get(id))
    }

    pub fn set_mode(&mut self, mode: SourceMode) {
        self.mode = mode;
        self.refresh();
    }

    pub fn in_source(&self, song: &Track) -> bool {
        self.mode.includes(&song.id)
    }

    pub fn active_requests(&self) -> impl Iterator<Item = &Request> + Clone {
        self.requests.iter().filter(|r| self.mode.includes(&r.id))
    }

    pub fn is_disliked(&self, song: &Track) -> bool {
        if self.disliked.contains(&song.id) || self.disliked_recordings.contains(&song.id) {
            return true;
        }
        !self.disliked.is_empty()
            && song.id.starts_with("yt:")
            && tagged_id(&song.artist, &song.title).is_some_and(|key| {
                self.disliked.contains(&key) || self.disliked_recordings.contains(&key)
            })
    }

    pub fn allowed(&self, song: &Track) -> bool {
        !self.is_disliked(song)
            && (self.genres.is_empty() || !genres(&song.genre).any(|g| self.genres.contains(&g)))
    }

    pub fn playable(&self, id: &str) -> Option<&Track> {
        self.find(id)
            .filter(|s| self.in_source(s) && self.allowed(s))
    }

    pub fn refresh(&mut self) {
        self.by_id = Arc::new(
            self.songs
                .iter()
                .enumerate()
                .map(|(i, s)| (s.id.clone(), i))
                .collect(),
        );
        // Keep exclusions restorable after a folder is removed, without retaining its path.
        self.dislike_labels = Arc::new(
            self.disliked
                .iter()
                .filter_map(|id| {
                    let song = self.disliked_track(id)?;
                    let label = Track {
                        id: id.clone(),
                        title: song.title.clone(),
                        artist: song.artist.clone(),
                        genre: song.genre.clone(),
                        ..Track::default()
                    };
                    Some((id.clone(), label))
                })
                .collect(),
        );
        // A link and a tagged local file can refer to the same song.
        self.disliked_recordings = Arc::new(
            self.dislike_labels
                .values()
                .filter_map(|song| tagged_id(&song.artist, &song.title))
                .collect(),
        );
        self.visible = Arc::new(
            self.songs
                .iter()
                .enumerate()
                .filter(|(_, s)| self.in_source(s) && self.allowed(s))
                .map(|(i, _)| i)
                .collect(),
        );
        let mut queue = std::mem::take(&mut self.requests);
        // A source switch hides pending requests. Exclusions remove them in every mode.
        queue.retain(|r| self.find(&r.id).is_some_and(|song| self.allowed(song)));
        self.requests = queue;
    }

    pub fn merge(&mut self, additions: Vec<Track>) -> usize {
        let before = self.songs.len();
        let songs = Arc::make_mut(&mut self.songs);
        let index = Arc::make_mut(&mut self.by_id);
        for mut track in additions {
            if let Some(&i) = index.get(&track.id) {
                track.keep_edits(&songs[i]);
                songs[i] = track;
            } else {
                index.insert(track.id.clone(), songs.len());
                songs.push(track);
            }
        }
        songs.sort_by_cached_key(|s| s.title.to_lowercase());
        self.refresh();
        self.songs.len() - before
    }

    /// Older libraries stored individual songs without their original folder selections.
    pub fn migrate_paths(&mut self) {
        self.folders = unique_paths(std::mem::take(&mut self.folders));
        for song in self.songs.iter() {
            if !song.id.starts_with("yt:")
                && !self.folders.iter().any(|root| under(&song.path, root))
            {
                self.singles.push(song.path.clone());
            }
        }
        self.singles = unique_paths(std::mem::take(&mut self.singles));
    }

    /// Reconcile a complete scan, keeping online links and temporarily inaccessible files.
    pub fn sync_library(
        &mut self,
        folders: Vec<PathBuf>,
        singles: Vec<PathBuf>,
        scan: LibraryScan,
    ) {
        self.folders = unique_paths(folders);
        self.singles = unique_paths(singles);
        // An unplugged drive can make thousands of individual files unreachable at once.
        let selected: HashSet<_> = self
            .folders
            .iter()
            .chain(&self.singles)
            .map(|path| path_key(path))
            .collect();
        let offline: HashSet<_> = scan.unavailable.iter().map(|path| path_key(path)).collect();
        let covered =
            |key: &Path, roots: &HashSet<PathBuf>| key.ancestors().any(|part| roots.contains(part));
        let mut tracks = scan.tracks;
        let mut seen = HashSet::new();
        tracks.retain(|song| {
            covered(&path_key(&song.path), &selected) && seen.insert(song.id.clone())
        });
        for song in &mut tracks {
            if let Some(previous) = self.find(&song.id) {
                song.keep_edits(previous);
            }
        }

        for previous in self.songs.iter() {
            if seen.contains(&previous.id) {
                continue;
            }
            if previous.id.starts_with("yt:") {
                tracks.push(previous.clone());
            } else if !offline.is_empty() {
                let key = path_key(&previous.path);
                if covered(&key, &selected) && covered(&key, &offline) {
                    tracks.push(previous.clone());
                }
            }
        }
        tracks.sort_by_cached_key(|song| song.title.to_lowercase());
        self.songs = Arc::new(tracks);
        self.refresh();
    }

    pub fn remove(&mut self, id: &str) {
        let Some(&index) = self.by_id.get(id) else {
            return;
        };
        let song = Arc::make_mut(&mut self.songs).remove(index);
        if !song.path.as_os_str().is_empty() {
            self.singles.retain(|file| !under(file, &song.path));
        }
        self.refresh();
    }

    pub fn edit(
        &mut self,
        id: &str,
        genre: String,
        energy: u8,
        bpm: Option<f32>,
        mood: Option<Mood>,
    ) {
        if let Some(&i) = self.by_id.get(id) {
            let song = &mut Arc::make_mut(&mut self.songs)[i];
            song.genre = genre;
            song.energy = energy.min(2);
            song.edited = true;
            // Saving an unchanged imported tempo keeps the track linked to future tag updates.
            song.bpm_override = bpm.is_some() && (song.bpm_override || bpm != song.bpm);
            song.bpm = bpm;
            song.mood_override = mood;
            self.refresh();
        }
    }

    pub fn queue(&mut self, id: String, next: bool) {
        if self.playable(&id).is_none() {
            return;
        }
        self.requests.retain(|r| r.id != id);
        let request = Request {
            id,
            next,
            waited: 0,
        };
        if next {
            self.requests.push_front(request)
        } else {
            self.requests.push_back(request)
        }
    }

    pub fn queue_playlist_next(&mut self, ordered_ids: &[String]) -> usize {
        let mut seen = HashSet::new();
        let songs: Vec<_> = ordered_ids
            .iter()
            .filter(|id| self.playable(id).is_some() && seen.insert(id.as_str()))
            .cloned()
            .collect();
        self.requests
            .retain(|item| !seen.contains(item.id.as_str()));
        let count = songs.len();
        for id in songs.into_iter().rev() {
            self.requests.push_front(Request {
                id,
                next: true,
                waited: 0,
            });
        }
        count
    }

    pub fn played(&mut self, id: &str) {
        self.requests.retain(|r| r.id != id);
        for pending in &mut self.requests {
            if !pending.next && self.mode.includes(&pending.id) {
                pending.waited = pending.waited.saturating_add(1);
            }
        }
    }

    /// Explicit requests have priority. Smart requests can defer for three selections.
    #[cfg(test)]
    fn pick(
        &self,
        energy: u8,
        history: &VecDeque<String>,
        unavailable: &BTreeSet<String>,
    ) -> Option<&Track> {
        self.pick_matching(
            SituationRule {
                energy,
                mood: Mood::Any,
            },
            history,
            unavailable,
        )
    }

    pub fn pick_matching(
        &self,
        rule: SituationRule,
        history: &VecDeque<String>,
        unavailable: &BTreeSet<String>,
    ) -> Option<&Track> {
        let pending = self
            .active_requests()
            .filter(|r| !unavailable.contains(&r.id))
            .filter_map(|r| self.playable(&r.id).map(|song| (r, song)));
        if let Some((_, song)) = pending
            .clone()
            .find(|(r, _)| r.next || r.waited >= MAX_WAIT)
            .or_else(|| pending.clone().find(|(_, song)| song.fit(rule) == (0, 0)))
        {
            return Some(song);
        }

        // Choose a different recording first. Alternate sources at equal intensity.
        let current = history.front().and_then(|id| self.find(id));
        let prefer_link = self.mode == SourceMode::Both
            && history.front().is_some_and(|id| !id.starts_with("yt:"));
        let repeated = |song: &Track| {
            current.is_some_and(|last| {
                last.id == song.id
                    || (!last.artist.is_empty()
                        && !last.title.is_empty()
                        && last.artist.eq_ignore_ascii_case(&song.artist)
                        && last.title.eq_ignore_ascii_case(&song.title))
            })
        };
        let mut best = None;
        let mut score = None;
        let start = history
            .front()
            .and_then(|id| self.by_id.get(id))
            .map_or(0, |i| i + 1);
        let split = self.visible.partition_point(|&i| i < start);
        for &i in self.visible[split..].iter().chain(&self.visible[..split]) {
            let song = &self.songs[i];
            if unavailable.contains(&song.id) || self.requests.iter().any(|r| r.id == song.id) {
                continue;
            }
            let rank = (
                repeated(song),
                song.fit(rule),
                self.mode == SourceMode::Both && song.id.starts_with("yt:") != prefer_link,
                history
                    .iter()
                    .position(|id| id == &song.id)
                    .map_or(0, |idx| history.len() - idx),
            );
            if score.is_none_or(|old| rank < old) {
                score = Some(rank);
                best = Some(song);
                if rank == (false, (0, 0), false, 0) {
                    break;
                }
            }
        }
        let waiting = pending
            .map(|(_, song)| song)
            .min_by_key(|song| (repeated(song), song.fit(rule)));
        match (best, waiting) {
            (Some(s), Some(request))
                if (repeated(request), request.fit(rule)) <= (repeated(s), s.fit(rule)) =>
            {
                Some(request)
            }
            (Some(s), _) => Some(s),
            (None, request) => request,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn link() -> Track {
        Track::from_link("https://youtu.be/01234567890", "Link", "Singer", "Dance", 0).unwrap()
    }

    fn local(id: &str, path: &str) -> Track {
        Track {
            id: id.into(),
            path: path.into(),
            title: id.into(),
            ..Track::default()
        }
    }

    fn library() -> Catalog {
        let mut c = Catalog::default();
        c.merge(vec![
            Track {
                id: "a".into(),
                genre: "Metal, Rock".into(),
                energy: 2,
                ..Track::default()
            },
            Track {
                id: "b".into(),
                genre: "Jazz".into(),
                energy: 0,
                ..Track::default()
            },
            Track {
                id: "c".into(),
                genre: "Pop".into(),
                energy: 0,
                ..Track::default()
            },
        ]);
        c
    }

    #[test]
    fn scenario_mood_distinguishes_tracks_of_the_same_energy() {
        let mut db = Catalog::default();
        let track = |id: &str, mood| Track {
            id: id.into(),
            title: id.into(),
            energy: 2,
            mood_override: Some(mood),
            ..Default::default()
        };
        db.merge(vec![track("epic", Mood::Epic), track("tense", Mood::Tense)]);
        let rule = SituationRule {
            energy: 2,
            mood: Mood::Tense,
        };
        let history = VecDeque::new();
        let unavailable = BTreeSet::new();
        assert_eq!(
            db.pick_matching(rule, &history, &unavailable).unwrap().id,
            "tense"
        );
        db.queue("epic".into(), true);
        assert_eq!(
            db.pick_matching(rule, &history, &unavailable).unwrap().id,
            "epic"
        );
    }

    #[test]
    fn ordered_playlist_keeps_its_order_and_filters_exclusions() {
        let mut db = library();
        db.queue("c".into(), false);
        db.disliked.insert("b".into());
        db.refresh();
        assert_eq!(
            db.queue_playlist_next(&["a".into(), "b".into(), "c".into(), "a".into()]),
            2
        );
        assert_eq!(
            db.active_requests()
                .map(|request| request.id.as_str())
                .collect::<Vec<_>>(),
            ["a", "c"]
        );
        assert!(db.active_requests().all(|request| request.next));
    }

    #[test]
    fn smart_wait_is_bounded_and_next_wins() {
        let mut c = library();
        let history = VecDeque::new();
        let bad = BTreeSet::new();
        c.queue("a".into(), false);
        assert_eq!(c.pick(2, &history, &bad).unwrap().id, "a");
        for _ in 0..3 {
            let id = c.pick(0, &history, &bad).unwrap().id.clone();
            assert_ne!(id, "a");
            c.played(&id);
        }
        assert_eq!(c.pick(0, &history, &bad).unwrap().id, "a");
        c.queue("c".into(), true);
        assert_eq!(c.pick(2, &history, &bad).unwrap().id, "c");
    }
    #[test]
    fn bans_survive_reimport_and_reload() {
        let mut c = library();
        c.queue("a".into(), true);
        c.queue("b".into(), false);
        c.genres.extend(genres(" ROCK "));
        c.disliked.insert("b".into());
        c.refresh();
        assert!(c.requests.is_empty());
        let mut loaded: Catalog =
            serde_json::from_str(&serde_json::to_string(&c).unwrap()).unwrap();
        loaded.refresh();
        loaded.merge(library().songs.as_ref().clone());
        loaded.queue("b".into(), true);
        assert_eq!(loaded.visible.len(), 1);
        assert!(loaded.requests.is_empty());
        assert_eq!(
            loaded
                .pick(2, &VecDeque::new(), &BTreeSet::new())
                .unwrap()
                .id,
            "c"
        );
        loaded.disliked.insert("c".into());
        loaded.refresh();
        assert!(loaded.pick(0, &VecDeque::new(), &BTreeSet::new()).is_none());
    }
    #[test]
    fn links_use_only_the_official_host_and_canonical_id() {
        let add = |s| Track::from_link(s, "Title", "", "", 0);
        assert!(add("https://music.youtube.com.example.org/watch?v=01234567890").is_none());
        assert!(add("https://youtu.be/abc").is_none());
        let song = add("https://youtu.be/01234567890?extra=x").unwrap();
        assert_eq!(
            song.link().unwrap(),
            "https://music.youtube.com/watch?v=01234567890"
        );
        assert_eq!(
            song.id,
            add("https://music.youtube.com/watch?v=01234567890")
                .unwrap()
                .id
        );
    }
    #[test]
    fn dislike_covers_matching_copies_across_sources() {
        let mut db = Catalog::default();
        let link = Track::from_link(
            "https://youtu.be/01234567890",
            "My Title",
            "My Artist",
            "Rock",
            1,
        )
        .unwrap();
        let local = Track {
            id: tagged_id("my artist", "my title").unwrap(),
            title: "my title".into(),
            artist: "my artist".into(),
            ..Default::default()
        };
        db.merge(vec![local.clone(), link.clone()]);
        db.queue(local.id.clone(), true);
        db.disliked.insert(link.id);
        db.refresh();
        assert!(db.visible.is_empty() && db.requests.is_empty());
        db.disliked.clear();
        db.disliked.insert(local.id);
        db.refresh();
        assert!(db.visible.is_empty());
    }

    #[test]
    fn moving_a_request_does_not_duplicate_it() {
        let mut c = library();
        c.queue("a".into(), false);
        c.queue("a".into(), true);
        assert_eq!(c.requests.len(), 1);
        c.edit("a", "Pop".into(), 1, None, None);
        c.genres.insert("pop".into());
        c.refresh();
        assert!(c.requests.is_empty());
    }

    #[test]
    fn requests_wait_while_their_source_is_disabled_but_exclusions_remove_them() {
        let mut db = library();
        let yt = link();
        db.merge(vec![yt.clone()]);
        db.queue("b".into(), false);
        db.queue(yt.id.clone(), true);
        db.set_mode(SourceMode::Personal);
        assert_eq!(db.visible.len(), 3);
        assert!(db.playable(&yt.id).is_none());
        assert_eq!(db.active_requests().next().unwrap().id, "b");
        assert_eq!(
            db.pick(0, &VecDeque::new(), &BTreeSet::new()).unwrap().id,
            "b"
        );
        db.set_mode(SourceMode::YouTube);
        db.queue("a".into(), true);
        assert_eq!(db.requests.len(), 2);
        assert_eq!(db.visible.len(), 1);
        assert_eq!(
            db.pick(2, &VecDeque::new(), &BTreeSet::new()).unwrap().id,
            yt.id
        );
        db.played(&yt.id);
        assert_eq!(db.requests.front().unwrap().waited, 0);
        db.genres.insert("jazz".into());
        db.set_mode(SourceMode::Both);
        assert!(db.requests.is_empty());
        db.queue(yt.id.clone(), false);
        db.set_mode(SourceMode::Personal);
        db.disliked.insert(yt.id);
        db.refresh();
        assert!(db.requests.is_empty());
    }

    #[test]
    fn mixed_rotation_prefers_intensity_then_alternates_sources_without_repeats() {
        let mut db = library();
        let yt = link();
        db.merge(vec![yt.clone()]);
        let from_local = VecDeque::from(["b".into()]);
        let from_link = VecDeque::from([yt.id.clone()]);
        let ok = BTreeSet::new();
        assert_eq!(db.pick(0, &from_local, &ok).unwrap().id, yt.id);
        assert_eq!(db.pick(2, &from_local, &ok).unwrap().id, "a");
        assert_eq!(db.pick(0, &from_link, &ok).unwrap().id, "b");
        let unavailable = BTreeSet::from(["c".into(), yt.id]);
        assert_eq!(db.pick(0, &from_local, &unavailable).unwrap().id, "a");
    }

    #[test]
    fn older_library_migrates_and_saves_playback_preferences() {
        let yt = link();
        let mut db: Catalog = serde_json::from_value(serde_json::json!({
            "songs": [local("one","D:/Audio/one.wav"), local("two","D:/Other/two.wav"), yt]
        }))
        .unwrap();
        assert_eq!(db.mode, SourceMode::Both);
        assert_eq!(db.output_device, None);
        db.folders.push("d:/audio".into());
        db.migrate_paths();
        db.migrate_paths();
        assert_eq!(db.singles, [PathBuf::from("D:/Other/two.wav")]);
        db.set_mode(SourceMode::YouTube);
        db.output_device = Some("USB audio".into());
        let mut loaded: Catalog =
            serde_json::from_slice(&serde_json::to_vec(&db).unwrap()).unwrap();
        loaded.refresh();
        assert_eq!(loaded.mode, SourceMode::YouTube);
        assert_eq!(loaded.output_device.as_deref(), Some("USB audio"));
        assert_eq!(loaded.visible.len(), 1);
        assert_eq!(loaded.folders, db.folders);
        assert_eq!(loaded.singles, db.singles);
    }

    #[test]
    fn folder_sync_keeps_loose_files_links_offline_tracks_and_prior_edits() {
        let mut db = Catalog::default();
        let yt = link();
        let loose = local("loose", "D:/one.wav");
        db.merge(vec![
            yt.clone(),
            loose.clone(),
            local("gone", "D:/Music/gone.wav"),
            local("keep", "D:/Music/old.wav"),
            local("offline", "E:/Music/CD/copied.wav"),
            local("removed", "F:/Audio/removed.wav"),
        ]);
        db.edit("keep", "Ambient".into(), 2, None, None);
        db.queue("gone".into(), true);
        db.queue("offline".into(), false);
        db.disliked.insert("removed".into());
        db.refresh();
        db.sync_library(
            vec!["D:/Music".into(), "E:/Music".into()],
            vec![loose.path.clone()],
            LibraryScan {
                tracks: vec![local("keep", "D:/Music/new.wav"), loose],
                unavailable: vec!["e:/music".into(), "F:/Audio".into()],
                ..Default::default()
            },
        );
        assert_eq!(db.songs.len(), 4);
        assert!(db.find(&yt.id).is_some());
        assert!(db.find("gone").is_none() && db.find("removed").is_none());
        assert_eq!(db.requests.len(), 1);
        assert_eq!(db.requests[0].id, "offline");
        let keep = db.find("keep").unwrap();
        assert!(keep.path.ends_with("new.wav"));
        assert_eq!((&*keep.genre, keep.energy), ("Ambient", 2));
        let removed = db.disliked_track("removed").unwrap();
        assert!(removed.path.as_os_str().is_empty());
        db.remove("loose");
        assert!(db.singles.is_empty() && db.find("loose").is_none());
        db.merge(vec![local("removed", "F:/Audio/removed.wav")]);
        assert!(db.playable("removed").is_none());
        db.disliked.clear();
        db.refresh();
        assert!(db.playable("removed").is_some());
    }

    #[test]
    fn rescans_update_automatic_tags_and_tempo_but_keep_user_overrides() {
        let mut db = Catalog::default();
        let inputs = |bpm: f32, genre: &str, energy| {
            ["edited", "auto", "manual"]
                .into_iter()
                .map(|id| Track {
                    bpm: Some(bpm),
                    genre: genre.into(),
                    energy,
                    ..local(id, &format!("D:/Music/{id}.wav"))
                })
                .collect()
        };
        db.merge(inputs(70., "Ambient", 0));
        db.edit("edited", "Custom".into(), 1, Some(70.), None);
        db.edit("manual", "Custom".into(), 1, Some(117.5), None);
        let mut db: Catalog = serde_json::from_slice(&serde_json::to_vec(&db).unwrap()).unwrap();
        db.refresh();
        db.edit("manual", "Other".into(), 2, Some(117.5), None);
        db.merge(inputs(142., "Metal", 2));
        let check = |db: &Catalog, bpm: f32, genre: &str, energy| {
            let edited = db.find("edited").unwrap();
            let automatic = db.find("auto").unwrap();
            let manual = db.find("manual").unwrap();
            assert!(edited.edited && !automatic.edited);
            assert!(manual.bpm_override && !edited.bpm_override);
            assert_eq!(manual.bpm, Some(117.5));
            assert_eq!((edited.genre.as_str(), edited.energy), ("Custom", 1));
            assert_eq!(
                (automatic.genre.as_str(), automatic.energy),
                (genre, energy)
            );
            assert_eq!((edited.bpm, automatic.bpm), (Some(bpm), Some(bpm)));
        };
        check(&db, 142., "Metal", 2);
        db.sync_library(
            vec!["D:/Music".into()],
            vec![],
            LibraryScan {
                tracks: inputs(84., "Chill", 0),
                ..Default::default()
            },
        );
        check(&db, 84., "Chill", 0);
        db.edit("manual", "Other".into(), 2, None, None);
        db.merge(inputs(97., "Pop", 1));
        assert_eq!(db.find("manual").unwrap().bpm, Some(97.));
        assert!(!db.find("manual").unwrap().bpm_override);
    }
}
