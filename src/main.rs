#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

rust_i18n::i18n!("locales", fallback = "en");

mod app;
mod assets;
mod banner;
mod class_icon;
mod close;
mod config;
mod confirm;
mod dofus;
mod hooks;
mod i18n;
mod movemode;
mod notify;
mod overlay;
mod platform;
mod theme;
mod tint;
mod tray;
mod triggers;
mod turn;
mod ui;
mod update;

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use eframe::egui;

use platform::single_instance::{self, AcquireResult};

/// Given by the "start with Windows" entry: go straight to the background.
const BACKGROUND_ARG: &str = "--background";

/// The exe to start once this one is closing: the one an update just put in
/// place, or the same one for a restart.
static RELAUNCH: OnceLock<PathBuf> = OnceLock::new();

fn main() -> eframe::Result<()> {
    // After an update or a restart, the previous instance needs a moment to leave.
    let mut tries = if std::env::args().any(|a| a == platform::UPDATED_ARG) { 100 } else { 0 };
    let instance = loop {
        match single_instance::acquire_or_signal_existing() {
            AcquireResult::First(guard) => break guard,
            AcquireResult::SignalledExisting if tries == 0 => std::process::exit(0),
            AcquireResult::SignalledExisting => {
                tries -= 1;
                std::thread::sleep(Duration::from_millis(100));
            }
        }
    };
    platform::remove_old_exe();

    let icon_data = decode_window_icon();

    let viewport = egui::ViewportBuilder::default()
        .with_inner_size([ui::WINDOW_WIDTH, 280.0])
        .with_resizable(false)
        .with_decorations(false)
        .with_transparent(true)
        .with_icon(Arc::new(icon_data))
        .with_title("KrosmOrganizer");

    let options = eframe::NativeOptions {
        viewport,
        centered: true,
        ..Default::default()
    };

    let result = eframe::run_native(
        "KrosmOrganizer",
        options,
        Box::new(move |cc| Ok(Box::new(app::App::new(cc, instance)))),
    );
    if let Some(exe) = RELAUNCH.get() {
        single_instance::release();
        platform::relaunch(exe);
    }
    result
}

fn decode_window_icon() -> egui::IconData {
    let img = image::load_from_memory(platform::WINDOW_ICON_PNG).expect("decode the window icon");
    let side = platform::WINDOW_ICON_SIZE;
    let resized = img.resize_exact(side, side, image::imageops::FilterType::Lanczos3);
    let rgba = resized.to_rgba8();
    let (w, h) = (rgba.width(), rgba.height());
    egui::IconData {
        rgba: rgba.into_raw(),
        width: w,
        height: h,
    }
}
