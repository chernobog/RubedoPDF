#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod canvas;
mod cli;
mod db;
mod icons;
mod layout;
mod menu_bar_widget;
mod menu_overlay;
mod modal;
mod pdf_backend;
mod print;
mod settings;
mod ui;

use clap::Parser;
pub use cli::CliArgs;
use iced::Application;
use settings::AppSettings;
use std::path::PathBuf;
use ui::RpdfApp;

fn get_app_dir() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("rubedopdf")
}

pub struct AppFlags {
    pub settings: AppSettings,
    pub cli_args: CliArgs,
    pub settings_path: PathBuf,
}

fn main() -> iced::Result {
    env_logger::Builder::from_default_env()
        .filter_level(log::LevelFilter::Warn)
        .filter(Some("wgpu_core"), log::LevelFilter::Off)
        .filter(Some("wgpu_hal"), log::LevelFilter::Off)
        .filter(Some("winit"), log::LevelFilter::Off)
        .filter(Some("naga"), log::LevelFilter::Off)
        .init();
    let args = CliArgs::parse();
    log::debug!("rubedopdf CLI initialized");

    let app_dir = get_app_dir();
    let settings_path = app_dir.join("config.toml");

    // Initialize Settings
    let settings = AppSettings::load_or_create(&settings_path);

    let flags = AppFlags {
        settings,
        cli_args: args,
        settings_path,
    };

    // Launch Iced GUI Application Window
    let mut settings_gui = iced::Settings::with_flags(flags);
    settings_gui.window.size = (1024, 768);
    settings_gui.window.resizable = true;

    RpdfApp::run(settings_gui)
}
