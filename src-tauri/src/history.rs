//! Verlauf: jeder Screenshot wird (optional) mit Vorschaubild und erkanntem Text
//! abgelegt und ist danach durchsuchbar.
//!
//! Ablage: <AppData>/history/<id>.png, <id>.thumb.jpg und history.json

use std::path::{Path, PathBuf};

use image::codecs::jpeg::JpegEncoder;
use image::{ExtendedColorType, ImageEncoder, RgbaImage};
use serde::{Deserialize, Serialize};
use tauri::ipc::Response;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::output;
use crate::state::{AppState, Shot};

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub id: String,
    /// ISO-Zeitstempel (lokale Zeit)
    pub created: String,
    pub width: u32,
    pub height: u32,
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub favorite: bool,
}

fn dir(app: &AppHandle) -> PathBuf {
    app.path()
        .app_data_dir()
        .unwrap_or_else(|_| PathBuf::from("."))
        .join("history")
}

fn index_file(app: &AppHandle) -> PathBuf {
    dir(app).join("history.json")
}

fn image_file(app: &AppHandle, id: &str) -> PathBuf {
    dir(app).join(format!("{id}.png"))
}

fn thumb_file(app: &AppHandle, id: &str) -> PathBuf {
    dir(app).join(format!("{id}.thumb.jpg"))
}

pub fn new_id() -> String {
    chrono::Local::now().format("%Y%m%d-%H%M%S-%3f").to_string()
}

pub fn load(app: &AppHandle) -> Vec<Item> {
    std::fs::read_to_string(index_file(app))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn persist(app: &AppHandle, items: &[Item]) {
    let _ = std::fs::create_dir_all(dir(app));
    if let Ok(text) = serde_json::to_string(items) {
        let tmp = dir(app).join("history.json.tmp");
        if std::fs::write(&tmp, text).is_ok() {
            let _ = std::fs::rename(&tmp, index_file(app));
        }
    }
}

fn changed(app: &AppHandle) {
    let _ = app.emit("history:changed", ());
}

fn remove_files(app: &AppHandle, id: &str) {
    let _ = std::fs::remove_file(image_file(app, id));
    let _ = std::fs::remove_file(thumb_file(app, id));
}

/// Screenshot im Hintergrund ablegen. `text`: schon erkannter Text (spart eine OCR).
pub fn add(app: &AppHandle, shot: Shot, text: Option<String>) {
    let Some(id) = shot.history_id.clone() else {
        return;
    };
    let app = app.clone();
    std::thread::spawn(move || {
        if let Err(e) = write(&app, &id, &shot) {
            eprintln!("[snapr] Verlauf: {e}");
            return;
        }
        let item = Item {
            id: id.clone(),
            created: chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string(),
            width: shot.width,
            height: shot.height,
            path: shot.path.as_ref().map(|p| p.to_string_lossy().into_owned()),
            text: text.clone().unwrap_or_default(),
            favorite: false,
        };
        let state = app.state::<AppState>();
        let limit = state.settings().history_limit.max(10) as usize;
        {
            let mut items = state.history.lock().unwrap();
            items.insert(0, item);
            // Älteste Nicht-Favoriten entfernen
            while items.len() > limit {
                match items.iter().rposition(|i| !i.favorite) {
                    Some(pos) => {
                        let old = items.remove(pos);
                        remove_files(&app, &old.id);
                    }
                    None => break,
                }
            }
            persist(&app, &items);
        }
        changed(&app);

        // Text für die Suche erkennen
        if text.is_none() && state.settings().ocr_index {
            if let Ok(out) = crate::ocr::recognize(shot.width, shot.height, &shot.rgba) {
                let mut items = state.history.lock().unwrap();
                if let Some(it) = items.iter_mut().find(|i| i.id == id) {
                    it.text = out.text;
                }
                persist(&app, &items);
                drop(items);
                changed(&app);
            }
        }
    });
}

fn write(app: &AppHandle, id: &str, shot: &Shot) -> Result<(), String> {
    std::fs::create_dir_all(dir(app)).map_err(|e| e.to_string())?;
    std::fs::write(image_file(app, id), output::encode(shot, "png", 90)?)
        .map_err(|e| e.to_string())?;

    let img = RgbaImage::from_raw(shot.width, shot.height, shot.rgba.clone())
        .ok_or("Bilddaten ungültig")?;
    let k = (480.0 / shot.width.max(shot.height) as f32).min(1.0);
    let (tw, th) = (
        ((shot.width as f32 * k) as u32).max(1),
        ((shot.height as f32 * k) as u32).max(1),
    );
    let thumb = image::imageops::thumbnail(&img, tw, th);
    let rgb: Vec<u8> = thumb
        .pixels()
        .flat_map(|p| [p.0[0], p.0[1], p.0[2]])
        .collect();
    let mut buf = Vec::new();
    JpegEncoder::new_with_quality(&mut buf, 82)
        .write_image(&rgb, tw, th, ExtendedColorType::Rgb8)
        .map_err(|e| e.to_string())?;
    std::fs::write(thumb_file(app, id), buf).map_err(|e| e.to_string())
}

/// Pfad der gespeicherten Datei nachtragen.
pub fn set_path(app: &AppHandle, id: &str, path: &Path) {
    let state = app.state::<AppState>();
    let mut items = state.history.lock().unwrap();
    if let Some(it) = items.iter_mut().find(|i| i.id == id) {
        it.path = Some(path.to_string_lossy().into_owned());
        persist(app, &items);
    }
}

/// Vollbild aus dem Verlauf laden.
pub fn load_shot(app: &AppHandle, id: &str) -> Result<Shot, String> {
    let bytes =
        std::fs::read(image_file(app, id)).map_err(|_| "Bild nicht mehr vorhanden".to_string())?;
    let img = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)
        .map_err(|e| e.to_string())?
        .to_rgba8();
    let (w, h) = (img.width(), img.height());
    let state = app.state::<AppState>();
    let path = state
        .history
        .lock()
        .unwrap()
        .iter()
        .find(|i| i.id == id)
        .and_then(|i| i.path.clone())
        .map(PathBuf::from);

    // Mittig auf dem Hauptmonitor platzieren (für Pins)
    let (mut sx, mut sy, mut scale) = (100, 100, 1.0);
    if let Ok(Some(m)) = app.primary_monitor() {
        scale = m.scale_factor();
        sx = m.position().x + (m.size().width as i32 - w as i32).max(0) / 2;
        sy = m.position().y + (m.size().height as i32 - h as i32).max(0) / 2;
    }
    let mut shot = Shot::new(w, h, img.into_raw(), scale, sx, sy);
    shot.path = path;
    shot.history_id = Some(id.to_string());
    Ok(shot)
}

