//! Bardwidth v0.23.0 | Foreground emulator gameplay and window titles.

/// More programs that run old games: the program, then the name it gives itself in the title.
/// Their window is followed as a game even when the title does not say which one it is.
const MORE: &[(&str, &str)] = &[
    // DOS, adventure and home computer games
    ("dosbox", "DOSBox"),
    ("dosbox-x", "DOSBox-X"),
    ("dosbox-staging", "DOSBox Staging"),
    ("scummvm", "ScummVM"),
    ("86box", "86Box"),
    ("pcem", "PCem"),
    ("fs-uae", "FS-UAE"),
    ("winuae", "WinUAE"),
    ("hatari", "Hatari"),
    ("steem", "Steem"),
    ("x64sc", "VICE"),
    ("xvic", "VICE"),
    ("fuse-gtk", "Fuse"),
    ("openmsx", "openMSX"),
    ("bluemsx", "blueMSX"),
    ("applewin", "Apple"),
    ("altirra", "Altirra"),
    ("tsugaru_cui", "TSUGARU"),
    // Arcade
    ("mame", "MAME"),
    ("fbneo", "FBNeo"),
    ("supermodel", "Supermodel"),
    ("teknoparrotui", "TeknoParrot"),
    ("openparrotloader", "TeknoParrot"),
    // Nintendo
    ("snes9x", "Snes9x"),
    ("snes9x-gtk", "Snes9x"),
    ("zsnes", "ZSNES"),
    ("zsnesw", "ZSNES"),
    ("bsnes", "bsnes"),
    ("higan", "higan"),
    ("ares", "ares"),
    ("mesen", "Mesen"),
    ("fceux", "FCEUX"),
    ("nestopia", "Nestopia"),
    ("puneskin", "puNES"),
    ("punes", "puNES"),
    ("project64", "Project64"),
    ("mupen64plus", "Mupen64Plus"),
    ("simple64-gui", "simple64"),
    ("rmg", "Rosalie's Mupen GUI"),
    ("gopher64", "gopher64"),
    ("no$gba", "No$gba"),
    ("nanoboyadvance", "NanoBoyAdvance"),
    ("skyemu", "SkyEmu"),
    ("lime3ds", "Lime3DS"),
    ("mandarine-qt", "Mandarine"),
    ("suyu", "suyu"),
    ("sudachi", "sudachi"),
    ("torzu", "torzu"),
    ("citron", "citron"),
    ("eden", "Eden"),
    // Sega
    ("fusion", "Kega Fusion"),
    ("gens", "Gens"),
    ("blastem", "BlastEm"),
    ("flycast", "Flycast"),
    ("redream", "redream"),
    ("demul", "DEmul"),
    ("yabause", "Yabause"),
    ("kronos", "Kronos"),
    ("ymir", "Ymir"),
    ("ymir-sdl3", "Ymir"),
    // Sony, Microsoft and others
    ("vita3k", "Vita3K"),
    ("shadps4", "shadPS4"),
    ("xemu", "xemu"),
    ("xenia", "xenia"),
    ("xenia_canary", "xenia-canary"),
    ("cxbx", "Cxbx-Reloaded"),
    ("cxbxr", "Cxbx-Reloaded"),
    ("emuhawk", "BizHawk"),
    ("mednafen", "Mednafen"),
    ("stella", "Stella"),
    // Games made for web browsers and fan-made engines
    ("ruffle", "Ruffle"),
    ("ruffle_desktop", "Ruffle"),
    ("flashplayer", "Adobe Flash Player"),
    ("mugen", "M.U.G.E.N"),
    ("ikemen_go", "Ikemen GO"),
    ("openbor", "OpenBOR"),
    ("gzdoom", "GZDoom"),
    ("uzdoom", "UZDoom"),
    ("zandronum", "Zandronum"),
    ("dsda-doom", "dsda-doom"),
    ("eduke32", "EDuke32"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct EmulatorView<'a> {
    /// Some emulators identify gameplay without exposing the running game's name.
    pub(crate) game_title: Option<&'a str>,
}

#[derive(Clone, Copy)]
enum Emulator {
    Mgba,
    VisualBoyAdvance,
    Gambatte,
    SameBoy,
    MelonDs,
    Desmume,
    DuckStation,
    Pcsx,
    Pcsx2,
    Rpcs3,
    Ppsspp,
    RetroArch,
    Cemu,
    Citra,
    Dolphin,
    Ryujinx,
    Yuzu,
}

impl Emulator {
    fn from_executable(executable: &str) -> Option<Self> {
        let file = executable
            .trim()
            .trim_matches('"')
            .rsplit(['/', '\\'])
            .next()?;
        let lowercase;
        let file = if file.bytes().any(|byte| byte.is_ascii_uppercase()) {
            lowercase = file.to_ascii_lowercase();
            lowercase.as_str()
        } else {
            file
        };
        let stem = file.strip_suffix(".exe").unwrap_or(file);
        let stem = stem.strip_suffix(".appimage").unwrap_or(stem);
        Some(match stem {
            "mgba" | "mgba-qt" | "mgba-sdl" => Self::Mgba,
            "visualboyadvance"
            | "visualboyadvance-m"
            | "visualboyadvance-m-wx64"
            | "vbam"
            | "vbam-wx" => Self::VisualBoyAdvance,
            "gambatte" | "gambatte_qt" | "gambatte-qt" => Self::Gambatte,
            "sameboy" | "sameboy-sdl" => Self::SameBoy,
            "melonds" | "melonds-qt" => Self::MelonDs,
            "desmume" | "desmume-gtk" | "desmume-gtk2" | "desmume_0.9.13_x64" | "desmume_x64"
            | "desmume_x86" => Self::Desmume,
            "duckstation"
            | "duckstation-qt"
            | "duckstation-qt-x64"
            | "duckstation-qt-x64-releaseltcg"
            | "duckstation-nogui-x64-releaseltcg" => Self::DuckStation,
            "pcsx" | "pcsxr" | "pcsx-rearmed" | "epsxe" | "psxfin" => Self::Pcsx,
            "pcsx2"
            | "pcsx2-qt"
            | "pcsx2-qtx64"
            | "pcsx2-qtx64-avx2"
            | "pcsx2-qtx64-sse4"
            | "pcsx2-qtx64-release"
            | "pcsx2-qtx64-avx2-release"
            | "pcsx2-avx2" => Self::Pcsx2,
            "rpcs3" => Self::Rpcs3,
            "ppsspp" | "ppssppsdl" | "ppssppqt" | "ppssppwindows" | "ppssppwindows64" => {
                Self::Ppsspp
            }
            "retroarch" | "retroarch64" => Self::RetroArch,
            "cemu" | "cemu_x64" => Self::Cemu,
            "citra" | "citra-qt" | "azahar" | "azahar-qt" => Self::Citra,
            "dolphin-emu" | "dolphin-emu-qt2" => Self::Dolphin,
            // Dolphin is also the KDE file manager. The emulator's Linux image is dolphin-emu.
            "dolphin" if cfg!(windows) => Self::Dolphin,
            "ryujinx" | "ryujinx.ava" => Self::Ryujinx,
            "yuzu" | "yuzu-early-access" => Self::Yuzu,
            _ => return None,
        })
    }

    fn names(self) -> &'static [&'static str] {
        match self {
            Self::Mgba => &["mGBA"],
            Self::VisualBoyAdvance => &["VisualBoyAdvance-M", "VisualBoyAdvance", "VBA-M"],
            Self::Gambatte => &["Gambatte"],
            Self::SameBoy => &["SameBoy"],
            Self::MelonDs => &["melonDS"],
            Self::Desmume => &["DeSmuME"],
            Self::DuckStation => &["DuckStation"],
            Self::Pcsx => &[
                "PCSX-Reloaded",
                "PCSX ReARMed",
                "PCSXR",
                "PCSX",
                "ePSXe",
                "pSX",
            ],
            Self::Pcsx2 => &["PCSX2"],
            Self::Rpcs3 => &["RPCS3"],
            Self::Ppsspp => &["PPSSPP"],
            Self::RetroArch => &["RetroArch"],
            Self::Cemu => &["Cemu"],
            Self::Citra => &["Citra", "Azahar"],
            Self::Dolphin => &["Dolphin"],
            Self::Ryujinx => &["Ryujinx"],
            Self::Yuzu => &["yuzu"],
        }
    }

    fn plain_title(self) -> bool {
        matches!(
            self,
            Self::DuckStation
                | Self::Pcsx2
                | Self::Ppsspp
                | Self::Citra
                | Self::Ryujinx
                | Self::Yuzu
        )
    }
}

