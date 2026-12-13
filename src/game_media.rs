//! Bardwidth 0.20.0 | Shared browser identities and conservative media hints.

use crate::{game_titles, profile::GameGenre};

const BROWSER_APPS: &[&str] = &[
    "brave",
    "brave-browser",
    "chrome",
    "chrome_proxy",
    "chromium",
    "chromium-browser",
    "firefox",
    "firefox-bin",
    "floorp",
    "google-chrome",
    "google-chrome-stable",
    "helium",
    "librewolf",
    "microsoft-edge",
    "microsoft-edge-stable",
    "msedge",
    "msedge_proxy",
    "opera",
    "opera_gx",
    "vivaldi",
    "vivaldi-bin",
    "waterfox",
    "zen",
    "zen-bin",
];

const BROWSER_NAMES: &[&str] = &[
    "brave",
    "chromium",
    "firefox",
    "floorp",
    "google chrome",
    "helium",
    "librewolf",
    "microsoft edge",
    "mozilla firefox",
    "opera",
    "opera gx",
    "vivaldi",
    "waterfox",
    "zen browser",
];

const REMOTE_APPS: &[&str] = &[
    "chiaki",
    "chiaki-ng",
    "chiaki4deck",
    "io.github.streetpea.chiaki-ng",
    "io.github.streetpea.chiaki4deck",
    "ps remote play",
    "psremoteplay",
    "pxplay",
    "psplay",
    "remoteplay",
];

const REMOTE_TITLES: &[&str] = &[
    "chiaki",
    "chiaki-ng",
    "chiaki4deck",
    "ps remote play",
    "psremoteplay",
    "pxplay",
    "psplay",
];

const SEPARATORS: &[&str] = &[" - ", " | ", " \u{2013} ", " \u{2014} "];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum MediaSource {
    BrowserGame,
    Twitch,
    YouTube,
    Kick,
    FacebookGaming,
    Discord,
    Skype,
    Teams,
    RemotePlay,
}

impl MediaSource {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::BrowserGame => "Browser game",
            Self::Twitch => "Twitch stream",
            Self::YouTube => "YouTube video",
            Self::Kick => "Kick stream",
            Self::FacebookGaming => "Facebook Gaming",
            Self::Discord => "Discord screen share",
            Self::Skype => "Skype screen share",
            Self::Teams => "Teams shared content",
            Self::RemotePlay => "PlayStation Remote Play",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum MediaEvidence {
    GameplayTitle,
    HudRequired,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct MediaContext<'a> {
    pub(crate) genre: GameGenre,
    pub(crate) source: MediaSource,
    pub(crate) game_title: Option<&'a str>,
    pub(crate) evidence: MediaEvidence,
}

#[derive(Clone, Copy)]
enum App {
    Browser,
    Call(MediaSource),
    Remote,
}

fn includes(options: &[&str], value: &str) -> bool {
    options.iter().any(|word| word.eq_ignore_ascii_case(value))
}

fn app(executable: &str) -> Option<App> {
    let executable = executable
        .trim()
        .trim_matches('"')
        .rsplit(['/', '\\'])
        .next()?;
    let stem = executable
        .rsplit_once('.')
        .filter(|(_, extension)| extension.eq_ignore_ascii_case("exe"))
        .map_or(executable, |(stem, _)| stem);
    if includes(BROWSER_APPS, stem) {
        Some(App::Browser)
    } else if includes(REMOTE_APPS, stem) {
        Some(App::Remote)
    } else if includes(
        &[
            "discord",
            "discordcanary",
            "discordptb",
            "discorddevelopment",
        ],
        stem,
    ) {
        Some(App::Call(MediaSource::Discord))
    } else if includes(&["skype", "skypeforlinux", "lync"], stem) {
        Some(App::Call(MediaSource::Skype))
    } else if includes(&["teams", "teams-for-linux", "ms-teams", "msteams"], stem) {
        Some(App::Call(MediaSource::Teams))
    } else {
        None
    }
}

pub(crate) fn title_candidate(executable: &str) -> bool {
    app(executable).is_some()
}

pub(crate) fn is_browser(executable: &str) -> bool {
    matches!(app(executable), Some(App::Browser))
}

pub(crate) fn browser_content_title(title: &str) -> &str {
    drop_suffix(title, BROWSER_NAMES)
}

pub(crate) fn shares_audio_with_media_or_calls(executable: &str) -> bool {
    matches!(app(executable), Some(App::Browser | App::Call(_)))
}

/// Identify a possible media source without turning a channel or person into a game.
/// HudRequired contexts need an actual gameplay cue and must not use motion fallback.
pub(crate) fn classify<'a>(executable: &str, title: &'a str) -> Option<MediaContext<'a>> {
    let title = title.trim();
    if title.is_empty() || title.len() > 1024 || title.chars().any(char::is_control) {
        return None;
    }
    match app(executable)? {
        App::Remote => remote_context(title),
        App::Browser => browser_context(title),
        App::Call(source) => {
            let title = drop_suffix(title, call_names(source));
            gameplay_context(source, title, true)
        }
    }
}

