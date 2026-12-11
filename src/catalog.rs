//! Bardwidth 0.1.0 | Library, exclusions and queue priority.
use crate::import::{Track, tagged_id};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeSet, HashMap, VecDeque},
    sync::Arc,
};
use url::Url;

pub const ENERGY: [&str; 3] = ["Calm", "Steady", "Intense"];
const MAX_WAIT: u8 = 3;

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
    pub requests: VecDeque<Request>,
    pub disliked: BTreeSet<String>,
    pub genres: BTreeSet<String>,
    pub volume: f32,
    pub fade: f32,
    pub adaptive: bool,
    pub game: String,
    pub manual: u8,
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
            requests: VecDeque::new(),
            disliked: BTreeSet::new(),
            genres: BTreeSet::new(),
            volume: 0.65,
            fade: 4.0,
            adaptive: false,
            game: String::new(),
            manual: 1,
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
    pub fn link(&self) -> Option<String> {
        let key = self.id.strip_prefix("yt:")?;
        valid_video_id(key).then(|| format!("https://music.youtube.com/watch?v={key}"))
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

    pub fn is_disliked(&self, song: &Track) -> bool {
        if self.disliked.contains(&song.id) || self.disliked_recordings.contains(&song.id) {
            return true;
        }
        !self.disliked_recordings.is_empty()
            && song.id.starts_with("yt:")
            && tagged_id(&song.artist, &song.title)
                .is_some_and(|key| self.disliked_recordings.contains(&key))
    }

    pub fn allowed(&self, song: &Track) -> bool {
        !self.is_disliked(song)
            && (self.genres.is_empty() || !genres(&song.genre).any(|g| self.genres.contains(&g)))
    }

    pub fn playable(&self, id: &str) -> Option<&Track> {
        self.find(id).filter(|s| self.allowed(s))
    }

    pub fn refresh(&mut self) {
        self.by_id = Arc::new(
            self.songs
                .iter()
                .enumerate()
                .map(|(i, s)| (s.id.clone(), i))
                .collect(),
        );
        // A link and a tagged local file can refer to the same song.
        self.disliked_recordings = Arc::new(
            self.disliked
                .iter()
                .filter_map(|id| self.find(id))
                .filter_map(|song| tagged_id(&song.artist, &song.title))
                .collect(),
        );
        self.visible = Arc::new(
            self.songs
                .iter()
                .enumerate()
                .filter(|(_, s)| self.allowed(s))
                .map(|(i, _)| i)
                .collect(),
        );
        let mut queue = std::mem::take(&mut self.requests);
        queue.retain(|r| self.playable(&r.id).is_some());
        self.requests = queue;
    }

    pub fn merge(&mut self, additions: Vec<Track>) -> usize {
        let before = self.songs.len();
        let songs = Arc::make_mut(&mut self.songs);
        let index = Arc::make_mut(&mut self.by_id);
        for track in additions {
            if let Some(&i) = index.get(&track.id) {
                // Preserve the user's genre and intensity edits on a rescan.
                songs[i].path = track.path;
                songs[i].duration_secs = track.duration_secs;
            } else {
                index.insert(track.id.clone(), songs.len());
                songs.push(track);
            }
        }
        songs.sort_by_cached_key(|s| s.title.to_lowercase());
        self.refresh();
        self.songs.len() - before
    }

    pub fn edit(&mut self, id: &str, genre: String, energy: u8) {
        if let Some(&i) = self.by_id.get(id) {
            let song = &mut Arc::make_mut(&mut self.songs)[i];
            song.genre = genre;
            song.energy = energy.min(2);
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

    pub fn played(&mut self, id: &str) {
        self.requests.retain(|r| r.id != id);
        for pending in &mut self.requests {
            if !pending.next {
                pending.waited = pending.waited.saturating_add(1);
            }
        }
    }

    /// Explicit requests have priority. Smart requests can defer for three selections.
    pub fn pick(
        &self,
        energy: u8,
        history: &VecDeque<String>,
        unavailable: &BTreeSet<String>,
    ) -> Option<&Track> {
        let ready = |r: &&Request| !unavailable.contains(&r.id);
        let pending = self.requests.iter().filter(ready);
        if let Some(r) = pending
            .clone()
            .find(|r| r.next || r.waited >= MAX_WAIT)
            .or_else(|| {
                pending
                    .clone()
                    .find(|r| self.find(&r.id).is_some_and(|s| s.energy == energy))
            })
        {
            return self.playable(&r.id);
        }

        // Favor local audio in continuous play. Keep recent titles out of rotation
        // when there is another suitable option at the same energy.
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
                song.id.starts_with("yt:"),
                history.front() == Some(&song.id),
                song.energy.abs_diff(energy),
                history
                    .iter()
                    .position(|id| id == &song.id)
                    .map_or(0, |idx| history.len() - idx),
            );
            if score.is_none_or(|old| rank < old) {
                score = Some(rank);
                best = Some(song);
                if rank == (false, false, 0, 0) {
                    break;
                }
            }
        }
        let waiting = pending
            .filter_map(|r| self.playable(&r.id))
            .min_by_key(|song| song.energy.abs_diff(energy));
        match (best, waiting) {
            (Some(s), Some(request)) if history.front() == Some(&s.id) || s.link().is_some() => {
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
        c.edit("a", "Pop".into(), 1);
        c.genres.insert("pop".into());
        c.refresh();
        assert!(c.requests.is_empty());
    }
}
