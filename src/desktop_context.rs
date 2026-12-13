//! Bardwidth 0.20.0 | Typed local activity hints with shared browser identities.

use crate::profile::Mood;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum ContextKind {
    Desktop,
    Game,
    #[default]
    Unknown,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum ActivityKind {
    #[default]
    Unknown,
    Game,
    TextEditing,
    CodeEditing,
    Document,
    Spreadsheet,
    Presentation,
    Reading,
    Browsing,
    FileBrowsing,
    Media,
    Communication,
    Desktop,
    #[cfg(any(target_os = "linux", test))]
    Shared,
}

/// Source identity is a candidate hint. Only system observations establish audible activity.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum SourceHint {
    #[default]
    None,
    MediaPage,
    MediaPlayer,
    CommunicationApp,
    RemoteSession,
    #[cfg(any(target_os = "linux", test))]
    SharedSource,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct DesktopContext {
    pub kind: ContextKind,
    pub generic_browser: bool,
    pub activity_kind: ActivityKind,
    pub source_hint: SourceHint,
    pub activity: &'static str,
    pub mood: Mood,
    pub energy: u8,
    pub source: &'static str,
    pub provisional: bool,
}

impl Default for DesktopContext {
    fn default() -> Self {
        Self::estimate("Calm baseline", "Screen context estimate")
    }
}

impl DesktopContext {
    fn estimate(activity: &'static str, source: &'static str) -> Self {
        Self {
            kind: ContextKind::Unknown,
            generic_browser: false,
            activity_kind: ActivityKind::Unknown,
            source_hint: SourceHint::None,
            activity,
            mood: Mood::Ambient,
            energy: 0,
            source,
            provisional: true,
        }
    }

    pub(crate) fn unavailable() -> Self {
        Self::estimate("Calm baseline", "Screen details unavailable")
    }

    pub(crate) fn idle() -> Self {
        Self {
            activity_kind: ActivityKind::Desktop,
            ..Self::estimate("Desktop idle", "Selected display foreground estimate")
        }
    }

    pub(crate) fn excluded() -> Self {
        Self::estimate(
            "Game excluded from sync",
            "Calm estimate without screen capture",
        )
    }

    #[cfg(any(target_os = "linux", test))]
    pub(crate) fn shared(pixels: Option<&[u8]>) -> Self {
        let mut context = if pixels.is_some_and(minimal_detail) {
            Self::estimate(
                "Blank or minimal screen",
                "Little detail in the current screen sample",
            )
        } else {
            Self::estimate("Shared screen", "Shared source context estimate")
        };
        context.activity_kind = ActivityKind::Shared;
        context.source_hint = SourceHint::SharedSource;
        context
    }
}

/// Titles remain local inputs. Only fixed activity and evidence labels leave this classifier.
pub(crate) fn classify(
    executable: Option<&str>,
    title: Option<&str>,
    recognized_game: bool,
    pixels: Option<&[u8]>,
) -> DesktopContext {
    let name = executable
        .unwrap_or_default()
        .chars()
        .take(128)
        .collect::<String>();
    let name = name
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    let name = name.strip_suffix(".exe").unwrap_or(&name);
    let title = title
        .unwrap_or_default()
        .chars()
        .take(512)
        .collect::<String>()
        .to_lowercase();
    let title = title.trim();
    let browser = crate::game_media::is_browser(name);
    let title = if browser {
        crate::game_media::browser_content_title(title)
    } else {
        title
    };
    let communication = matches!(
        name,
        "discord"
            | "discordcanary"
            | "discordptb"
            | "discord-canary"
            | "teams"
            | "ms-teams"
            | "msteams"
            | "skype"
            | "zoom"
            | "webex"
            | "webexmta"
    ) || (browser
        && [
            "google meet",
            "microsoft teams",
            "teams",
            "zoom",
            "discord",
            "webex",
        ]
        .iter()
        .any(|service| app_caption(title, service)));
    let player = matches!(name, "vlc" | "mpv" | "wmplayer" | "video.ui" | "totem");
    let media_page = browser
        && ["youtube", "twitch", "netflix", "vimeo", "kick"]
            .iter()
            .any(|service| app_caption(title, service));
    let remote = crate::game_media::classify(name, title)
        .is_some_and(|context| context.source == crate::game_media::MediaSource::RemotePlay);
    let source_hint = if communication {
        SourceHint::CommunicationApp
    } else if player {
        SourceHint::MediaPlayer
    } else if media_page {
        SourceHint::MediaPage
    } else if remote {
        SourceHint::RemoteSession
    } else {
        SourceHint::None
    };
    let mut kind = ContextKind::Desktop;
    let mut generic_browser = false;
    let (activity, source) = if matches!(
        name,
        "notepad"
            | "notepad++"
            | "gedit"
            | "xed"
            | "kate"
            | "kwrite"
            | "leafpad"
            | "mousepad"
            | "textedit"
    ) {
        ("Text editing", "Text editor identity · focus estimate")
    } else if matches!(
        name,
        "code"
            | "code-insiders"
            | "codium"
            | "vscodium"
            | "sublime_text"
            | "subl"
            | "devenv"
            | "idea"
            | "idea64"
            | "pycharm"
            | "pycharm64"
            | "clion64"
            | "webstorm64"
            | "rider64"
            | "zed"
    ) {
        ("Text and code editing", "Editor identity · focus estimate")
    } else if matches!(name, "excel" | "scalc" | "numbers") {
        (
            "Spreadsheet work",
            "Spreadsheet app identity · focus estimate",
        )
    } else if matches!(name, "powerpnt" | "simpress" | "keynote") {
        (
            "Presentation work",
            "Presentation app identity · focus estimate",
        )
    } else if matches!(
        name,
        "winword" | "wordpad" | "swriter" | "abiword" | "pages" | "wps"
    ) {
        ("Document work", "Document app identity · focus estimate")
    } else if matches!(
        name,
        "acrord32" | "acrobat" | "sumatrapdf" | "okular" | "evince" | "zathura"
    ) {
        (
            "Reading a document",
            "Document viewer identity · focus estimate",
        )
    } else if browser && web_document(title) {
        ("Document work", "Document workspace title · focus estimate")
    } else if browser && matches!(title, "about:blank" | "blank page") {
        ("Blank browser page", "Browser page title · calm estimate")
    } else if recognized_game {
        kind = ContextKind::Game;
        if matches!(
            name,
            "leagueclient" | "leagueclientux" | "leagueclientuxrender"
        ) {
            ("Game menu", "League client identity · calm estimate")
        } else {
            ("Gameplay · reading cues", "Game identity · calm estimate")
        }
    } else if communication {
        (
            "Communication app",
            "App identity only · call activity not established",
        )
    } else if browser {
        generic_browser = true;
        if ["youtube", "twitch", "netflix", "vimeo"]
            .iter()
            .any(|service| app_caption(title, service))
        {
            ("Watching media", "Media page title · calm estimate")
        } else {
            ("Browsing", "Browser identity · calm estimate")
        }
    } else if let Some(activity) = file_activity(title) {
        (activity, "Foreground filename · focus estimate")
    } else if matches!(name, "soffice" | "soffice.bin" | "libreoffice") {
        ("Document work", "Office app identity · focus estimate")
    } else if matches!(
        name,
        "explorer" | "nautilus" | "dolphin" | "thunar" | "nemo" | "caja"
    ) {
        ("Browsing files", "File manager identity · calm estimate")
    } else if player {
        ("Watching media", "Media player identity · calm estimate")
    } else if matches!(
        name,
        "progman" | "plasmashell" | "gnome-shell" | "xfdesktop"
    ) {
        ("Desktop idle", "Desktop shell identity · calm estimate")
    } else {
        kind = ContextKind::Unknown;
        ("General activity", "Foreground app · calm estimate")
    };
    let mut context = DesktopContext {
        kind,
        generic_browser,
        source_hint,
        activity_kind: match activity {
            "Text editing" => ActivityKind::TextEditing,
            "Text and code editing" => ActivityKind::CodeEditing,
            "Document work" => ActivityKind::Document,
            "Spreadsheet work" => ActivityKind::Spreadsheet,
            "Presentation work" => ActivityKind::Presentation,
            "Reading a document" => ActivityKind::Reading,
            "Browsing" | "Blank browser page" => ActivityKind::Browsing,
            "Browsing files" => ActivityKind::FileBrowsing,
            "Watching media" => ActivityKind::Media,
            "Communication app" => ActivityKind::Communication,
            "Desktop idle" => ActivityKind::Desktop,
            _ if kind == ContextKind::Game => ActivityKind::Game,
            _ => ActivityKind::Unknown,
        },
        ..DesktopContext::estimate(activity, source)
    };
    if pixels.is_some_and(minimal_detail) {
        context.activity = if kind == ContextKind::Game {
            "Game screen with little detail"
        } else {
            "Blank or minimal screen"
        };
        context.source = "Little detail in the current screen sample";
    }
    context
}

fn app_caption(title: &str, app: &str) -> bool {
    title == app
        || [" - ", " \u{2013} ", " \u{2014} ", " | "]
            .iter()
            .any(|separator| title.ends_with(&format!("{separator}{app}")))
}

fn web_document(title: &str) -> bool {
    [
        "google docs",
        "google sheets",
        "google slides",
        "microsoft word",
        "word for the web",
        "notion",
    ]
    .iter()
    .any(|app| app_caption(title, app))
}

fn file_activity(title: &str) -> Option<&'static str> {
    let mut filename = title.trim_start_matches(['*', ' ']);
    for separator in [" - ", " \u{2013} ", " \u{2014} ", " | "] {
        if let Some((prefix, _)) = filename.split_once(separator) {
            filename = prefix;
        }
    }
    let filename = filename.rsplit(['/', '\\']).next()?.trim();
    let (stem, extension) = filename.rsplit_once('.')?;
    if stem.trim().is_empty() || stem.contains(['?', '\n', '\r']) {
        return None;
    }
    match extension {
        "doc" | "docx" | "odt" | "rtf" | "pages" => Some("Document work"),
        "txt" | "md" | "rst" | "log" | "ini" | "cfg" | "toml" | "yaml" | "yml" | "json" => {
            Some("Text editing")
        }
        "pdf" | "epub" => Some("Reading a document"),
        "xls" | "xlsx" | "ods" | "csv" => Some("Spreadsheet work"),
        "ppt" | "pptx" | "odp" | "key" => Some("Presentation work"),
        _ => None,
    }
}