fn split_last(title: &str) -> Option<(&str, &str)> {
    SEPARATORS
        .iter()
        .filter_map(|separator| title.rfind(separator).map(|start| (start, separator.len())))
        .max_by_key(|&(start, _)| start)
        .map(|(start, suffix)| (title[..start].trim(), title[start + suffix..].trim()))
}

fn split_first(title: &str) -> Option<(&str, &str)> {
    SEPARATORS
        .iter()
        .filter_map(|separator| title.find(separator).map(|start| (start, separator.len())))
        .min_by_key(|&(start, _)| start)
        .map(|(start, suffix)| (title[..start].trim(), title[start + suffix..].trim()))
}

fn drop_suffix<'a>(title: &'a str, aliases: &[&str]) -> &'a str {
    split_last(title)
        .filter(|(_, suffix)| includes(aliases, suffix))
        .map_or(title, |(value, _)| value)
}

fn call_names(source: MediaSource) -> &'static [&'static str] {
    match source {
        MediaSource::Discord => &["discord", "discord canary", "discord ptb"],
        MediaSource::Skype => &["skype", "skype for business"],
        MediaSource::Teams => &["teams", "microsoft teams"],
        _ => &[],
    }
}

fn browser_context(title: &str) -> Option<MediaContext<'_>> {
    let title = browser_content_title(title);
    // The playable client has a different title from the project's home page.
    if includes(&["play club penguin", "play new club penguin"], title) {
        return Some(MediaContext {
            genre: GameGenre::Sandbox,
            source: MediaSource::BrowserGame,
            game_title: None,
            evidence: MediaEvidence::GameplayTitle,
        });
    }
    if let Some(source) = provider_source(title) {
        return Some(unidentified(source));
    }
    let (content, provider) = split_last(title)?;
    if includes(&["play now!", "play now", "play"], content)
        && includes(
            &["club penguin journey", "club penguin", "new club penguin"],
            provider,
        )
    {
        return Some(MediaContext {
            genre: GameGenre::Sandbox,
            source: MediaSource::BrowserGame,
            game_title: Some(provider),
            evidence: MediaEvidence::GameplayTitle,
        });
    }
    let source = provider_source(provider)?;
    let call = matches!(
        source,
        MediaSource::Discord | MediaSource::Skype | MediaSource::Teams
    );
    gameplay_context(source, content, call)
}

