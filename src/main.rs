#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod canvas;
mod cli;
mod db;
mod icons;
mod ipc;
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
use settings::AppSettings;
use std::path::PathBuf;
use std::sync::Arc;
use ui::RpdfApp;

fn get_app_dir() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("rubedopdf")
}

#[derive(Clone)]
pub struct AppFlags {
    pub settings: AppSettings,
    pub cli_args: CliArgs,
    pub settings_path: PathBuf,
    pub ipc_inbox: Option<Arc<ipc::IpcInbox>>,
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

    let ipc_inbox = if args.unique || args.instance.is_some() {
        let instance = args.instance.as_deref().unwrap_or("default");
        let abs_paths: Vec<PathBuf> = args
            .parse_target_files()
            .into_iter()
            .map(|t| {
                std::fs::canonicalize(&t.path).unwrap_or_else(|_| {
                    if t.path.is_absolute() {
                        t.path
                    } else {
                        std::env::current_dir()
                            .unwrap_or_else(|_| PathBuf::from("."))
                            .join(t.path)
                    }
                })
            })
            .collect();
        if ipc::try_forward_to_existing(instance, &abs_paths) {
            return Ok(());
        }
        ipc::start_server(instance)
    } else {
        None
    };

    let app_dir = get_app_dir();
    let settings_path = app_dir.join("config.toml");

    // Initialize Settings
    let settings = AppSettings::load_or_create(&settings_path);

    let flags = AppFlags {
        settings,
        cli_args: args,
        settings_path,
        ipc_inbox,
    };

    let app_icon = iced::window::icon::from_file_data(
        include_bytes!("../packaging/assets/rubedopdf-256.png"),
        None,
    )
    .ok();

    let mut window_settings = iced::window::Settings {
        size: iced::Size::new(1024.0, 768.0),
        icon: app_icon,
        ..Default::default()
    };
    #[cfg(target_os = "linux")]
    {
        window_settings.platform_specific.application_id =
            std::env::var("FLATPAK_ID").unwrap_or_else(|_| "rubedopdf".to_string());
    }

    // Launch Iced GUI Application Window
    iced::application(
        move || RpdfApp::new(flags.clone()),
        RpdfApp::update,
        RpdfApp::view,
    )
    .title(RpdfApp::title)
    .theme(RpdfApp::theme)
    .scale_factor(RpdfApp::scale_factor)
    .subscription(RpdfApp::subscription)
    .window(window_settings)
    .run()
}