pub(crate) fn is_emulator(executable: &str) -> bool {
    Emulator::from_executable(executable).is_some() || another(executable).is_some()
}

/// Version and system marks may follow the program name, other letters make it another program.
fn another(executable: &str) -> Option<&'static str> {
    let file = executable
        .trim()
        .trim_matches('"')
        .rsplit(['/', '\\'])
        .next()?
        .to_ascii_lowercase();
    let stem = file.strip_suffix(".exe").unwrap_or(&file);
    let stem = stem.strip_suffix(".appimage").unwrap_or(stem);
    MORE.iter()
        .filter(|(program, _)| {
            stem.strip_prefix(program).is_some_and(|rest| {
                matches!(rest, "" | "32" | "64" | "w" | "64w")
                    || rest.starts_with(['-', '_', '.', ' '])
            })
        })
        .max_by_key(|(program, _)| program.len())
        .map(|(_, name)| *name)
}

/// The game in a title such as `DOSBox 0.74, Cpu speed: 3000 cycles, Program: DOOM`.
fn named_game<'a>(own: &str, title: &'a str) -> Option<&'a str> {
    let mut parts = vec![title];
    for delimiter in [" - ", " | ", " \u{2013} ", " \u{2014} ", ": ", ", ", "    "] {
        parts = parts
            .into_iter()
            .flat_map(|part| part.split(delimiter))
            .collect();
    }
    let own = own.to_ascii_lowercase();
    let mut after_program = false;
    let mut found = None;
    for part in parts.into_iter().map(str::trim) {
        let lower = part.to_ascii_lowercase();
        if std::mem::take(&mut after_program) {
            let shell = matches!(lower.as_str(), "dosbox" | "command" | "4dos" | "autoexec");
            return (!shell && !lower.is_empty()).then_some(part);
        }
        if lower == "program" {
            after_program = true;
            continue;
        }
        let part = part.split(['(', '[']).next()?.trim();
        let part = rom_extension(part).map_or(part, |(name, _)| name);
        let lower = part.to_ascii_lowercase();
        let status = lower.starts_with(&own)
            || version_label(part)
            || chrome(&lower)
            || !lower.chars().any(char::is_alphabetic)
            || [
                "cycles",
                "cpu speed",
                "frameskip",
                "fps",
                "press ",
                "to capture",
                "vsync",
            ]
            .iter()
            .any(|word| lower.contains(word))
            || ["opengl", "vulkan", "direct3d", "d3d", "software"]
                .iter()
                .any(|renderer| lower.starts_with(renderer));
        if !status && found.is_none() {
            found = Some(part);
        }
    }
    found
}

