//! Bardwidth v0.14.1 | Conservative playback identities independent of saved rating keys.

use crate::import::Track;

/// Ignore upload packaging while keeping performer, soundtrack and version details.
pub(crate) fn playback_key(song: &Track) -> String {
    let display_title = without_presentation_groups(&song.title);
    let mut artist = artist_key(&song.artist);
    let mut title = title_key(&display_title);
    for separator in [" - ", " \u{2013} ", " \u{2014} ", " | "] {
        let Some((prefix, rest)) = display_title.split_once(separator) else {
            continue;
        };
        if presentation(rest) {
            continue;
        }
        let prefix = artist_key(prefix);
        let rest = title_key(rest);
        if prefix.is_empty() || rest.is_empty() || version_only(&rest) {
            continue;
        }
        // A cover or remix can name the original performer in its video title.
        let named_artist = prefix == artist;
        if named_artist
            || (song.video_id().is_some() && !has_version(&prefix) && !has_version(&rest))
        {
            artist = prefix;
            title = rest;
        }
        break;
    }
    if artist.is_empty() || title.is_empty() {
        return format!("source:{}", song.id);
    }
    let album = words(&song.album);
    let generic = generic_title(&title)
        || matches!(
            artist.as_str(),
            "various artists" | "unknown artist" | "soundtrack" | "original soundtrack"
        );
    if generic && album.is_empty() {
        return format!("source:{}", song.id);
    }
    let mut hash = blake3::Hasher::new();
    hash.update(b"playback-recording-v1\0");
    hash.update(artist.as_bytes());
    hash.update(b"\0");
    hash.update(title.as_bytes());
    if generic {
        hash.update(b"\0");
        hash.update(album.as_bytes());
    }
    format!("recording:{}", hash.finalize().to_hex())
}

