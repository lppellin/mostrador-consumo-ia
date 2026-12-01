#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod band;
mod claude;
mod config;
mod login;
mod meter;
mod model;
mod panel;
mod settings;
mod theme;
mod tray;
mod widgets;
mod window;
mod worker;

use crate::app::App;
use crate::theme::{H, W};
use eframe::egui;

/// Titulo da janela do painel; tambem usado para achar a janela no Windows.
pub const MAIN_WINDOW_TITLE: &str = "Mostrador";

fn main() -> eframe::Result<()> {
    let _ = std::fs::create_dir_all(config::dir());
    std::panic::set_hook(Box::new(|info| {
        let path = config::dir().join("crash.log");
        let _ = std::fs::write(path, format!("{info}\n"));
    }));

    let cfg = config::AppConfig::load();

    let mut viewport = egui::ViewportBuilder::default()
        .with_title(MAIN_WINDOW_TITLE)
        .with_app_id("mostrador")
        .with_inner_size([W, H])
        .with_resizable(false)
        .with_decorations(false)
        .with_transparent(true)
        .with_always_on_top()
        .with_taskbar(false)
        .with_has_shadow(false)
        .with_icon(theme::icon_data(64));

    if let Some([x, y]) = cfg.position {
        viewport = viewport.with_position([x, y]);
    }

    let options = eframe::NativeOptions {
        viewport,
        multisampling: 4,
        ..Default::default()
    };

    eframe::run_native(
        "Mostrador",
        options,
        Box::new(move |cc| {
            theme::install(&cc.egui_ctx);
            Ok(Box::new(App::new(cc, cfg)))
        }),
    )
}
