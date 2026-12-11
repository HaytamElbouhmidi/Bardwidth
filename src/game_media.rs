//! Bardwidth 0.11.0 | Source hints from foreground app and window titles.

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
            Self::Twitch => "Twitch gameplay",
            Self::YouTube => "YouTube gameplay",
            Self::Kick => "Kick gameplay",
            Self::FacebookGaming => "Facebook Gaming",
            Self::Discord => "Discord gameplay",
            Self::Skype => "Skype gameplay",
            Self::Teams => "Teams gameplay",
            Self::RemotePlay => "PlayStation Remote Play",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct MediaContext<'a> {
    pub(crate) genre: GameGenre,
    pub(crate) source: MediaSource,
    pub(crate) game_title: Option<&'a str>,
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

/// Use only a foreground title. Generic tabs and conversations provide no game identity.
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
    let title = drop_suffix(title, BROWSER_NAMES);
    // The playable client has a different title from the project's home page.
    if includes(&["play club penguin", "play new club penguin"], title) {
        return Some(MediaContext {
            genre: GameGenre::Sandbox,
            source: MediaSource::BrowserGame,
            game_title: None,
        });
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
        });
    }
    let source = if provider.eq_ignore_ascii_case("youtube") {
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
    };
    let call = matches!(
        source,
        MediaSource::Discord | MediaSource::Skype | MediaSource::Teams
    );
    gameplay_context(source, content, call)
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
        ],
    ) {
        return None;
    }
    let game_title = exact_game(title, call);
    let genre = GameGenre::infer_title(title);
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
        return None;
    }
    Some(MediaContext {
        genre,
        source,
        game_title,
    })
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
    let game_title = (genre != GameGenre::Auto || game != title)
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
    })
}

#[cfg(test)]
mod tests {
    use super::*;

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
        }
    }

    #[test]
    fn rejects_ordinary_video_chat_and_promotion_titles() {
        for (executable, title) in [
            (
                "chrome.exe",
                "Minecraft Official Gameplay Trailer - YouTube - Google Chrome",
            ),
            ("firefox", "Official clips compilation - YouTube"),
            ("chromium", "PewPewGameplay - Twitch"),
            ("chromium", "Playing Music - YouTube"),
            ("firefox", "Piano | Walkthrough - YouTube"),
            ("Skype.exe", "Watching the fireworks - Skype"),
            ("brave", "Counter-Strike 2 - Twitch"),
            ("Discord.exe", "Minecraft Chat - Discord"),
            ("Discord.exe", "Streaming my desktop - Discord"),
            ("Discord.exe", "Discord"),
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
        }
    }

    #[test]
    fn dedicated_remote_clients_support_unknown_console_feeds_without_guessing() {
        for (executable, title) in [
            (r"C:\Program Files\Sony\RemotePlay.exe", "PS Remote Play"),
            ("chiaki-ng", "chiaki-ng"),
            ("io.github.streetpea.Chiaki4deck", "Kitchen Console"),
            ("PXPlay.exe", "PlayStation 5 - PXPlay"),
        ] {
            assert!(title_candidate(executable));
            let found = classify(executable, title).expect(title);
            assert_eq!(found.source, MediaSource::RemotePlay);
            assert_eq!(found.genre, GameGenre::Auto);
            assert!(found.game_title.is_none(), "{title}");
        }
        let found = classify("RemotePlay.exe", "Gran Turismo 7 - PS Remote Play").unwrap();
        assert_eq!(found.genre, GameGenre::Racing);
        assert_eq!(found.game_title, Some("Gran Turismo 7"));
        assert!(classify("RemotePlay.exe", "Settings - PS Remote Play").is_none());
        assert!(classify("PXPlay.exe", "Connecting to console").is_none());
        assert!(classify("chrome.exe", "PS Remote Play - Google Chrome").is_none());
    }
}
