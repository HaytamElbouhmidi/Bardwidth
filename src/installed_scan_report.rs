//! Bardwidth v0.16.0 | Explain bounded launcher scans without dropping saved games.

use super::DetectedGame;
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::{Path, PathBuf},
    rc::Rc,
};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ScanReport {
    pub games: Vec<DetectedGame>,
    pub launchers: Vec<LauncherReport>,
    pub availability: BTreeMap<String, SavedGameStatus>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LauncherReport {
    pub id: String,
    pub name: String,
    pub games_found: usize,
    pub locations_checked: usize,
    pub locations_present: usize,
    pub records_checked: usize,
    pub unreadable_records: usize,
    pub unrecognized_records: usize,
    pub unavailable_installs: usize,
    pub scan_limited: bool,
}

fn plural(count: usize) -> &'static str {
    if count == 1 { "" } else { "s" }
}

impl LauncherReport {
    pub fn needs_attention(&self) -> bool {
        self.unreadable_records > 0
            || self.unrecognized_records > 0
            || self.unavailable_installs > 0
            || self.scan_limited
    }

    pub fn status(&self) -> &'static str {
        if self.needs_attention() {
            "Some locations or records need attention"
        } else if self.locations_present == 0 && self.games_found == 0 {
            "No launcher library found"
        } else if self.games_found == 0 {
            "Checked, no supported games found"
        } else {
            "Scan complete"
        }
    }

    pub fn detail(&self) -> String {
        let mut detail = format!(
            "{} game{} found. {} of {} location{} available.",
            self.games_found,
            plural(self.games_found),
            self.locations_present,
            self.locations_checked,
            plural(self.locations_checked)
        );
        if self.unreadable_records > 0 {
            detail.push_str(&format!(
                " {} record{} or folder{} could not be read.",
                self.unreadable_records,
                plural(self.unreadable_records),
                plural(self.unreadable_records)
            ));
        }
        if self.unrecognized_records > 0 {
            detail.push_str(&format!(
                " {} record{} or game program{} could not be recognized.",
                self.unrecognized_records,
                plural(self.unrecognized_records),
                plural(self.unrecognized_records)
            ));
        }
        if self.unavailable_installs > 0 {
            detail.push_str(&format!(
                " {} saved installation location{} {} unavailable.",
                self.unavailable_installs,
                plural(self.unavailable_installs),
                if self.unavailable_installs == 1 {
                    "was"
                } else {
                    "were"
                }
            ));
        }
        if self.scan_limited {
            detail.push_str(" A scan limit was reached, so some entries were not checked.");
        }
        detail
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SavedGameStatus {
    FoundThisScan,
    LocationUnavailable,
    NotSeenThisScan,
    NoSavedLocation,
}

impl SavedGameStatus {
    pub fn label(self) -> &'static str {
        match self {
            Self::FoundThisScan => "Found in the latest scan",
            Self::LocationUnavailable => "Saved game location unavailable",
            Self::NotSeenThisScan => "Saved game, not found in the latest scan",
            Self::NoSavedLocation => "Saved game, installation location unknown",
        }
    }
}

impl ScanReport {
    /// Evaluate after scanning. A missing location does not establish uninstallation.
    pub fn saved_game_status(&self, game: &DetectedGame) -> SavedGameStatus {
        if self.games.iter().any(|found| found.id == game.id) {
            SavedGameStatus::FoundThisScan
        } else if game.install_paths.is_empty() {
            SavedGameStatus::NoSavedLocation
        } else if game.install_paths.iter().any(|path| path.is_dir()) {
            SavedGameStatus::NotSeenThisScan
        } else {
            SavedGameStatus::LocationUnavailable
        }
    }

    pub fn summary(&self) -> String {
        let attention = self
            .launchers
            .iter()
            .filter(|launcher| launcher.needs_attention())
            .count();
        if attention == 0 {
            format!(
                "Found {} game{} in this scan.",
                self.games.len(),
                plural(self.games.len())
            )
        } else {
            format!(
                "Found {} game{}. {attention} launcher report{} need{} attention.",
                self.games.len(),
                plural(self.games.len()),
                plural(attention),
                if attention == 1 { "s" } else { "" }
            )
        }
    }
}

#[derive(Clone, Copy)]
pub(super) enum Issue {
    Unreadable,
    Unrecognized,
    UnavailableInstall,
    Limit,
}

#[derive(Default)]
pub(super) struct Audit {
    pub report: LauncherReport,
    games: BTreeSet<String>,
    locations: BTreeSet<PathBuf>,
}

thread_local! {
    // Read helpers run on the scan worker. An explicit scope keeps parallel tests isolated.
    static CURRENT: RefCell<Option<Rc<RefCell<Audit>>>> = const { RefCell::new(None) };
}

pub(super) struct Scope {
    current: Rc<RefCell<Audit>>,
    previous: Option<Rc<RefCell<Audit>>>,
}