/// Recognize a game from formats used by that emulator, given a foreground window title.
/// FPS-only titles can establish that a game is running without supplying its identity.
pub(crate) fn game_window<'a>(executable: &str, title: &'a str) -> Option<EmulatorView<'a>> {
    let title = title.trim();
    if title.is_empty() || title.len() > 512 || title.chars().any(char::is_control) {
        return None;
    }
    let Some(emulator) = Emulator::from_executable(executable) else {
        return another(executable).map(|own| EmulatorView {
            game_title: named_game(own, title),
        });
    };

    let title = match emulator {
        Emulator::MelonDs => melon_player_window(title),
        Emulator::DuckStation | Emulator::Pcsx2 => [" [Devel]", " [DebugFast]", " [Debug]"]
            .iter()
            .find_map(|suffix| title.strip_suffix(suffix))
            .unwrap_or(title),
        _ => title,
    };
    if matches!(emulator, Emulator::MelonDs) && melon_fps_title(title) {
        return Some(EmulatorView { game_title: None });
    }
    if matches!(emulator, Emulator::Rpcs3)
        && let Some(game) = rpcs3_game(title)
    {
        return candidate(emulator, game).map(named);
    }

    let mut tagged = false;
    let mut game = title;
    // Strip a recognisable platform label from either edge. Keep delimiters that
    // belong to the game title itself.
    for delimiter in [" | ", " - ", " — ", " – ", " :: ", ": "] {
        if let Some((head, tail)) = game.split_once(delimiter)
            && let Some(channel) = frontend_label(emulator, head)
        {
            if channel {
                return None;
            }
            game = tail.trim();
            tagged = true;
            break;
        }
        if let Some((head, tail)) = game.rsplit_once(delimiter)
            && let Some(channel) = frontend_label(emulator, tail)
        {
            if channel {
                return None;
            }
            game = head.trim();
            tagged = true;
            break;
        }
    }
    if !tagged && !emulator.plain_title() {
        return None;
    }

    if matches!(emulator, Emulator::Desmume) && tagged && desmume_running_title(game) {
        return Some(EmulatorView { game_title: None });
    }
    if matches!(emulator, Emulator::Mgba | Emulator::Gambatte)
        && let Some((name, version)) = game.rsplit_once(" - ")
        && version_label(version)
    {
        game = name.trim();
    }
    if matches!(emulator, Emulator::RetroArch) {
        game = retroarch_game(game)?;
    }
    if matches!(emulator, Emulator::Dolphin) {
        return dolphin_window(game);
    }
    candidate(emulator, game).map(named)
}

