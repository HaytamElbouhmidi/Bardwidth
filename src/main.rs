#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
//! Bardwidth 0.5.0 | Haytam Elbouhmidi
mod audio;
mod auto_cues;
mod catalog;
mod covers;
mod cue;
mod engine;
mod game;
mod game_text;
mod http;
mod import;
mod league;
mod music_match;
mod profile;
mod scene_ui;
mod scenes;
mod ui;
mod youtube;
mod youtube_playlist;
mod youtube_runtime;
mod ytm_mp4;

use eframe::egui;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1160., 740.])
            .with_min_inner_size([960., 600.])
            .with_icon(ui::icon()),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    eframe::run_native(
        "Bardwidth",
        options,
        Box::new(|cc| Ok(Box::new(ui::App::new(&cc.egui_ctx)))),
    )
}
