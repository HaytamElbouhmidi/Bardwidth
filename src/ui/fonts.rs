//! Bardwidth v0.22.0 | System typefaces, with Japanese, Chinese and Korean loaded on demand.

use super::*;
use ab_glyph::{Font as _, FontRef};
use std::sync::mpsc::{self, Receiver, TryRecvError};

pub(super) const BOLD: &str = "Bardwidth bold";
/// A letter each script needs, used to confirm that a font file really covers it.
const SAMPLES: [&str; 3] = ["の曲", "们这", "음악"];

fn regular_paths() -> &'static [&'static str] {
    #[cfg(windows)]
    return &[
        r"C:\Windows\Fonts\segoeui.ttf",
        r"C:\Windows\Fonts\arial.ttf",
    ];
    #[cfg(target_os = "linux")]
    return &[
        "/usr/share/fonts/TTF/Arial.ttf",
        "/usr/share/fonts/TTF/arial.ttf",
        "/usr/share/fonts/TTF/LiberationSans-Regular.ttf",
        "/usr/share/fonts/liberation-sans/LiberationSans-Regular.ttf",
        "/usr/share/fonts/liberation-sans-fonts/LiberationSans-Regular.ttf",
        "/usr/share/fonts/liberation/LiberationSans-Regular.ttf",
        "/usr/share/fonts/truetype/msttcorefonts/Arial.ttf",
        "/usr/share/fonts/truetype/msttcorefonts/arial.ttf",
        "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
        "/usr/share/fonts/truetype/liberation2/LiberationSans-Regular.ttf",
    ];
    #[cfg(not(any(windows, target_os = "linux")))]
    return &[];
}

fn bold_path(regular: &str) -> Option<PathBuf> {
    let path = PathBuf::from(regular);
    let names: &[&str] = if regular.ends_with("segoeui.ttf") {
        &["seguisb.ttf", "segoeuib.ttf"]
    } else if regular.contains("Liberation") {
        &["LiberationSans-Bold.ttf"]
    } else {
        &[
            "arialbd.ttf",
            "Arialbd.ttf",
            "Arial_Bold.ttf",
            "ArialBold.ttf",
        ]
    };
    names
        .iter()
        .map(|name| path.with_file_name(name))
        .find(|path| path.is_file())
}

/// Read a font only when it parses and covers the sample text. A damaged file is skipped.
fn read(path: &std::path::Path, index: u32, sample: &str) -> Option<FontData> {
    let bytes = std::fs::read(path).ok()?;
    let font = FontRef::try_from_slice_and_index(&bytes, index).ok()?;
    sample
        .chars()
        .all(|letter| font.glyph_id(letter).0 != 0)
        .then(|| FontData {
            index,
            ..FontData::from_owned(bytes)
        })
}

fn definitions(extra: &[(String, Arc<FontData>)]) -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    let bold = FontFamily::Name(BOLD.into());
    let mut names = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let mut bold_names = names.clone();
    for path in regular_paths() {
        let Some(data) = read(path.as_ref(), 0, "Aa1") else {
            continue;
        };
        fonts.font_data.insert("System Sans".into(), Arc::new(data));
        names.insert(0, "System Sans".into());
        bold_names.insert(0, "System Sans".into());
        if let Some(data) = bold_path(path).and_then(|path| read(&path, 0, "Aa1")) {
            fonts
                .font_data
                .insert("System Sans Bold".into(), Arc::new(data));
            bold_names.insert(0, "System Sans Bold".into());
        }
        break;
    }
    for (name, data) in extra {
        fonts.font_data.insert(name.clone(), Arc::clone(data));
        names.push(name.clone());
        bold_names.push(name.clone());
    }
    fonts.families.insert(FontFamily::Proportional, names);
    fonts.families.insert(bold, bold_names);
    fonts
}

pub(super) fn install(ctx: &Context) {
    ctx.set_fonts(definitions(&[]));
}

fn script_paths(script: usize) -> Vec<(PathBuf, u32)> {
    #[cfg(windows)]
    let known: [&[&str]; 3] = [
        &["YuGothM.ttc", "meiryo.ttc", "msgothic.ttc"],
        &["msyh.ttc", "msjh.ttc", "simsun.ttc"],
        &["malgun.ttf", "gulim.ttc"],
    ];
    #[cfg(windows)]
    return known[script]
        .iter()
        .map(|name| (PathBuf::from(r"C:\Windows\Fonts").join(name), 0))
        .collect();
    #[cfg(target_os = "linux")]
    {
        let mut paths: Vec<_> = [
            "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
            "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
            "/usr/share/fonts/google-noto-cjk/NotoSansCJK-Regular.ttc",
            "/usr/share/fonts/google-noto-sans-cjk-fonts/NotoSansCJK-Regular.ttc",
            "/usr/share/fonts/google-noto-sans-cjk-vf-fonts/NotoSansCJK-VF.ttc",
        ]
        .iter()
        .map(|path| (PathBuf::from(path), 0))
        .collect();
        // The desktop's own list covers distributions that use other fonts or folders.
        let language = ["ja", "zh", "ko"][script];
        if let Ok(output) = std::process::Command::new("fc-list")
            .args(["-f", "%{file}\t%{index}\n", &format!(":lang={language}")])
            .output()
        {
            let list = String::from_utf8_lossy(&output.stdout).into_owned();
            let mut found: Vec<_> = list
                .lines()
                .take(200)
                .filter_map(|line| {
                    let (path, index) = line.split_once('\t')?;
                    Some((PathBuf::from(path), index.trim().parse().ok()?))
                })
                .filter(|(path, _): &(PathBuf, u32)| {
                    let name = path.to_string_lossy().to_lowercase();
                    !name.contains("serif") && !name.contains("mono") && !name.contains("bold")
                })
                .collect();
            found.sort_by_key(|(path, _)| !path.to_string_lossy().contains("Regular"));
            paths.extend(found.into_iter().take(6));
        }
        paths
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = script;
        Vec::new()
    }
}

