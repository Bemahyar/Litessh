#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod config;
mod i18n;
mod sftp;
mod ssh;
mod terminal;
mod theme;

use app::LiteSshApp;
use i18n::TextConfig;

fn main() -> eframe::Result {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("tokio runtime failed");

    let rt_handle = rt.handle().clone();
    let text = TextConfig::load();
    let title = text.app_title.clone();

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1160.0, 700.0])
            .with_min_inner_size([720.0, 460.0]),
        ..Default::default()
    };

    eframe::run_native(
        &title,
        options,
        Box::new(move |cc| Ok(Box::new(LiteSshApp::new(cc, rt_handle, text)))),
    )
}
