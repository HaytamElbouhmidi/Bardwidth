#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
//! Bardwidth | Haytam Elbouhmidi, Mechanical Engineer

// Keep three-part Cargo and updater versions for older installations. Users see
// the same four-part number as the Windows package and Linux distributions.
const DISPLAY_VERSION: &str = concat!(env!("CARGO_PKG_VERSION"), ".0");

mod action;
mod adaptive_music;
mod appearance;
mod audio;
mod audio_analysis;
mod auto_cues;
mod catalog;
mod covers;
mod cue;
mod desktop_context;
mod diagnostics;
mod discovery;
mod engine;
mod game;
mod game_emulators;
mod game_files;
mod game_media;
mod game_process;
mod game_stores;
mod game_text;
mod game_titles;
mod http;
mod import;
mod installed_games;
mod league;
mod media_keys;
mod music_evidence;
mod music_match;
mod music_policy;
mod music_reference;
mod playback_policy;
mod playback_retry;
mod profile;
mod scene_ui;
mod scenes;
mod song_language;
mod song_map;
mod spectrum;
mod steam_appinfo;
mod steam_catalog;
mod steam_games;
mod steam_tags;
mod storage;
mod system_context;
mod ui;
#[cfg(any(windows, target_os = "linux", test))]
mod update;
mod window_size;
mod youtube;
mod youtube_playlist;
mod youtube_runtime;
mod ytm_mp4;

fn main() -> eframe::Result<()> {
    if std::env::var_os("RTEN_NUM_THREADS").is_none() {
        // SAFETY: Set the inference default at entry before starting UI or worker threads.
        unsafe { std::env::set_var("RTEN_NUM_THREADS", "1") };
    }
    #[cfg(any(windows, target_os = "linux"))]
    update::finish_restart();
    let window = window_size::WindowSize::load(&engine::state_folder());
    let viewport = window.viewport().with_icon(ui::icon());
    #[cfg(target_os = "linux")]
    let viewport = viewport.with_app_id(update::desktop_id());
    let options = eframe::NativeOptions {
        viewport,
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    let result = eframe::run_native(
        "Bardwidth",
        options,
        Box::new(move |cc| Ok(Box::new(ui::App::new(&cc.egui_ctx, window)))),
    );
    #[cfg(any(windows, target_os = "linux"))]
    if let Err(error) = &result {
        update::recover_startup_failure();
        #[cfg(windows)]
        {
            use windows_sys::{Win32::UI::WindowsAndMessaging::*, w};
            let text: Vec<u16> = format!("Bardwidth could not open its window.\n\n{error}")
                .encode_utf16()
                .chain([0])
                .collect();
            // The strings remain valid until the native message box closes.
            unsafe {
                MessageBoxW(
                    std::ptr::null_mut(),
                    text.as_ptr(),
                    w!("Bardwidth"),
                    MB_OK | MB_ICONERROR,
                );
            }
        }
        #[cfg(target_os = "linux")]
        eprintln!("Bardwidth could not open its window. {error}");
    }
    result
}