fn named(game: &str) -> EmulatorView<'_> {
    EmulatorView {
        game_title: Some(game),
    }
}

/// Return whether an optional English frontend label denotes a menu/window role.
fn frontend_label(emulator: Emulator, part: &str) -> Option<bool> {
    for name in emulator.names() {
        let part = part.trim();
        let Some(prefix) = part.get(..name.len()) else {
            continue;
        };
        if !prefix.eq_ignore_ascii_case(name) {
            continue;
        }
        let mut remainder = part[name.len()..].trim();
        if matches!(emulator, Emulator::VisualBoyAdvance)
            && let Some((prefix, player)) = remainder.rsplit_once(" player ")
            && player.parse::<u8>().is_ok()
        {
            remainder = prefix;
        }
        if remainder.is_empty()
            || version_label(remainder)
            || (matches!(emulator, Emulator::Dolphin) && remainder.parse::<u32>().is_ok())
        {
            return Some(false);
        }
        let remainder = remainder.to_ascii_lowercase();
        if matches!(
            remainder.as_str(),
            "nightly" | "development" | "dev" | "preview" | "early access" | "qt" | "sdl"
        ) {
            return Some(false);
        }
        if chrome(&remainder) {
            return Some(true);
        }
    }
    None
}

fn version_label(text: &str) -> bool {
    let text = text.trim();
    let has_prefix = text.starts_with(['v', 'V']);
    let text = text.strip_prefix(['v', 'V']).unwrap_or(text).trim_start();
    let mut words = text.split_whitespace();
    let Some(version) = words.next() else {
        return false;
    };
    version.starts_with(|c: char| c.is_ascii_digit())
        && (has_prefix || version.contains('.'))
        && version.len() <= 40
        && version
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || ".-+_".contains(c))
        && words.all(|word| {
            matches!(
                word.to_ascii_lowercase().trim_matches(['(', ')']),
                "x86"
                    | "x64"
                    | "64-bit"
                    | "32-bit"
                    | "debug"
                    | "release"
                    | "nightly"
                    | "dev"
                    | "jit"
                    | "sdl"
            ) || word
                .trim_matches(['(', ')'])
                .strip_prefix(['r', 'g'])
                .is_some_and(|rev| !rev.is_empty() && rev.bytes().all(|b| b.is_ascii_hexdigit()))
        })
}

fn numeric_fps(text: &str) -> bool {
    let head = text.trim();
    let Ok(number) = head.parse::<f32>() else {
        return false;
    };
    number.is_finite()
        && (0.0..=10_000.0).contains(&number)
        && head.bytes().all(|b| b.is_ascii_digit() || b == b'.')
}