fn provider_source(provider: &str) -> Option<MediaSource> {
    Some(if provider.eq_ignore_ascii_case("youtube") {
        MediaSource::YouTube
    } else if provider.eq_ignore_ascii_case("twitch") {
        MediaSource::Twitch
    } else if provider.eq_ignore_ascii_case("kick") {
        MediaSource::Kick
    } else if provider.eq_ignore_ascii_case("facebook gaming") {
        MediaSource::FacebookGaming
    } else if includes(&["discord", "discord canary", "discord ptb"], provider) {
        MediaSource::Discord
    } else if includes(&["skype", "skype for business"], provider) {
        MediaSource::Skype
    } else if includes(&["teams", "microsoft teams"], provider) {
        MediaSource::Teams
    } else {
        return None;
    })
}

fn unidentified(source: MediaSource) -> MediaContext<'static> {
    MediaContext {
        genre: GameGenre::Auto,
        source,
        game_title: None,
        evidence: MediaEvidence::HudRequired,
    }
}

fn words(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    // Word boundaries prevent "gameplay" from matching a username substring.
    for word in value
        .split(|ch: char| !ch.is_alphanumeric())
        .filter(|word| !word.is_empty())
    {
        out.push(' ');
        out.extend(word.chars().flat_map(char::to_lowercase));
    }
    out.push(' ');
    out
}

fn has(words: &str, phrase: &str) -> bool {
    words.match_indices(phrase).any(|(start, matched)| {
        let bytes = words.as_bytes();
        bytes.get(start.wrapping_sub(1)) == Some(&b' ')
            && bytes.get(start + matched.len()) == Some(&b' ')
    })
}

fn has_any(words: &str, phrases: &[&str]) -> bool {
    phrases.iter().any(|phrase| has(words, phrase))
}

const GAMEPLAY_MARKERS: &[&str] = &[
    "gameplay",
    "game stream",
    "live match",
    "playthrough",
    "speedrun",
    "let s play",
    "walkthrough",
    "ranked match",
];

const EXPLICIT_GAMEPLAY_MARKERS: &[&str] = &[
    "gameplay",
    "game stream",
    "playthrough",
    "speedrun",
    "ranked match",
];

fn playable_name(title: &str) -> Option<&str> {
    let title = title.trim().trim_matches(['[', ']', '(', ')', ' ']);
    if title.len() > 128 || !title.chars().any(char::is_alphanumeric) {
        return None;
    }
    let normalized = words(title);
    // A compound game title in the exact catalog is valid. A list of unknown
    // names is ambiguous and must not be promoted to one guessed identity.
    if game_titles::app_id(title).is_none()
        && (title.contains(" / ")
            || title.contains(" + ")
            || title.contains(" & ")
            || title.contains(", ")
            || has(&normalized, "and"))
    {
        return None;
    }
    if has_any(
        &normalized,
        &[
            "discord",
            "gameplay",
            "general",
            "lobby",
            "screen share",
            "screen sharing",
            "my screen",
            "your screen",
            "my desktop",
            "desktop",
            "settings",
            "stream",
            "waiting",
            "voice channel",
            "youtube",
            "twitch",
        ],
    ) {
        return None;
    }
    Some(title)
}

fn explicit_prefix<'a>(title: &'a str, prefixes: &[&str]) -> Option<&'a str> {
    prefixes.iter().find_map(|prefix| {
        let (lead, rest) = title.split_at_checked(prefix.len())?;
        (lead.eq_ignore_ascii_case(prefix) && !rest.trim().is_empty()).then(|| rest.trim())
    })
}

fn exact_game(title: &str, call: bool) -> Option<&str> {
    if let Some((game, marker)) = split_first(title)
        && has_any(&words(marker), GAMEPLAY_MARKERS)
    {
        return playable_name(game);
    }
    let name =
        explicit_prefix(title, &["gameplay: ", "game stream: ", "playing "]).or_else(|| {
            call.then(|| explicit_prefix(title, &["streaming ", "watching "]))
                .flatten()
        })?;
    let name = split_first(name).map_or(name, |(game, _)| game);
    let name = name
        .rsplit_once(' ')
        .filter(|(_, suffix)| suffix.eq_ignore_ascii_case("stream"))
        .map_or(name, |(without, _)| without);
    playable_name(name)
}

