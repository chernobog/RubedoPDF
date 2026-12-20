#![allow(dead_code)]
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct PageItemSettings {
    pub cache_size_kb: usize,
    pub background_color: [u8; 4], // RGBA
    pub paper_color: [u8; 4],      // RGBA
    pub highlight_color: [u8; 4],  // RGBA
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct DocumentViewSettings {
    pub zoom_factor: f64,
    pub page_spacing: f32,
    pub default_scale_mode: usize, // 0 = ScaleFactor, 1 = FitWidth, 2 = FitPage
    pub default_scale_factor: f64,
    pub default_continuous: bool,
    /// qpdfview-style dark reading mode for page content (Ctrl+I).
    #[serde(default)]
    pub invert_lightness: bool,
    #[serde(default = "default_true")]
    pub unwrap_copied_text: bool,
    #[serde(default)]
    pub sepia_tint: bool,
}

pub const UI_SCALE_MIN: f64 = 0.8;
pub const UI_SCALE_MAX: f64 = 2.5;
pub const UI_SCALE_STEPS: &[f64] = &[0.8, 0.9, 1.0, 1.15, 1.25, 1.5, 1.75, 2.0, 2.25, 2.5];

fn default_ui_scale() -> f64 {
    1.0
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct MainWindowSettings {
    pub track_recently_used: bool,
    pub recently_used_count: usize,
    pub restore_tabs: bool,
    pub restore_bookmarks: bool,
    pub restore_per_file_settings: bool,
    #[serde(default)]
    pub light_theme: bool,
    #[serde(default)]
    pub high_contrast: bool,
    #[serde(default = "default_ui_scale")]
    pub ui_scale: f64,
    #[serde(default = "default_true")]
    pub show_file_path_in_status: bool,
    #[serde(default)]
    pub last_open_dir: Option<String>,
}

impl MainWindowSettings {
    /// Returns `ui_scale` clamped to `UI_SCALE_MIN..=UI_SCALE_MAX` (or `1.0` if non-finite).
    pub fn clamped_ui_scale(&self) -> f64 {
        if self.ui_scale.is_finite() {
            self.ui_scale.clamp(UI_SCALE_MIN, UI_SCALE_MAX)
        } else {
            1.0
        }
    }
}

fn default_tts_voice() -> String {
    "af_heart".to_string()
}

fn default_tts_speed() -> f32 {
    1.0
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct AccessibilitySettings {
    #[serde(default)]
    pub screen_reader_announcements: bool,
    #[serde(default = "default_tts_voice")]
    pub tts_voice: String,
    #[serde(default = "default_tts_speed")]
    pub tts_speed: f32,
}

impl Default for AccessibilitySettings {
    fn default() -> Self {
        Self {
            screen_reader_announcements: false,
            tts_voice: default_tts_voice(),
            tts_speed: default_tts_speed(),
        }
    }
}

impl AccessibilitySettings {
    pub fn clamped_tts_speed(&self) -> f32 {
        if self.tts_speed.is_finite() {
            self.tts_speed.clamp(0.5, 2.0)
        } else {
            1.0
        }
    }
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct AppSettings {
    pub page_item: PageItemSettings,
    pub document_view: DocumentViewSettings,
    pub main_window: MainWindowSettings,
    #[serde(default)]
    pub accessibility: AccessibilitySettings,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            page_item: PageItemSettings {
                cache_size_kb: 32768, // 32MB
                background_color: [80, 80, 80, 255], // Gray background
                paper_color: [255, 255, 255, 255],  // White page
                highlight_color: [255, 255, 0, 100], // Yellow highlight
            },
            document_view: DocumentViewSettings {
                zoom_factor: 1.1,
                page_spacing: 8.0,
                default_scale_mode: 1, // 1 = FitWidth, 2 = FitPage, 0 = ScaleFactor
                default_scale_factor: 1.0,
                default_continuous: true,
                invert_lightness: false,
                unwrap_copied_text: true,
                sepia_tint: false,
            },
            main_window: MainWindowSettings {
                track_recently_used: true,
                recently_used_count: 10,
                restore_tabs: true,
                restore_bookmarks: true,
                restore_per_file_settings: true,
                light_theme: false,
                high_contrast: false,
                ui_scale: 1.0,
                show_file_path_in_status: true,
                last_open_dir: None,
            },
            accessibility: AccessibilitySettings::default(),
        }
    }
}

impl AppSettings {
    /// Loads settings from a TOML file. Creates the file with defaults if it doesn't exist.
    pub fn load_or_create<P: AsRef<Path>>(path: P) -> Self {
        let path = path.as_ref();
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700));
            }
        }

        if path.exists() {
            if let Ok(content) = std::fs::read_to_string(path) {
                if let Ok(settings) = toml::from_str(&content) {
                    return settings;
                }
            }
        }

        let defaults = Self::default();
        if let Ok(content) = toml::to_string_pretty(&defaults) {
            if std::fs::write(path, content).is_ok() {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
                }
            }
        }
        defaults
    }

    /// Saves the current settings to the TOML file.
    pub fn save<P: AsRef<Path>>(&self, path: P) -> Result<(), String> {
        let path = path.as_ref();
        let content = toml::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(path, content).map_err(|e| e.to_string())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deserializes_legacy_toml_and_round_trips_light_theme() {
        let legacy = r#"
            [page_item]
            cache_size_kb = 32768
            background_color = [80, 80, 80, 255]
            paper_color = [255, 255, 255, 255]
            highlight_color = [255, 255, 0, 100]

            [document_view]
            zoom_factor = 1.1
            page_spacing = 8.0
            default_scale_mode = 0
            default_scale_factor = 1.0
            default_continuous = true

            [main_window]
            track_recently_used = true
            recently_used_count = 10
            restore_tabs = true
            restore_bookmarks = true
            restore_per_file_settings = true
        "#;
        let mut settings: AppSettings = toml::from_str(legacy).unwrap();
        assert!(!settings.document_view.invert_lightness);
        assert!(!settings.main_window.light_theme);
        assert!(!settings.main_window.high_contrast);
        assert!(!settings.accessibility.screen_reader_announcements);
        assert_eq!(settings.accessibility.tts_voice, "af_heart");
        assert_eq!(settings.main_window.ui_scale, 1.0);
        assert!(settings.main_window.show_file_path_in_status);

        settings.main_window.light_theme = true;
        settings.main_window.high_contrast = true;
        settings.accessibility.screen_reader_announcements = true;
        settings.accessibility.tts_voice = "bf_emma".to_string();
        settings.accessibility.tts_speed = 1.25;
        settings.main_window.ui_scale = 1.5;
        settings.main_window.show_file_path_in_status = false;
        let encoded = toml::to_string_pretty(&settings).unwrap();
        let decoded: AppSettings = toml::from_str(&encoded).unwrap();
        assert!(decoded.main_window.light_theme);
        assert!(decoded.main_window.high_contrast);
        assert!(decoded.accessibility.screen_reader_announcements);
        assert_eq!(decoded.accessibility.tts_voice, "bf_emma");
        assert_eq!(decoded.accessibility.tts_speed, 1.25);
        assert_eq!(decoded.main_window.ui_scale, 1.5);
        assert!(!decoded.main_window.show_file_path_in_status);
    }

    #[test]
    fn clamped_ui_scale_handles_bounds_and_nan() {
        let mut mw = AppSettings::default().main_window;
        mw.ui_scale = 0.1;
        assert_eq!(mw.clamped_ui_scale(), UI_SCALE_MIN);
        mw.ui_scale = 10.0;
        assert_eq!(mw.clamped_ui_scale(), UI_SCALE_MAX);
        mw.ui_scale = f64::NAN;
        assert_eq!(mw.clamped_ui_scale(), 1.0);
    }
}