/// Mark the scripts a title uses. YouTube titles often use full-width brackets on their own.
fn scripts(text: &str, needed: &mut [bool; 3]) {
    if text.is_ascii() {
        return;
    }
    let (mut japanese, mut han) = (false, false);
    for letter in text.chars() {
        match letter as u32 {
            0x3000..=0x30FF | 0x31F0..=0x31FF | 0xFF01..=0xFF9F => japanese = true,
            0x3400..=0x9FFF | 0xF900..=0xFAFF | 0x20000..=0x2FA1F => han = true,
            0x1100..=0x11FF | 0x3130..=0x318F | 0xAC00..=0xD7A3 => needed[2] = true,
            _ => {}
        }
    }
    needed[0] |= japanese || han;
    needed[1] |= han && !japanese;
}

type Loaded = Vec<(String, Arc<FontData>)>;

/// Adds large fonts the first time a title needs them, without delaying the window.
#[derive(Default)]
pub(super) struct Typefaces {
    seen: [(usize, usize); 2],
    needed: [bool; 3],
    asked: [bool; 3],
    loaded: Loaded,
    pending: Option<Receiver<Loaded>>,
}

impl Typefaces {
    pub(super) fn update(&mut self, ctx: &Context, v: &View) {
        if self.needed != [true; 3] {
            let lists: [&Vec<Track>; 2] = [&v.db.songs, &v.found.songs];
            for (seen, songs) in self.seen.iter_mut().zip(lists) {
                let key = (songs.as_ptr() as usize, songs.len());
                if *seen != key {
                    *seen = key;
                    for song in songs {
                        for text in [&song.title, &song.artist, &song.album] {
                            scripts(text, &mut self.needed);
                        }
                    }
                }
            }
        }
        if let Some(pending) = &self.pending {
            match pending.try_recv() {
                Ok(fonts) => {
                    self.pending = None;
                    if !fonts.is_empty() {
                        self.loaded.extend(fonts);
                        ctx.set_fonts(definitions(&self.loaded));
                        ctx.request_repaint();
                    }
                }
                Err(TryRecvError::Disconnected) => self.pending = None,
                Err(TryRecvError::Empty) => {}
            }
            return;
        }
        let wanted: Vec<_> = (0..3)
            .filter(|script| self.needed[*script] && !self.asked[*script])
            .collect();
        if wanted.is_empty() {
            return;
        }
        for script in &wanted {
            self.asked[*script] = true;
        }
        let known: Vec<_> = self
            .loaded
            .iter()
            .map(|(_, data)| Arc::clone(data))
            .collect();
        let (send, pending) = mpsc::sync_channel(1);
        let repaint = ctx.clone();
        let started = std::thread::Builder::new()
            .name("bardwidth-fonts".into())
            .spawn(move || {
                let _ = send.send(load(&wanted, &known));
                repaint.request_repaint();
            });
        if started.is_ok() {
            self.pending = Some(pending);
        }
    }
}

fn load(wanted: &[usize], known: &[Arc<FontData>]) -> Loaded {
    let mut fonts: Loaded = Vec::new();
    for &script in wanted {
        // One Noto collection covers all three scripts.
        let covered = known
            .iter()
            .chain(fonts.iter().map(|(_, data)| data))
            .any(|data| {
                FontRef::try_from_slice_and_index(&data.font, data.index).is_ok_and(|font| {
                    SAMPLES[script]
                        .chars()
                        .all(|letter| font.glyph_id(letter).0 != 0)
                })
            });
        if covered {
            continue;
        }
        if let Some(data) = script_paths(script)
            .iter()
            .find_map(|(path, index)| read(path, *index, SAMPLES[script]))
        {
            let name = ["Japanese", "Chinese", "Korean"][script];
            fonts.push((name.into(), Arc::new(data)));
        }
    }
    fonts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_ask_only_for_the_scripts_they_use() {
        for (text, expected) in [
            ("Lose Yourself", [false; 3]),
            ("Beyoncé, Ария, Σκόνη", [false; 3]),
            ("【AMV】 Night Drive", [true, false, false]),
            ("LiSA『紅蓮華』", [true, false, false]),
            ("周杰伦 稻香", [true, true, false]),
            ("아이유 좋은 날", [false, false, true]),
        ] {
            let mut needed = [false; 3];
            scripts(text, &mut needed);
            assert_eq!(needed, expected, "{text}");
        }
    }

    #[test]
    fn a_missing_or_damaged_font_never_stops_the_window() {
        let folder = std::env::temp_dir().join(format!("bardwidth-font-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let damaged = folder.join("damaged.ttf");
        std::fs::write(&damaged, [0_u8; 512]).unwrap();
        assert!(read(&damaged, 0, "A").is_none());
        assert!(read(&folder.join("missing.ttf"), 0, "A").is_none());
        std::fs::remove_dir_all(folder).unwrap();
        let fonts = definitions(&[]);
        for family in [FontFamily::Proportional, FontFamily::Name(BOLD.into())] {
            let names = &fonts.families[&family];
            assert!(!names.is_empty());
            assert!(names.iter().all(|name| fonts.font_data.contains_key(name)));
        }
    }
}
