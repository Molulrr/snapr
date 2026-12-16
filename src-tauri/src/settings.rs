//! Einstellungen: laden, speichern, anwenden.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State};

use crate::state::AppState;

/// Ein Workflow: eigener Hotkey + was nach der Aufnahme passiert.
#[derive(Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Workflow {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    pub hotkey: String,
    /// "region" | "fullscreen" | "last"
    pub mode: String,
    pub copy: bool,
    pub save: bool,
    pub pin: bool,
    pub edit: bool,
    /// Text erkennen und als Text kopieren
    pub ocr: bool,
}

impl Default for Workflow {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: "Neuer Workflow".into(),
            enabled: true,
            hotkey: String::new(),
            mode: "region".into(),
            copy: true,
            save: false,
            pin: false,
            edit: false,
            ocr: false,
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub hotkey_region: String,
    pub hotkey_fullscreen: String,
    pub hotkey_last_region: String,
    pub copy_to_clipboard: bool,
    pub auto_save: bool,
    pub save_dir: Option<String>,
    /// "png" | "jpg" | "webp"
    pub format: String,
    pub jpeg_quality: u8,
    pub show_quick_card: bool,
    pub quick_card_seconds: u32,
    pub detect_windows: bool,
    pub show_magnifier: bool,
    pub theme: String,
    pub autostart: bool,
    pub history_enabled: bool,
    pub history_limit: u32,
    /// Text in Screenshots erkennen, damit der Verlauf durchsuchbar ist
    pub ocr_index: bool,
    pub workflows: Vec<Workflow>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            hotkey_region: "PrintScreen".into(),
            hotkey_fullscreen: "Ctrl+PrintScreen".into(),
            hotkey_last_region: "Shift+PrintScreen".into(),
            copy_to_clipboard: true,
            auto_save: false,
            save_dir: None,
            format: "png".into(),
            jpeg_quality: 90,
            show_quick_card: true,
            quick_card_seconds: 6,
            detect_windows: true,
            show_magnifier: true,
            theme: "system".into(),
            autostart: false,
            history_enabled: true,
            history_limit: 200,
            ocr_index: true,
            workflows: vec![
                Workflow {
                    id: "ocr".into(),
                    name: "Text erkennen".into(),
                    hotkey: "Ctrl+Shift+PrintScreen".into(),
                    copy: false,
                    ocr: true,
                    ..Workflow::default()
                },
                Workflow {
                    id: "edit".into(),
                    name: "Bereich im Editor öffnen".into(),
                    enabled: false,
                    copy: false,
                    edit: true,
                    ..Workflow::default()
                },
            ],
        }
    }
}

fn file(app: &AppHandle) -> PathBuf {
    app.path()
        .app_config_dir()
        .unwrap_or_else(|_| PathBuf::from("."))
        .join("settings.json")
}

/// Lädt die Einstellungen. Der bool ist `true` beim allerersten Start.
pub fn load(app: &AppHandle) -> (Settings, bool) {
    match std::fs::read_to_string(file(app)) {
        Ok(text) => (serde_json::from_str(&text).unwrap_or_default(), false),
        Err(_) => (Settings::default(), true),
    }
}

pub fn save(app: &AppHandle, s: &Settings) -> Result<(), String> {
    let path = file(app);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let text = serde_json::to_string_pretty(s).map_err(|e| e.to_string())?;
    std::fs::write(path, text).map_err(|e| e.to_string())
}

pub fn default_save_dir(app: &AppHandle) -> PathBuf {
    app.path()
        .picture_dir()
        .map(|p| p.join("Snapr"))
        .unwrap_or_else(|_| PathBuf::from("Snapr"))
}

pub fn save_dir(app: &AppHandle, s: &Settings) -> PathBuf {
    match &s.save_dir {
        Some(dir) if !dir.trim().is_empty() => PathBuf::from(dir),
        _ => default_save_dir(app),
    }
}

fn apply_autostart(app: &AppHandle, enabled: bool) {
    use tauri_plugin_autostart::ManagerExt;
    let launcher = app.autolaunch();
    let is_on = launcher.is_enabled().unwrap_or(false);
    if enabled && !is_on {
        let _ = launcher.enable();
    } else if !enabled && is_on {
        let _ = launcher.disable();
    }
}

// ---------------------------------------------------------------- Befehle

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsView {
    pub settings: Settings,
    pub effective_save_dir: String,
    pub version: String,
}

#[tauri::command]
pub fn get_settings(app: AppHandle, state: State<'_, AppState>) -> SettingsView {
    let settings = state.settings();
    SettingsView {
        effective_save_dir: save_dir(&app, &settings).to_string_lossy().into_owned(),
        version: app.package_info().version.to_string(),
        settings,
    }
}

/// Speichert und wendet an. Gibt Hotkey-Fehler zurück (z. B. "schon belegt").
#[tauri::command]
pub async fn set_settings(app: AppHandle, settings: Settings) -> Result<Vec<String>, String> {
    save(&app, &settings)?;
    let autostart = settings.autostart;
    *app.state::<AppState>().settings.lock().unwrap() = settings;
    apply_autostart(&app, autostart);
    Ok(crate::hotkeys::register_all(&app))
}

#[tauri::command]
pub async fn pick_folder(app: AppHandle) -> Option<String> {
    use tauri_plugin_dialog::DialogExt;
    app.dialog()
        .file()
        .set_title("Speicherort für Screenshots")
        .blocking_pick_folder()
        .map(|p| p.to_string())
}

#[tauri::command]
pub fn open_save_folder(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let dir = save_dir(&app, &state.settings());
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    crate::output::reveal(&dir, false);
    Ok(())
}