fn gameplay_context(source: MediaSource, title: &str, call: bool) -> Option<MediaContext<'_>> {
    let normalized = words(title);
    if has_any(
        &normalized,
        &[
            "trailer",
            "teaser",
            "game review",
            "patch notes",
            "game news",
            "developer interview",
            "game soundtrack",
            "screen share settings",
            "stream setup",
            "stream settings",
            "just chatting",
            "talking about",
            "discussing",
            "music",
            "soundtrack",
            "podcast",
            "piano",
            "live concert",
            "stream offline",
            "stream ended",
            "stream ending",
            "starting soon",
            "be right back",
            "waiting for stream",
            "not playing",
            "not streaming",
            "not gameplay",
            "no gameplay",
        ],
    ) {
        return None;
    }
    let game_title = exact_game(title, call);
    let mixed_names = title.contains(" & ")
        || title.contains(" + ")
        || title.contains(", ")
        || title.contains(" / ")
        || has(&normalized, "and");
    if call
        && (call_chatter(title, &normalized)
            || (mixed_names && game_title.and_then(game_titles::app_id).is_none()))
    {
        return None;
    }
    if includes(
        &[
            "home",
            "search",
            "browse",
            "directory",
            "following",
            "subscriptions",
            "chat",
            "settings",
            "log in",
            "sign in",
            "notifications",
            "dashboard",
            "creator dashboard",
        ],
        title,
    ) {
        return None;
    }
    let genre = GameGenre::infer_title(game_title.unwrap_or(title));
    // A title catalog match can corroborate a streaming verb. Generic videos,
    // tutorials and calls require clearer gameplay evidence.
    let known_game = genre != GameGenre::Auto || game_title.and_then(game_titles::app_id).is_some();
    let structured = game_title.is_some()
        && (has_any(&normalized, EXPLICIT_GAMEPLAY_MARKERS)
            || (known_game && (call || has(&normalized, "playing"))));
    let known_gameplay = genre != GameGenre::Auto
        && (has_any(&normalized, GAMEPLAY_MARKERS)
            || has_any(&normalized, &["ranked", "playing", "in game"]));
    if !structured && !known_gameplay {
        return (!call || shared_surface(source, title)).then(|| unidentified(source));
    }
    Some(MediaContext {
        genre,
        source,
        game_title,
        evidence: MediaEvidence::GameplayTitle,
    })
}

fn call_chatter(title: &str, normalized: &str) -> bool {
    title.starts_with('#')
        || title.contains(" | #")
        || has_any(
            normalized,
            &[
                "chat",
                "general",
                "friends",
                "conversation",
                "messages",
                "direct message",
                "voice channel",
                "voice connected",
                "meeting",
                "call with",
                "group call",
                "gallery",
                "participants",
                "together mode",
                "breakout",
                "planning",
                "agenda",
                "standup",
                "stand up",
                "discussion",
                "calendar",
                "settings",
                "support",
                "my desktop",
                "your desktop",
                "my screen",
                "call ended",
                "meeting ended",
            ],
        )
}

fn shared_surface(source: MediaSource, title: &str) -> bool {
    if includes(call_names(source), title)
        || includes(
            &[
                "screen share",
                "screen sharing",
                "shared screen",
                "shared content",
                "go live",
                "stream",
                "live stream",
                "pop out",
                "popout",
                "discord popout",
                "discord pop out",
                "discord pop-out",
            ],
            title,
        )
    {
        return true;
    }
    if explicit_prefix(
        title,
        &[
            "screen share: ",
            "screen sharing: ",
            "shared screen: ",
            "shared content: ",
        ],
    )
    .is_some()
    {
        return true;
    }
    // A participant label is useful only as a source hint. It never becomes a game name.
    let normalized = words(title);
    (normalized.ends_with(" screen ") || normalized.ends_with(" stream "))
        && !title.contains(" & ")
        && !title.contains(" + ")
        && !title.contains(", ")
        && !has(&normalized, "and")
}