fn minimal_detail(pixels: &[u8]) -> bool {
    if pixels.len() < 128 || pixels.len() > 4096 {
        return false;
    }
    let mut histogram = [0_usize; 256];
    for &pixel in pixels {
        histogram[usize::from(pixel)] += 1;
    }
    let peak = histogram
        .iter()
        .enumerate()
        .max_by_key(|(_, count)| **count)
        .map_or(0, |(value, _)| value);
    // An all-black result can be a failed capture, so it supplies no blank-screen evidence.
    peak >= 12
        && histogram[peak.saturating_sub(4)..=(peak + 4).min(255)]
            .iter()
            .sum::<usize>()
            * 100
            >= pixels.len() * 99
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_document_and_text_apps_have_a_nonempty_focus_estimate() {
        for (app, title, expected) in [
            ("WINWORD.EXE", "Design.docx - Word", "Document work"),
            ("notepad.exe", "todo.txt - Notepad", "Text editing"),
            (
                "code",
                "main.rs - Project - Visual Studio Code",
                "Text and code editing",
            ),
            ("unknown-editor", "Notes.txt - Editor", "Text editing"),
            ("unknown-editor", "Study.docx - Editor", "Document work"),
            ("excel.exe", "Data.xlsx - Excel", "Spreadsheet work"),
        ] {
            let context = classify(Some(app), Some(title), false, None);
            assert_eq!(context.kind, ContextKind::Desktop);
            assert!(!context.generic_browser);
            assert_eq!(context.activity, expected);
            assert_eq!(context.mood, Mood::Ambient);
            assert_eq!(context.energy, 0);
            assert!(context.provisional);
            assert!(!context.source.is_empty());
        }
    }

    #[test]
    fn typed_media_and_call_hints_remain_identity_estimates() {
        for (app, title, kind, hint) in [
            (
                "notepad.exe",
                "Notes.txt - Notepad",
                ActivityKind::TextEditing,
                SourceHint::None,
            ),
            (
                "winword.exe",
                "Notes.docx - Word",
                ActivityKind::Document,
                SourceHint::None,
            ),
            (
                "vlc.exe",
                "Example video - VLC",
                ActivityKind::Media,
                SourceHint::MediaPlayer,
            ),
            (
                "chrome.exe",
                "Example video - YouTube - Google Chrome",
                ActivityKind::Media,
                SourceHint::MediaPage,
            ),
            (
                "discord.exe",
                "General - Discord",
                ActivityKind::Communication,
                SourceHint::CommunicationApp,
            ),
            (
                "chrome.exe",
                "Team - Google Meet - Google Chrome",
                ActivityKind::Communication,
                SourceHint::CommunicationApp,
            ),
        ] {
            let context = classify(Some(app), Some(title), false, None);
            assert_eq!(context.activity_kind, kind, "{app}: {title}");
            assert_eq!(context.source_hint, hint, "{app}: {title}");
            assert!(context.provisional);
            assert_eq!(context.energy, 0);
            assert!(!context.source.contains("Call detected"));
            assert!(!context.source.contains("Audio active"));
        }
        let shared = DesktopContext::shared(None);
        assert_eq!(shared.activity_kind, ActivityKind::Shared);
        assert_eq!(shared.source_hint, SourceHint::SharedSource);
    }

    #[test]
    fn browser_documents_require_a_workspace_caption() {
        assert_eq!(
            classify(
                Some("chrome.exe"),
                Some("Design - Google Docs - Google Chrome"),
                false,
                None
            )
            .activity,
            "Document work"
        );
        assert_eq!(
            classify(
                Some("firefox"),
                Some("What is a .txt file? - Mozilla Firefox"),
                false,
                None
            )
            .activity,
            "Browsing"
        );
        assert_eq!(
            classify(
                Some("chrome"),
                Some("Example.txt - News - Google Chrome"),
                false,
                None
            )
            .activity,
            "Browsing"
        );
        assert_eq!(
            classify(
                Some("msedge"),
                Some("about:blank - Microsoft Edge"),
                false,
                None
            )
            .activity,
            "Blank browser page"
        );
        assert!(
            classify(
                Some("firefox"),
                Some("Unrecognized browser game"),
                false,
                None
            )
            .generic_browser
        );
        for title in [
            "Design - Google Docs - Google Chrome",
            "about:blank - Google Chrome",
        ] {
            assert!(!classify(Some("chrome"), Some(title), false, None).generic_browser);
        }
        assert!(
            !classify(Some("chrome"), Some("Known gameplay - YouTube"), true, None).generic_browser
        );
    }

    #[test]
    fn browser_identity_and_title_suffixes_match_media_recognition() {
        for (app, browser) in [
            ("google-chrome-stable", "Google Chrome"),
            ("zen-bin", "Zen Browser"),
            ("floorp", "Floorp"),
            ("microsoft-edge-stable", "Microsoft Edge"),
            ("helium.exe", "Helium"),
            ("vivaldi-bin", "Vivaldi"),
        ] {
            let page = format!("Ordinary web page - {browser}");
            let context = classify(Some(app), Some(&page), false, None);
            assert_eq!(context.kind, ContextKind::Desktop, "{app}");
            assert!(context.generic_browser, "{app}");
            let blank = format!("about:blank - {browser}");
            let context = classify(Some(app), Some(&blank), false, None);
            assert_eq!(context.activity, "Blank browser page", "{app}");
            assert!(!context.generic_browser, "{app}");
            let document = format!("Design - Google Docs - {browser}");
            assert_eq!(
                classify(Some(app), Some(&document), false, None).activity,
                "Document work",
                "{app}",
            );
            let stream = format!("Unfamiliar game - YouTube - {browser}");
            assert!(crate::game_media::classify(app, &stream).is_some(), "{app}");
            assert_eq!(
                classify(Some(app), Some(&stream), true, None).kind,
                ContextKind::Game,
                "{app}",
            );
        }
    }

    #[test]
    fn a_game_name_in_a_document_does_not_turn_it_into_gameplay() {
        assert_eq!(
            classify(
                Some("winword"),
                Some("League of Legends.docx - Word"),
                false,
                None
            )
            .activity,
            "Document work"
        );
        assert_eq!(
            classify(
                Some("leagueclientux.exe"),
                Some("League of Legends"),
                true,
                None
            )
            .activity,
            "Game menu"
        );
        assert_eq!(
            classify(Some("dota2.exe"), Some("Dota 2"), true, None).activity,
            "Gameplay · reading cues"
        );
        assert_eq!(
            classify(Some("winword"), Some("League of Legends.docx"), true, None).kind,
            ContextKind::Desktop
        );
        assert_eq!(
            classify(
                Some("firefox"),
                Some("League of Legends gameplay - Twitch"),
                true,
                None
            )
            .kind,
            ContextKind::Game
        );
        assert_eq!(
            classify(Some("unknown-game"), Some("Custom game"), false, None).kind,
            ContextKind::Unknown
        );
    }

    #[test]
    fn blank_evidence_requires_valid_pixels_and_keeps_estimate_status() {
        let blank = [245; 2304];
        let context = classify(
            Some("notepad"),
            Some("Untitled - Notepad"),
            false,
            Some(&blank),
        );
        assert_eq!(context.activity, "Blank or minimal screen");
        assert!(context.provisional);
        assert_eq!(
            classify(Some("notepad"), None, false, Some(&[0; 2304])).activity,
            "Text editing"
        );
        let detailed = std::array::from_fn::<_, 2304, _>(|index| (index % 256) as u8);
        assert_eq!(
            classify(Some("notepad"), None, false, Some(&detailed)).activity,
            "Text editing"
        );
    }

    #[test]
    fn missing_context_never_returns_an_empty_mood_or_a_claimed_blank_screen() {
        for context in [
            DesktopContext::default(),
            DesktopContext::unavailable(),
            DesktopContext::idle(),
            DesktopContext::excluded(),
            DesktopContext::shared(None),
        ] {
            assert_eq!(context.mood, Mood::Ambient);
            assert_eq!(context.energy, 0);
            assert!(!context.activity.is_empty());
            assert!(!context.source.is_empty());
            assert_ne!(context.activity, "Blank or minimal screen");
            assert!(context.provisional);
            assert_eq!(context.kind, ContextKind::Unknown);
            assert!(!context.generic_browser);
        }
    }
}