impl Scope {
    pub fn new(id: &str, name: &str, locations: impl IntoIterator<Item = PathBuf>) -> Self {
        let current = Rc::new(RefCell::new(Audit {
            report: LauncherReport {
                id: id.into(),
                name: name.into(),
                ..LauncherReport::default()
            },
            ..Audit::default()
        }));
        let previous = CURRENT.replace(Some(current.clone()));
        let scope = Self { current, previous };
        for path in locations {
            location(&path);
        }
        scope
    }

    pub fn finish(self) -> Audit {
        let mut audit = self.current.borrow_mut();
        let mut result = std::mem::take(&mut *audit);
        result.report.games_found = result.games.len();
        result
    }
}

impl Drop for Scope {
    fn drop(&mut self) {
        CURRENT.replace(self.previous.take());
    }
}

fn update(operation: impl FnOnce(&mut Audit)) {
    CURRENT.with_borrow(|current| {
        if let Some(current) = current {
            operation(&mut current.borrow_mut());
        }
    });
}

pub(super) fn location(path: &Path) {
    update(|audit| {
        let canonical = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
        if !audit.locations.insert(super::comparable(&canonical)) {
            return;
        }
        audit.report.locations_checked += 1;
        match fs::metadata(path) {
            Ok(_) => audit.report.locations_present += 1,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(_) => audit.report.unreadable_records += 1,
        }
    });
}

pub(super) fn record() {
    update(|audit| audit.report.records_checked += 1);
}

pub(super) fn game(id: &str) {
    update(|audit| {
        audit.games.insert(id.to_owned());
    });
}

pub(super) fn issue(issue: Issue) {
    update(|audit| match issue {
        Issue::Unreadable => audit.report.unreadable_records += 1,
        Issue::Unrecognized => audit.report.unrecognized_records += 1,
        Issue::UnavailableInstall => audit.report.unavailable_installs += 1,
        Issue::Limit => audit.report.scan_limited = true,
    });
}

pub(super) fn io_error(error: &io::Error) {
    if error.kind() != io::ErrorKind::NotFound {
        issue(Issue::Unreadable);
    }
}

pub(super) fn limit(count: usize, maximum: usize) {
    if count > maximum {
        issue(Issue::Limit);
    }
}

pub(super) fn entries(path: &Path, maximum: usize) -> Vec<fs::DirEntry> {
    let mut output = Vec::new();
    let entries = match path.read_dir() {
        Ok(entries) => entries,
        Err(error) => {
            io_error(&error);
            return output;
        }
    };
    for (index, entry) in entries.take(maximum + 1).enumerate() {
        if index == maximum {
            issue(Issue::Limit);
            break;
        }
        match entry {
            Ok(entry) => output.push(entry),
            Err(error) => io_error(&error),
        }
    }
    output
}

impl Audit {
    pub fn merge(&mut self, other: Self) {
        self.games.extend(other.games);
        self.report.games_found = self.games.len();
        self.locations.extend(other.locations);
        self.report.locations_checked += other.report.locations_checked;
        self.report.locations_present += other.report.locations_present;
        self.report.records_checked += other.report.records_checked;
        self.report.unreadable_records += other.report.unreadable_records;
        self.report.unrecognized_records += other.report.unrecognized_records;
        self.report.unavailable_installs += other.report.unavailable_installs;
        self.report.scan_limited |= other.report.scan_limited;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_launcher_is_reported_even_when_another_source_found_games() {
        let dir = tempfile::tempdir().unwrap();
        let scope = Scope::new("riot", "Riot Games", [dir.path().to_path_buf()]);
        game("riot:league");
        game("riot:league");
        issue(Issue::Unrecognized);
        issue(Issue::Limit);
        let report = scope.finish().report;
        assert_eq!(report.games_found, 1);
        assert!(report.needs_attention());
        assert!(report.detail().contains("scan limit"));
        assert_eq!(report.locations_present, 1);
    }

    #[test]
    fn missing_optional_source_is_absent_without_a_permission_error() {
        let dir = tempfile::tempdir().unwrap();
        let scope = Scope::new("epic", "Epic Games", [dir.path().join("absent")]);
        io_error(&io::ErrorKind::NotFound.into());
        let report = scope.finish().report;
        assert!(!report.needs_attention());
        assert_eq!(report.status(), "No launcher library found");
    }

    #[test]
    fn saved_game_status_preserves_offline_and_unseen_games() {
        let dir = tempfile::tempdir().unwrap();
        let mut game = DetectedGame {
            id: "epic:example".into(),
            name: "Example".into(),
            executables: vec!["example.exe".into()],
            install_paths: vec![dir.path().to_path_buf()],
        };
        let mut report = ScanReport::default();
        assert_eq!(
            report.saved_game_status(&game),
            SavedGameStatus::NotSeenThisScan
        );
        game.install_paths = vec![dir.path().join("disconnected")];
        assert_eq!(
            report.saved_game_status(&game),
            SavedGameStatus::LocationUnavailable
        );
        report.games.push(game.clone());
        assert_eq!(
            report.saved_game_status(&game),
            SavedGameStatus::FoundThisScan
        );
        assert_eq!(report.games.len(), 1);
    }
}