fn remote_context(title: &str) -> Option<MediaContext<'_>> {
    let normalized = words(title);
    if has_any(
        &normalized,
        &[
            "settings",
            "sign in",
            "login",
            "registration",
            "register console",
            "connect to console",
            "connecting",
            "connection failed",
            "select console",
            "stream menu",
            "controller test",
            "choose console",
        ],
    ) {
        return None;
    }
    let game = drop_suffix(title, REMOTE_TITLES);
    let genre = GameGenre::infer_title(game);
    // Dedicated clients may show the console or client title for the whole game.
    let game_title = (genre != GameGenre::Auto || game_titles::app_id(game).is_some())
        .then_some(game)
        .filter(|part| {
            let normalized = words(part);
            !has_any(
                &normalized,
                &[
                    "ps5",
                    "ps4",
                    "playstation 5",
                    "playstation 4",
                    "remote play",
                ],
            ) && !includes(REMOTE_TITLES, part)
        })
        .and_then(playable_name);
    Some(MediaContext {
        genre,
        source: MediaSource::RemotePlay,
        game_title,
        evidence: if game_title.is_some() {
            MediaEvidence::GameplayTitle
        } else {
            MediaEvidence::HudRequired
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn media_host_pids_do_not_establish_native_game_audio_ownership() {
        for app in ["chrome.exe", "Firefox", "discord.exe", "teams-for-linux"] {
            assert!(shares_audio_with_media_or_calls(app), "{app}");
        }
        for app in [
            "League of Legends.exe",
            "dota2",
            "rpcs3.exe",
            "RemotePlay.exe",
        ] {
            assert!(!shares_audio_with_media_or_calls(app), "{app}");
        }
    }

    #[test]
    fn browser_game_requires_the_play_page_title() {
        assert_eq!(
            classify(
                "firefox",
                "Play Now! | Club Penguin Journey \u{2014} Mozilla Firefox"
            ),
            Some(MediaContext {
                genre: GameGenre::Sandbox,
                source: MediaSource::BrowserGame,
                game_title: Some("Club Penguin Journey"),
                evidence: MediaEvidence::GameplayTitle,
            })
        );
        for title in [
            "Club Penguin Journey - Google Chrome",
            "Club Penguin Journey Wiki - Microsoft Edge",
            "Club Penguin Journey | Support - Vivaldi",
        ] {
            assert!(classify("chrome.exe", title).is_none(), "{title}");
        }
    }

    #[test]
    fn recognizes_gameplay_titles_without_guessing_a_game_from_a_username() {
        let cases = [
            (
                "Valheim | Live Gameplay - YouTube - Google Chrome",
                MediaSource::YouTube,
                Some("Valheim"),
            ),
            (
                "CS2 ranked grind - Twitch - Brave",
                MediaSource::Twitch,
                None,
            ),
            (
                "Gran Turismo 7 - Playthrough part 4 - YouTube",
                MediaSource::YouTube,
                Some("Gran Turismo 7"),
            ),
            (
                "Gameplay: Minecraft - Kick",
                MediaSource::Kick,
                Some("Minecraft"),
            ),
            (
                "Cyberpunk 2077 | Live Gameplay - Facebook Gaming",
                MediaSource::FacebookGaming,
                Some("Cyberpunk 2077"),
            ),
        ];
        for (title, source, name) in cases {
            let found = classify("MSedge.EXE", title).expect(title);
            assert_eq!(found.source, source, "{title}");
            assert_eq!(found.game_title, name, "{title}");
            assert_eq!(found.evidence, MediaEvidence::GameplayTitle, "{title}");
        }
    }

    #[test]
    fn rejects_ordinary_video_chat_and_promotion_titles() {
        for (executable, title) in [
            (
                "chrome.exe",
                "Minecraft Official Gameplay Trailer - YouTube - Google Chrome",
            ),
            ("chromium", "Playing Music - YouTube"),
            ("firefox", "Piano | Walkthrough - YouTube"),
            ("Skype.exe", "Watching the fireworks - Skype"),
            ("Discord.exe", "Minecraft Chat - Discord"),
            ("Discord.exe", "Streaming my desktop - Discord"),
            ("Skype.exe", "Friends - Skype"),
            ("ms-teams.exe", "General - Microsoft Teams"),
            ("notepad.exe", "Playing Minecraft - YouTube"),
        ] {
            assert!(classify(executable, title).is_none(), "{title}");
        }
    }

    #[test]
    fn recognizes_explicit_gameplay_in_calls_or_pop_outs() {
        for (executable, title, source, name) in [
            (
                "DiscordCanary.exe",
                "Streaming Valheim - Discord Canary",
                MediaSource::Discord,
                "Valheim",
            ),
            (
                "skypeforlinux",
                "Watching Dota 2 stream - Skype",
                MediaSource::Skype,
                "Dota 2",
            ),
            (
                "firefox",
                "Minecraft | Live Gameplay - Discord - Mozilla Firefox",
                MediaSource::Discord,
                "Minecraft",
            ),
            (
                "Ms-Teams.exe",
                "Gameplay: Rocket League - Microsoft Teams",
                MediaSource::Teams,
                "Rocket League",
            ),
        ] {
            let found = classify(executable, title).expect(title);
            assert_eq!(found.source, source);
            assert_eq!(found.game_title, Some(name), "{title}");
            assert_eq!(found.evidence, MediaEvidence::GameplayTitle, "{title}");
        }
    }

    #[test]
    fn dedicated_remote_clients_support_unknown_console_feeds_without_guessing() {
        for (executable, title) in [
            (r"C:\Program Files\Sony\RemotePlay.exe", "PS Remote Play"),
            ("chiaki-ng", "chiaki-ng"),
            ("io.github.streetpea.Chiaki4deck", "Kitchen Console"),
            ("PXPlay.exe", "PlayStation 5 - PXPlay"),
            ("RemotePlay.exe", "Living Room - PS Remote Play"),
            ("chiaki-ng", "Kitchen Console - chiaki-ng"),
        ] {
            assert!(title_candidate(executable));
            let found = classify(executable, title).expect(title);
            assert_eq!(found.source, MediaSource::RemotePlay);
            assert_eq!(found.genre, GameGenre::Auto);
            assert!(found.game_title.is_none(), "{title}");
            assert_eq!(found.evidence, MediaEvidence::HudRequired, "{title}");
        }
        let found = classify("RemotePlay.exe", "Gran Turismo 7 - PS Remote Play").unwrap();
        assert_eq!(found.genre, GameGenre::Racing);
        assert_eq!(found.game_title, Some("Gran Turismo 7"));
        assert!(classify("RemotePlay.exe", "Settings - PS Remote Play").is_none());
        assert!(classify("PXPlay.exe", "Connecting to console").is_none());
        assert!(classify("chrome.exe", "PS Remote Play - Google Chrome").is_none());
    }

    #[test]
    fn generic_video_sources_require_hud_without_guessing_a_channel_identity() {
        for (title, source) in [
            ("Twitch - Mozilla Firefox", MediaSource::Twitch),
            ("YouTube", MediaSource::YouTube),
            ("PewPewGameplay - Twitch", MediaSource::Twitch),
            (
                "Counter-Strike 2 - Twitch - Google Chrome",
                MediaSource::Twitch,
            ),
            ("Official clips compilation - YouTube", MediaSource::YouTube),
            (
                "A relaxing afternoon - YouTube - Microsoft Edge",
                MediaSource::YouTube,
            ),
            ("Alice - Kick", MediaSource::Kick),
        ] {
            let found = classify("firefox", title).expect(title);
            assert_eq!(found.source, source, "{title}");
            assert_eq!(found.genre, GameGenre::Auto, "{title}");
            assert_eq!(found.game_title, None, "{title}");
            assert_eq!(found.evidence, MediaEvidence::HudRequired, "{title}");
        }
    }

    #[test]
    fn generic_share_surfaces_require_hud_without_using_a_participant_as_a_game() {
        for (app, title, source) in [
            ("Discord.exe", "Discord", MediaSource::Discord),
            ("Discord.exe", "Discord Popout", MediaSource::Discord),
            (
                "Discord.exe",
                "Alice's stream - Discord",
                MediaSource::Discord,
            ),
            (
                "Discord.exe",
                "Watching Alice's screen - Discord",
                MediaSource::Discord,
            ),
            ("ms-teams.exe", "Microsoft Teams", MediaSource::Teams),
            (
                "ms-teams.exe",
                "Shared content - Microsoft Teams",
                MediaSource::Teams,
            ),
            (
                "skypeforlinux",
                "Screen sharing - Skype",
                MediaSource::Skype,
            ),
            (
                "chrome.exe",
                "Screen Share - Discord - Google Chrome",
                MediaSource::Discord,
            ),
        ] {
            let found = classify(app, title).expect(title);
            assert_eq!(found.source, source, "{title}");
            assert_eq!(found.genre, GameGenre::Auto, "{title}");
            assert_eq!(found.game_title, None, "{title}");
            assert_eq!(found.evidence, MediaEvidence::HudRequired, "{title}");
        }
    }

    #[test]
    fn mixed_calls_and_title_chatter_do_not_authorize_gameplay() {
        for (app, title) in [
            ("Discord.exe", "#minecraft-gameplay - Discord"),
            (
                "Discord.exe",
                "Minecraft | Live Gameplay | General - Discord",
            ),
            ("Discord.exe", "Minecraft gameplay planning - Discord"),
            ("Discord.exe", "Alice and Bob's stream - Discord"),
            ("Discord.exe", "Gameplay: Minecraft + Valorant - Discord"),
            ("Discord.exe", "Playing Minecraft / Valheim - Discord"),
            (
                "ms-teams.exe",
                "Minecraft gameplay meeting - Microsoft Teams",
            ),
            (
                "ms-teams.exe",
                "Shared content | Participants - Microsoft Teams",
            ),
            ("ms-teams.exe", "Shared content | Gallery - Microsoft Teams"),
            ("Discord.exe", "Not playing Minecraft - Discord"),
            (
                "chrome.exe",
                "Minecraft | Official Gameplay Trailer - YouTube",
            ),
            ("chrome.exe", "Minecraft | Just Chatting - Twitch"),
            ("chrome.exe", "Starting Soon - Twitch"),
            ("chrome.exe", "Stream offline - Twitch"),
            ("chrome.exe", "Chat - Twitch"),
            ("chrome.exe", "Creator Dashboard - Twitch"),
            ("chrome.exe", "YouTube Music - Google Chrome"),
            ("notepad.exe", "Alice - Twitch"),
        ] {
            assert!(classify(app, title).is_none(), "{app}: {title}");
        }
    }

    #[test]
    fn invalid_and_conflicting_host_titles_are_not_sources() {
        for title in [
            "",
            "YouTube\nTwitch",
            "Alice - YouTube comments",
            "Twitch help",
        ] {
            assert!(classify("chrome.exe", title).is_none(), "{title}");
        }
        assert!(classify("chrome.exe", &"x".repeat(1025)).is_none());
        let found = classify("Discord.exe", "Gameplay: Valheim - Discord").unwrap();
        assert_eq!(found.game_title, Some("Valheim"));
        assert_eq!(found.evidence, MediaEvidence::GameplayTitle);
    }
}