fn words(value: &str) -> String {
    value
        .to_lowercase()
        .chars()
        .map(|letter| {
            if letter.is_alphanumeric() {
                letter
            } else {
                ' '
            }
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn artist_key(value: &str) -> String {
    let raw = value.trim().to_lowercase();
    let base = [
        " - topic",
        " \u{2013} topic",
        " \u{2014} topic",
        " - official",
    ]
    .iter()
    .find_map(|suffix| raw.strip_suffix(suffix))
    .filter(|base| !base.trim().is_empty())
    .unwrap_or(&raw);
    let mut artist = words(base);
    for suffix in [" official channel", "vevo"] {
        if let Some(base) = artist.strip_suffix(suffix)
            && !base.trim().is_empty()
        {
            artist = base.trim().to_owned();
        }
    }
    artist
}

fn title_key(value: &str) -> String {
    let mut title = words(value);
    loop {
        let trimmed = [
            "official music video",
            "official lyric video",
            "official lyrics video",
            "official audio",
            "official video",
            "official visualizer",
            "lyric video",
            "lyrics video",
            "ncs release",
            "lyrics",
            "1080p",
            "720p",
            "4k",
            "hd",
            "hq",
        ]
        .iter()
        .find_map(|suffix| title.strip_suffix(&format!(" {suffix}")));
        let Some(trimmed) = trimmed else { break };
        title = trimmed.trim().to_owned();
    }
    title
}

fn presentation(value: &str) -> bool {
    let value = words(value);
    if matches!(
        value.as_str(),
        "ncs release" | "ncs" | "gamechops" | "high quality"
    ) {
        return true;
    }
    !value.is_empty()
        && value.split_whitespace().all(|word| {
            matches!(
                word,
                "official"
                    | "audio"
                    | "video"
                    | "music"
                    | "lyric"
                    | "lyrics"
                    | "visualizer"
                    | "hd"
                    | "hq"
                    | "4k"
                    | "1080p"
                    | "720p"
            )
        })
}

fn without_presentation_groups(value: &str) -> String {
    let mut cleaned = String::new();
    let mut rest = value;
    while let Some((start, opening)) = rest.char_indices().find(|(_, c)| matches!(c, '(' | '[')) {
        let closing = if opening == '(' { ')' } else { ']' };
        let inner_start = start + opening.len_utf8();
        let Some(length) = rest[inner_start..].find(closing) else {
            break;
        };
        let end = inner_start + length;
        cleaned.push_str(&rest[..start]);
        if presentation(&rest[inner_start..end]) {
            cleaned.push(' ');
        } else {
            cleaned.push_str(&rest[start..=end]);
        }
        rest = &rest[end + closing.len_utf8()..];
    }
    cleaned.push_str(rest);
    cleaned
}

fn has_version(value: &str) -> bool {
    value.split_whitespace().any(|word| {
        matches!(
            word,
            "cover"
                | "remix"
                | "live"
                | "acoustic"
                | "piano"
                | "instrumental"
                | "karaoke"
                | "remaster"
                | "remastered"
                | "slowed"
                | "sped"
                | "nightcore"
        )
    })
}

fn version_only(value: &str) -> bool {
    let count = value.split_whitespace().count();
    has_version(value) && count <= 3
}

fn generic_title(value: &str) -> bool {
    [
        "opening",
        "ending",
        "main theme",
        "theme",
        "intro",
        "outro",
        "opening theme",
        "ending theme",
        "battle theme",
        "boss theme",
        "ost",
        "soundtrack",
    ]
    .iter()
    .any(|base| {
        value == *base
            || value
                .strip_prefix(&format!("{base} "))
                .is_some_and(has_version)
    }) || value
        .strip_prefix("track ")
        .is_some_and(|number| number.parse::<u32>().is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(id: &str, artist: &str, title: &str) -> Track {
        Track {
            id: format!("yt:{id}"),
            artist: artist.into(),
            title: title.into(),
            ..Track::default()
        }
    }

    #[test]
    fn alternative_uploads_share_a_playback_key_without_changing_rating_keys() {
        let original = track("abcdefghij0", "A Band - Topic", "A Specific Song");
        let uploaded = track(
            "abcdefghij1",
            "Another uploader",
            "A Band - A Specific Song (Official Audio) [HD]",
        );
        let video = track(
            "abcdefghij2",
            "ABandVEVO",
            "A Band - A Specific Song (Official Music Video)",
        );
        assert_eq!(playback_key(&original), playback_key(&uploaded));
        assert_eq!(playback_key(&original), playback_key(&video));
        for suffix in [" - Official Audio", " - Lyrics", " | Official Video"] {
            let decorated = track("abcdefghij3", "A Band", &format!("A Specific Song{suffix}"));
            assert_eq!(playback_key(&original), playback_key(&decorated));
        }
        assert_ne!(
            crate::import::tagged_id(&original.artist, &original.title),
            crate::import::tagged_id(&uploaded.artist, &uploaded.title)
        );
    }

    #[test]
    fn generic_titles_and_real_performance_versions_remain_distinct() {
        let original = track("abcdefghij0", "Band", "A Specific Song");
        for (index, version) in [
            "Live",
            "Acoustic",
            "Remix",
            "Piano Cover",
            "Instrumental",
            "Slowed",
        ]
        .into_iter()
        .enumerate()
        {
            let version = track(
                &format!("abcdefghij{}", index + 1),
                "Band",
                &format!("A Specific Song ({version})"),
            );
            assert_ne!(playback_key(&original), playback_key(&version));
        }
        let first = track("abcdefghij7", "Game soundtrack channel", "Main Theme");
        let mut second = track("abcdefghij8", "Game soundtrack channel", "Main Theme");
        assert_ne!(playback_key(&first), playback_key(&second));
        let mut first = first;
        first.album = "First game".into();
        second.album = "Second game".into();
        assert_ne!(playback_key(&first), playback_key(&second));
        let cover_a = track(
            "abcdefghij8",
            "First performer",
            "Band - A Specific Song (Piano Cover)",
        );
        let cover_b = track(
            "abcdefghij9",
            "Second performer",
            "Band - A Specific Song (Piano Cover)",
        );
        assert_ne!(playback_key(&cover_a), playback_key(&cover_b));
        let cover_a = track(
            "abcdefghij8",
            "First performer",
            "Piano Cover - A Specific Song",
        );
        let cover_b = track(
            "abcdefghij9",
            "Second performer",
            "Piano Cover - A Specific Song",
        );
        assert_ne!(playback_key(&cover_a), playback_key(&cover_b));
        let main_a = track("abcdefghij8", "One uploader", "Main Theme (Piano Cover)");
        let main_b = track("abcdefghij9", "One uploader", "Main Theme (Piano Cover)");
        assert_ne!(playback_key(&main_a), playback_key(&main_b));
        assert_ne!(artist_key("Hot Topic"), artist_key("Hot"));
    }
}