fn strip_fps_annotation(title: &str) -> &str {
    let Some((base, suffix)) = title.rsplit_once(" (") else {
        return title;
    };
    let unit = suffix.trim_end_matches(')');
    if suffix.ends_with(')')
        && let Some(value) = unit.get(..unit.len().saturating_sub(3))
        && unit
            .get(value.len()..)
            .is_some_and(|x| x.eq_ignore_ascii_case("fps"))
        && numeric_fps(value)
    {
        base.trim()
    } else {
        title
    }
}

fn melon_player_window(title: &str) -> &str {
    if let Some((prefix, rest)) = title
        .strip_prefix('[')
        .and_then(|text| text.split_once(']'))
        && prefix.starts_with(['p', 'w'])
        && prefix.bytes().any(|b| b.is_ascii_digit())
        && prefix
            .bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'p' | b'w' | b':'))
    {
        rest.trim_start()
    } else {
        title
    }
}

fn melon_fps_title(title: &str) -> bool {
    let Some((rates, label)) = title
        .strip_prefix('[')
        .and_then(|text| text.split_once(']'))
    else {
        return false;
    };
    rates
        .split_once('/')
        .is_some_and(|(actual, target)| numeric_fps(actual) && numeric_fps(target))
        && frontend_label(Emulator::MelonDs, label) == Some(false)
}

fn desmume_running_title(title: &str) -> bool {
    if title.eq_ignore_ascii_case("Running") {
        return true;
    }
    let lower = title.to_ascii_lowercase();
    lower.split_once("fps").is_some_and(|(count, suffix)| {
        numeric_fps(count) && (suffix.is_empty() || suffix.starts_with(", "))
    })
}

fn rpcs3_game(title: &str) -> Option<&str> {
    let mut parts = title.splitn(4, " | ");
    let fps = parts.next()?.strip_prefix("FPS: ")?;
    if !numeric_fps(fps) {
        return None;
    }
    let renderer = parts.next()?;
    if !matches!(renderer, "Vulkan" | "OpenGL" | "Null") {
        return None;
    }
    parts.next()?;
    let game = parts.next()?.trim();
    let (name, serial) = game.rsplit_once(" [")?;
    let serial = serial.strip_suffix(']')?;
    (serial.len() == 9
        && serial.as_bytes()[..4].iter().all(u8::is_ascii_uppercase)
        && serial.as_bytes()[4..].iter().all(u8::is_ascii_digit))
    .then_some(name)
}

fn dolphin_window(title: &str) -> Option<EmulatorView<'_>> {
    let mut parts = title.splitn(4, " | ");
    let first = parts.next()?.trim();
    if dolphin_cpu(first)
        && let Some(backend) = parts.next()
        && dolphin_renderer(backend)
        && let Some(dsp) = parts.next()
        && matches!(dsp, "HLE" | "LLE")
    {
        return match parts.next() {
            Some(game) => candidate(Emulator::Dolphin, game).map(named),
            None => Some(EmulatorView { game_title: None }),
        };
    }
    // Older Dolphin builds can format the app, renderer and title differently.
    let game = title.rsplit(" | ").next()?.trim();
    if dolphin_cpu(game)
        || dolphin_renderer(game)
        || matches!(game, "HLE" | "LLE")
        || game.starts_with("FPS:")
        || game.starts_with("VPS:")
    {
        return None;
    }
    candidate(Emulator::Dolphin, game).map(named)
}

fn dolphin_cpu(text: &str) -> bool {
    let cpu = text.to_ascii_lowercase();
    (cpu.starts_with("jit") || cpu.starts_with("interpreter"))
        && (cpu.ends_with(" dc") || cpu.ends_with(" sc"))
}

fn dolphin_renderer(text: &str) -> bool {
    let backend = text.trim().to_ascii_lowercase();
    matches!(
        backend.as_str(),
        "vulkan" | "opengl" | "software renderer" | "no renderer" | "d3d" | "d3d12" | "metal"
    ) || backend.starts_with("direct3d")
}