pub fn open_window(app: &AppHandle) {
    use tauri::{WebviewUrl, WebviewWindowBuilder};
    if let Some(win) = app.get_webview_window("history") {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
        return;
    }
    let _ = WebviewWindowBuilder::new(app, "history", WebviewUrl::App("history.html".into()))
        .title("Snapr – Verlauf")
        .inner_size(1040.0, 700.0)
        .min_inner_size(640.0, 420.0)
        .center()
        .visible(false)
        .build();
}

// ---------------------------------------------------------------- Befehle

/// Einträge, gefiltert nach Suchtext (Datum, Größe, erkannter Text) und Favoriten.
#[tauri::command]
pub fn history_list(state: State<'_, AppState>, query: String, favorites: bool) -> Vec<Item> {
    let q = query.trim().to_lowercase();
    let terms: Vec<&str> = q.split_whitespace().collect();
    state
        .history
        .lock()
        .unwrap()
        .iter()
        .filter(|i| !favorites || i.favorite)
        .filter(|i| {
            if terms.is_empty() {
                return true;
            }
            let hay = format!(
                "{} {} {}x{} {}",
                i.text.to_lowercase(),
                i.created,
                i.width,
                i.height,
                i.path.as_deref().unwrap_or("").to_lowercase()
            );
            terms.iter().all(|t| hay.contains(t))
        })
        .cloned()
        .collect()
}

#[tauri::command]
pub fn history_thumb(app: AppHandle, id: String) -> Result<Response, String> {
    std::fs::read(thumb_file(&app, &id))
        .map(Response::new)
        .map_err(|_| "Vorschau fehlt".to_string())
}

#[tauri::command]
pub fn history_favorite(app: AppHandle, state: State<'_, AppState>, id: String, value: bool) {
    let mut items = state.history.lock().unwrap();
    if let Some(it) = items.iter_mut().find(|i| i.id == id) {
        it.favorite = value;
        persist(&app, &items);
    }
}

#[tauri::command]
pub fn history_delete(app: AppHandle, state: State<'_, AppState>, id: String) {
    {
        let mut items = state.history.lock().unwrap();
        items.retain(|i| i.id != id);
        persist(&app, &items);
    }
    remove_files(&app, &id);
    changed(&app);
}

/// Verlauf leeren; Favoriten bleiben auf Wunsch erhalten.
#[tauri::command]
pub fn history_clear(app: AppHandle, state: State<'_, AppState>, keep_favorites: bool) {
    {
        let mut items = state.history.lock().unwrap();
        let (keep, gone): (Vec<Item>, Vec<Item>) =
            items.drain(..).partition(|i| keep_favorites && i.favorite);
        for it in &gone {
            remove_files(&app, &it.id);
        }
        *items = keep;
        persist(&app, &items);
    }
    changed(&app);
}

#[tauri::command]
pub async fn history_copy(app: AppHandle, id: String) -> Result<(), String> {
    output::copy_image(&load_shot(&app, &id)?)
}

#[tauri::command]
pub async fn history_copy_text(app: AppHandle, id: String) -> Result<usize, String> {
    let text = app
        .state::<AppState>()
        .history
        .lock()
        .unwrap()
        .iter()
        .find(|i| i.id == id)
        .map(|i| i.text.clone())
        .unwrap_or_default();
    if text.trim().is_empty() {
        return Err("Kein Text erkannt".into());
    }
    let n = text.chars().count();
    output::set_clipboard_text(text)?;
    Ok(n)
}

#[tauri::command]
pub async fn history_edit(app: AppHandle, id: String) -> Result<(), String> {
    crate::editor::open(&app, load_shot(&app, &id)?)
}

#[tauri::command]
pub async fn history_pin(app: AppHandle, id: String) -> Result<(), String> {
    crate::pins::open(&app, load_shot(&app, &id)?)
}

/// Gespeicherte Datei zeigen – oder jetzt speichern und dann zeigen.
#[tauri::command]
pub async fn history_reveal(app: AppHandle, id: String) -> Result<(), String> {
    let shot = load_shot(&app, &id)?;
    let path = match shot.path.clone().filter(|p| p.exists()) {
        Some(p) => p,
        None => output::save_file(&app, &shot)?,
    };
    output::reveal(&path, true);
    Ok(())
}

#[tauri::command]
pub fn open_history(app: AppHandle) {
    open_window(&app);
}
