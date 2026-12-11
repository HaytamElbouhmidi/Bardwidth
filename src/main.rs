#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
//! Bardwidth 0.4.0 | Haytam Elbouhmidi
mod audio;
mod catalog;
mod covers;
mod cue;
mod engine;
mod game;
mod http;
mod import;
mod league;
mod profile;
mod scene_ui;
mod scenes;
mod ui;
mod youtube;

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