fn retroarch_core(text: &str) -> bool {
    let lower = text.trim().trim_matches(['[', ']']).to_ascii_lowercase();
    [
        "mgba",
        "gambatte",
        "sameboy",
        "melonds",
        "desmume",
        "pcsx-rearmed",
        "pcsx rearmed",
        "beetle psx",
        "snes9x",
        "bsnes",
        "genesis plus gx",
        "flycast",
        "mupen64plus",
        "parallel n64",
        "nestopia",
        "fceumm",
        "mesen",
        "vba-m",
        "vbam",
        "dolphin",
        "no core",
        "core info",
    ]
    .iter()
    .any(|core| {
        lower.strip_prefix(core).is_some_and(|end| {
            end.is_empty()
                || end
                    .strip_prefix(' ')
                    .is_some_and(|detail| detail.starts_with(['(', '[']) || version_label(detail))
        })
    })
}

fn retroarch_game(title: &str) -> Option<&str> {
    let head = title.split(" || ").next()?.trim();
    if retroarch_core(head) {
        return None;
    }
    for delimiter in [" | ", " - "] {
        if let Some((left, right)) = head.rsplit_once(delimiter) {
            if retroarch_core(right) {
                return Some(left.trim());
            }
            if retroarch_core(left) {
                return Some(right.trim());
            }
        }
    }
    // A core name alone does not prove RetroArch has loaded a game.
    // Accept a single component only when it is a recognisable ROM filename.
    rom_extension(head).map(|(name, _)| name)
}

fn rom_extension(title: &str) -> Option<(&str, &str)> {
    let (base, extension) = title.rsplit_once('.')?;
    matches!(
        extension.to_ascii_lowercase().as_str(),
        "gb" | "gbc"
            | "gba"
            | "nds"
            | "sfc"
            | "smc"
            | "nes"
            | "n64"
            | "z64"
            | "v64"
            | "iso"
            | "cue"
            | "chd"
            | "pbp"
            | "3ds"
            | "cci"
            | "nsp"
            | "xci"
    )
    .then_some((base.trim(), extension))
}

fn candidate(emulator: Emulator, title: &str) -> Option<&str> {
    let mut title = strip_fps_annotation(title.trim());
    if matches!(emulator, Emulator::Mgba)
        && let Some((name, annotation)) = title.rsplit_once(" - ")
        && let Some(player) = annotation.trim().strip_prefix("Player ")
        && let Some((number, total)) = player.split_once(" of ")
        && number.parse::<u8>().is_ok()
        && total.parse::<u8>().is_ok()
    {
        title = name.trim();
    }
    let title = rom_extension(title).map_or(title, |(name, _)| name);
    let title = title.trim_matches([' ', '"']);
    let lower = title.to_ascii_lowercase();
    if title.is_empty()
        || frontend_label(emulator, title).is_some()
        || version_label(title)
        || chrome(&lower)
        || title.contains('\\')
        || title.starts_with('/')
        || title.chars().all(|c| !c.is_alphanumeric())
    {
        return None;
    }
    // A game name followed by a known tools pane is still a tools window.
    for delimiter in [" - ", " | ", " — ", " – ", ": "] {
        if let Some((first, last)) = lower.split_once(delimiter)
            && (chrome(first) || chrome(last))
        {
            return None;
        }
    }
    Some(title)
}

fn chrome(lower: &str) -> bool {
    matches!(
        lower,
        "pause"
            | "paused"
            | "running"
            | "loading"
            | "booting"
            | "bios"
            | "system menu"
            | "firmware"
            | "main menu"
            | "game list"
            | "open"
            | "open file"
            | "select a file"
            | "choose a file"
            | "select a folder"
            | "open rom"
            | "load rom"
            | "open game"
            | "choose rom"
            | "library"
            | "settings"
            | "options"
            | "preferences"
            | "configuration"
            | "about"
            | "select game"
            | "game properties"
            | "game settings"
            | "memory card manager"
            | "memory card editor"
            | "controller settings"
            | "input configuration"
            | "log"
            | "console"
            | "log window"
            | "debugger"
            | "memory viewer"
            | "memory search"
            | "frame debugger"
            | "cheats"
            | "cheat manager"
            | "save state"
            | "load state"
            | "shader editor"
            | "texture replacement"
            | "texture packs"
            | "save slots"
            | "load resume state"
            | "confirm shutdown"
            | "warning"
            | "error"
            | "update available"
            | "big picture"
            | "no game"
            | "no disc"
            | "no content"
            | "no core"
    ) || lower.ends_with(" emulator")
        || [
            "settings:",
            "error:",
            "warning:",
            "memory viewer - ",
            "memory card editor - ",
            "debugger - ",
            "debugger:",
            "memory search - ",
            "ram search",
            "ram watch",
            "input config",
            "controller settings",
            "video settings",
            "audio settings",
            "controller configuration",
            "game properties:",
            "choose file",
            "select file",
            "open a file",
            "select ",
            "about ",
            "install firmware",
            "loading…",
            "loading...",
            "booting bios",
            "configuring ",
            "downloading ",
        ]
        .iter()
        .any(|prefix| lower.starts_with(prefix))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn programs_for_old_games_are_followed_and_name_the_game_when_they_can() {
        for (program, title, expected) in [
            (
                "DOSBox.exe",
                "DOSBox 0.74-3, Cpu speed:     3000 cycles, Frameskip  0, Program:    DOOM2",
                Some("DOOM2"),
            ),
            (
                "dosbox",
                "DOSBox 0.74-3, Cpu speed: max 100% cycles, Frameskip  0, Program:   DOSBOX",
                None,
            ),
            (
                "dosbox-x.exe",
                "DOSBox-X 2023.10.06: KEEN4E - 3000 cycles/ms",
                Some("KEEN4E"),
            ),
            (
                "scummvm.exe",
                "Beneath a Steel Sky (v0.0372 CD/DOS)",
                Some("Beneath a Steel Sky"),
            ),
            ("scummvm", "ScummVM", None),
            (
                "mame64.exe",
                "MAME: Street Fighter II (World 910411) [sf2ce]",
                Some("Street Fighter II"),
            ),
            (
                "snes9x-x64.exe",
                "Super Metroid (JU).sfc - Snes9x 1.62.3",
                Some("Super Metroid"),
            ),
            (
                "Project64.exe",
                "SUPER MARIO 64 - Project64 3.0.1",
                Some("SUPER MARIO 64"),
            ),
            ("fceux64.exe", "FCEUX 2.6.4: Contra", Some("Contra")),
            ("ruffle.exe", "Ruffle - bloons.swf", Some("bloons.swf")),
            ("gzdoom", "GZDoom 4.12.2", None),
        ] {
            let view = game_window(program, title);
            assert_eq!(
                view.map(|view| view.game_title),
                Some(expected),
                "{program}: {title}"
            );
        }
        for other in ["fusion360.exe", "steemit.exe", "x64dbg.exe", "arescue.exe"] {
            assert!(!is_emulator(other), "{other}");
        }
    }

    fn game<'a>(executable: &str, title: &'a str) -> Option<&'a str> {
        game_window(executable, title).and_then(|view| view.game_title)
    }

    #[test]
    fn recognizes_game_boy_game_titles_and_preserves_punctuation() {
        assert_eq!(
            game(
                "C:\\Games\\mGBA.exe",
                "mGBA - The Legend of Zelda: The Minish Cap (59 fps) - 0.10.5"
            ),
            Some("The Legend of Zelda: The Minish Cap")
        );
        assert_eq!(
            game("mgba-qt", "mGBA - Metroid - Zero Mission.gba - 0.10.5"),
            Some("Metroid - Zero Mission")
        );
        assert_eq!(
            game(
                "VisualBoyAdvance-M.exe",
                "Pokémon Crystal.gbc - VisualBoyAdvance-M"
            ),
            Some("Pokémon Crystal")
        );
        assert_eq!(
            game(
                "mGBA",
                "mGBA - Link's Awakening -  Player 1 of 2 (59 fps) - 0.10.5"
            ),
            Some("Link's Awakening")
        );
        assert!(is_emulator("sameboy"));
        assert_eq!(game_window("sameboy", "SameBoy v1.0.2"), None);
    }

    #[test]
    fn recognizes_ds_fps_and_named_titles_with_unknown_name_fallback() {
        for (exe, title) in [
            ("melonds", "[59/60] melonDS 1.1"),
            ("melonDS.exe", "[p2:w2] [61/60] melonDS 1.2"),
            ("desmume-gtk", "DeSmuME - Running"),
            ("desmume-gtk", "DeSmuME - 58fps, 0 skipped, draw: 40fps"),
        ] {
            assert_eq!(
                game_window(exe, title),
                Some(EmulatorView { game_title: None })
            );
        }
        assert_eq!(game_window("melonds", "[p1] melonDS 1.1"), None);
        assert_eq!(game_window("desmume", "DeSmuME - Paused"), None);
        assert_eq!(
            game(
                "DeSmuME_0.9.13_x64.exe",
                "DeSmuME 0.9.13 x64 | Pokémon Black Version"
            ),
            Some("Pokémon Black Version")
        );
    }

    #[test]
    fn recognizes_playstation_game_titles() {
        assert_eq!(
            game("duckstation-qt", "Final Fantasy IX"),
            Some("Final Fantasy IX")
        );
        assert_eq!(
            game("pcsx2-qtx64-avx2.exe", "Shadow of the Colossus [Debug]"),
            Some("Shadow of the Colossus")
        );
        assert_eq!(
            game(
                "rpcs3.exe",
                "FPS: 59.94 | Vulkan | NVIDIA GeForce | Demon's Souls [BLUS30443]"
            ),
            Some("Demon's Souls")
        );
        assert_eq!(
            game_window("rpcs3", "FPS: ???? | Vulkan | GPU | Game [BLUS00123]"),
            None
        );
        assert_eq!(
            game("PCSXR.exe", "PCSX-Reloaded - Suikoden II"),
            Some("Suikoden II")
        );
        assert_eq!(
            game_window("duckstation-qt", "Game Properties: Final Fantasy IX"),
            None
        );
    }

    #[test]
    fn title_metadata_does_not_turn_game_libraries_into_gameplay() {
        for (exe, title) in [
            ("firefox", "mGBA - Pokémon Emerald (59 fps) - 0.10.5"),
            ("RetroArch", "RetroArch 1.21.0 - mGBA (0.10.5)"),
            ("RetroArch", "RetroArch - No Core"),
            ("PCSX2", "PCSX2 v2.4.0"),
            ("PCSX2", "PCSX2 v2.4.0 [Devel]"),
            ("PCSX2", "PCSX2 Settings"),
            ("PCSX2", "Settings - PCSX2"),
            ("DuckStation", "Log Window"),
            ("DuckStation", "Memory Card Editor - Final Fantasy IX"),
            ("melonds", "[p2] [59/60] melonDS Settings"),
            ("dolphin-emu", "Dolphin 2506 | Vulkan | FPS: 60"),
        ] {
            assert_eq!(game_window(exe, title), None, "{exe} {title}");
        }
    }

    #[test]
    fn dolphin_renderer_status_establishes_play_without_a_game_name() {
        assert_eq!(
            game_window("dolphin-emu", "Dolphin 2506 | JIT64 DC | Vulkan | HLE"),
            Some(EmulatorView { game_title: None })
        );
        assert_eq!(
            game(
                "dolphin-emu",
                "Dolphin 2506 | JIT64 DC | Vulkan | HLE | Mario Kart Wii"
            ),
            Some("Mario Kart Wii")
        );
        if cfg!(not(windows)) {
            assert!(!is_emulator("dolphin"));
        }
    }

    #[test]
    fn retains_existing_emulator_recognition() {
        for (exe, title, expected) in [
            (
                "RetroArch",
                "RetroArch - Chrono Trigger - Snes9x",
                "Chrono Trigger",
            ),
            ("Citra.exe", "Citra | Pokémon X", "Pokémon X"),
            (
                "dolphin-emu",
                "Dolphin | JIT64 DC | Vulkan | Super Mario Galaxy",
                "Super Mario Galaxy",
            ),
            ("rpcs3", "RPCS3 0.0.41 | Gran Turismo 6", "Gran Turismo 6"),
            (
                "Ryujinx.exe",
                "Ryujinx - Pokémon Legends: Arceus",
                "Pokémon Legends: Arceus",
            ),
            (
                "Cemu.exe",
                "The Legend of Zelda: Breath of the Wild - Cemu 2.6",
                "The Legend of Zelda: Breath of the Wild",
            ),
        ] {
            assert_eq!(game(exe, title), Some(expected), "{exe} {title}");
        }
    }
}
