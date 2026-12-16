//! Was mit einem fertigen Screenshot passiert: Zwischenablage, Datei (PNG/JPG/WebP),
//! Texterkennung, Editor, Pins, Verlauf und die Quick-Access-Karte.

use std::borrow::Cow;
use std::path::{Path, PathBuf};

use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::codecs::webp::WebPEncoder;
use image::{ExtendedColorType, ImageEncoder};
use serde::Serialize;
use tauri::ipc::Response;
use tauri::{
    AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, State, WebviewUrl,
    WebviewWindowBuilder,
};

use crate::settings::{self, Workflow};
use crate::state::{pack_image, AppState, Shot};

pub enum Delivery {
    /// Kopieren (+ speichern, falls Auto-Speichern an ist)
    Copy,
    /// Speichern (+ kopieren, falls eingestellt)
    Save,
    /// Als schwebendes Fenster anheften
    Pin,
    /// Im Editor öffnen
    Edit,
    /// Text erkennen und als Text kopieren
    Ocr,
    /// Hotkey ohne Overlay: verhält sich nach den Einstellungen
    Default,
    /// Eigener Ablauf aus den Einstellungen
    Workflow(Workflow),
}

impl Delivery {
    /// Enter im Overlay: ohne Workflow heißt das "kopieren".
    pub fn or_copy(self) -> Delivery {
        match self {
            Delivery::Default => Delivery::Copy,
            other => other,
        }
    }
}

const QUICK_W: f64 = 360.0;
const QUICK_H: f64 = 260.0;

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct QuickInfo {
    width: u32,
    height: u32,
    copied: bool,
    path: Option<String>,
    note: Option<String>,
    seconds: u32,
    theme: String,
    accent: String,
}

pub fn deliver(app: &AppHandle, mut shot: Shot, how: Delivery) {
    let state = app.state::<AppState>();
    let s = state.settings();

    // Was soll passieren?
    let (mut copy, mut save, mut pin, mut edit, mut ocr) = (false, false, false, false, false);
    match &how {
        Delivery::Copy => {
            copy = true;
            save = s.auto_save;
        }
        Delivery::Save => {
            save = true;
            copy = s.copy_to_clipboard;
        }
        Delivery::Pin => pin = true,
        Delivery::Edit => edit = true,
        Delivery::Ocr => ocr = true,
        Delivery::Default => {
            copy = s.copy_to_clipboard || !s.auto_save;
            save = s.auto_save;
        }
        Delivery::Workflow(wf) => {
            copy = wf.copy;
            save = wf.save;
            pin = wf.pin;
            edit = wf.edit;
            ocr = wf.ocr;
        }
    }
    // "Immer speichern" und "immer kopieren" gelten für jede Aufnahme.
    // Bei Texterkennung landet der Text in der Zwischenablage, nicht das Bild.
    save |= s.auto_save;
    copy |= s.copy_to_clipboard && !ocr;

    let mut copied = copy && copy_image(&shot).is_ok();
    let mut note = None;
    let mut text = None;
    if ocr {
        match crate::ocr::recognize(shot.width, shot.height, &shot.rgba) {
            Ok(out) if !out.text.trim().is_empty() => {
                let chars = out.text.chars().count();
                if set_clipboard_text(out.text.clone()).is_ok() {
                    note = Some(format!("Text kopiert · {chars} Zeichen"));
                    copied = false; // die Zwischenablage enthält jetzt Text, nicht das Bild
                }
                text = Some(out.text);
            }
            Ok(_) => note = Some("Kein Text gefunden".into()),
            Err(e) => note = Some(e),
        }
    }
    if save {
        match save_file(app, &shot) {
            Ok(path) => shot.path = Some(path),
            Err(e) => note = Some(format!("Speichern fehlgeschlagen: {e}")),
        }
    }

    if s.history_enabled {
        shot.history_id = Some(crate::history::new_id());
        crate::history::add(app, shot.clone(), text);
    }

    if pin {
        if let Err(e) = crate::pins::open(app, shot.clone()) {
            eprintln!("[snapr] Pin fehlgeschlagen: {e}");
        }
    }
    if edit {
        if let Err(e) = crate::editor::open(app, shot.clone()) {
            eprintln!("[snapr] Editor fehlgeschlagen: {e}");
        }
    }

    let info = QuickInfo {
        width: shot.width,
        height: shot.height,
        copied,
        path: shot.path.as_ref().map(|p| p.to_string_lossy().into_owned()),
        note,
        seconds: s.quick_card_seconds.clamp(2, 30),
        theme: s.theme.clone(),
        accent: s.accent.clone(),
    };
    let (sx, sy) = (shot.screen_x, shot.screen_y);
    *state.last.lock().unwrap() = Some(shot);
    if s.show_quick_card && !pin && !edit {
        show_quick(app, info, sx, sy);
    }
}

// ---------------------------------------------------------------- Zwischenablage & Dateien

pub fn copy_image(shot: &Shot) -> Result<(), String> {
    let mut clipboard = arboard::Clipboard::new().map_err(|e| e.to_string())?;
    clipboard
        .set_image(arboard::ImageData {
            width: shot.width as usize,
            height: shot.height as usize,
            bytes: Cow::Borrowed(&shot.rgba),
        })
        .map_err(|e| e.to_string())
}

pub fn set_clipboard_text(text: String) -> Result<(), String> {
    arboard::Clipboard::new()
        .and_then(|mut c| c.set_text(text))
        .map_err(|e| e.to_string())
}

/// Bild kodieren. `format`: "png" | "jpg" | "webp" (WebP verlustfrei).
pub fn encode(shot: &Shot, format: &str, jpeg_quality: u8) -> Result<Vec<u8>, String> {
    let mut buf = Vec::new();
    let (w, h) = (shot.width, shot.height);
    match format {
        "jpg" | "jpeg" => {
            // JPEG kennt keine Transparenz: auf Weiß setzen
            let mut rgb = Vec::with_capacity((w * h * 3) as usize);
            for px in shot.rgba.chunks_exact(4) {
                let a = px[3] as u16;
                for c in &px[..3] {
                    rgb.push(((*c as u16 * a + 255 * (255 - a)) / 255) as u8);
                }
            }
            JpegEncoder::new_with_quality(&mut buf, jpeg_quality.clamp(40, 100))
                .write_image(&rgb, w, h, ExtendedColorType::Rgb8)
                .map_err(|e| e.to_string())?;
        }
        "webp" => {
            WebPEncoder::new_lossless(&mut buf)
                .write_image(&shot.rgba, w, h, ExtendedColorType::Rgba8)
                .map_err(|e| e.to_string())?;
        }
        _ => {
            PngEncoder::new_with_quality(&mut buf, CompressionType::Fast, FilterType::Adaptive)
                .write_image(&shot.rgba, w, h, ExtendedColorType::Rgba8)
                .map_err(|e| e.to_string())?;
        }
    }
    Ok(buf)
}

fn ext_for(format: &str) -> &'static str {
    match format {
        "jpg" | "jpeg" => "jpg",
        "webp" => "webp",
        _ => "png",
    }
}

/// In den Speicherordner, im eingestellten Format.
pub fn save_file(app: &AppHandle, shot: &Shot) -> Result<PathBuf, String> {
    let s = app.state::<AppState>().settings();
    let dir = settings::save_dir(app, &s);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let ext = ext_for(&s.format);
    let stamp = chrono::Local::now()
        .format("Snapr_%Y-%m-%d_%H-%M-%S")
        .to_string();
    let mut path = dir.join(format!("{stamp}.{ext}"));
    let mut n = 2;
    while path.exists() {
        path = dir.join(format!("{stamp}_{n}.{ext}"));
        n += 1;
    }
    std::fs::write(&path, encode(shot, ext, s.jpeg_quality)?).map_err(|e| e.to_string())?;
    if let Some(id) = &shot.history_id {
        crate::history::set_path(app, id, &path);
    }
    Ok(path)
}

/// "Speichern unter …" mit Dateidialog. Das Format ergibt sich aus der Endung.
pub fn save_as(app: &AppHandle, shot: &Shot) -> Result<Option<PathBuf>, String> {
    use tauri_plugin_dialog::DialogExt;
    let s = app.state::<AppState>().settings();
    let name = chrono::Local::now()
        .format(&format!("Snapr_%Y-%m-%d_%H-%M-%S.{}", ext_for(&s.format)))
        .to_string();
    let picked = app
        .dialog()
        .file()
        .set_title("Screenshot speichern unter")
        .set_directory(settings::save_dir(app, &s))
        .set_file_name(name)
        .add_filter("PNG", &["png"])
        .add_filter("JPEG", &["jpg", "jpeg"])
        .add_filter("WebP", &["webp"])
        .blocking_save_file();
    let Some(file) = picked else {
        return Ok(None);
    };
    let path = file.into_path().map_err(|e| e.to_string())?;
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("png")
        .to_ascii_lowercase();
    std::fs::write(&path, encode(shot, &ext, s.jpeg_quality)?).map_err(|e| e.to_string())?;
    Ok(Some(path))
}

/// Datei im Explorer markieren bzw. Ordner öffnen.
pub fn reveal(path: &Path, select: bool) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let mut cmd = std::process::Command::new("explorer");
        if select {
            cmd.raw_arg(format!("/select,\"{}\"", path.display()));
        } else {
            cmd.raw_arg(format!("\"{}\"", path.display()));
        }
        let _ = cmd.spawn();
    }
    #[cfg(not(windows))]
    {
        let _ = select;
        let _ = std::process::Command::new("xdg-open").arg(path).spawn();
    }
}

// ---------------------------------------------------------------- Quick-Access-Karte

pub fn prewarm_quick(app: &AppHandle) {
    if app.get_webview_window("quick").is_some() {
        return;
    }
    let _ = WebviewWindowBuilder::new(app, "quick", WebviewUrl::App("quick.html".into()))
        .title("Snapr Vorschau")
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .resizable(false)
        .skip_taskbar(true)
        .always_on_top(true)
        .focused(false)
        .visible(false)
        .inner_size(QUICK_W, QUICK_H)
        .build();
}

fn show_quick(app: &AppHandle, info: QuickInfo, sx: i32, sy: i32) {
    prewarm_quick(app);
    let Some(win) = app.get_webview_window("quick") else {
        return;
    };
    let monitor = app
        .monitor_from_point(sx as f64 + 1.0, sy as f64 + 1.0)
        .ok()
        .flatten()
        .or_else(|| app.primary_monitor().ok().flatten());
    if let Some(m) = monitor {
        let sf = m.scale_factor();
        let (pos, size) = (m.position(), m.size());
        // unten rechts, über der Taskleiste
        let x = pos.x + size.width as i32 - ((QUICK_W + 8.0) * sf) as i32;
        let y = pos.y + size.height as i32 - ((QUICK_H + 52.0) * sf) as i32;
        let _ = win.set_position(PhysicalPosition::new(x, y));
        let _ = win.set_size(LogicalSize::new(QUICK_W, QUICK_H));
    }
    let _ = app.emit_to("quick", "quick:show", info);
    let _ = win.show();
}

pub fn hide_quick(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("quick") {
        let _ = win.hide();
    }
}

fn last(state: &State<'_, AppState>) -> Result<Shot, String> {
    state
        .last
        .lock()
        .unwrap()
        .clone()
        .ok_or_else(|| "Noch kein Screenshot".to_string())
}

// ---------------------------------------------------------------- Befehle

#[tauri::command]
pub fn get_last_image(state: State<'_, AppState>) -> Result<Response, String> {
    let guard = state.last.lock().unwrap();
    let shot = guard.as_ref().ok_or("Noch kein Screenshot")?;
    Ok(Response::new(pack_image(
        shot.width,
        shot.height,
        &shot.rgba,
    )))
}

#[tauri::command]
pub fn copy_last(state: State<'_, AppState>) -> Result<(), String> {
    copy_image(&last(&state)?)
}

/// Speichert den letzten Screenshot (falls noch nicht geschehen) und gibt den Pfad zurück.
#[tauri::command]
pub async fn save_last(app: AppHandle) -> Result<String, String> {
    let state = app.state::<AppState>();
    let shot = last(&state)?;
    if let Some(p) = &shot.path {
        return Ok(p.to_string_lossy().into_owned());
    }
    let path = save_file(&app, &shot)?;
    if let Some(l) = state.last.lock().unwrap().as_mut() {
        l.path = Some(path.clone());
    }
    Ok(path.to_string_lossy().into_owned())
}

#[tauri::command]
pub async fn pin_last(app: AppHandle) -> Result<(), String> {
    let shot = last(&app.state::<AppState>())?;
    hide_quick(&app);
    crate::pins::open(&app, shot)
}

#[tauri::command]
pub async fn edit_last(app: AppHandle) -> Result<(), String> {
    let shot = last(&app.state::<AppState>())?;
    hide_quick(&app);
    crate::editor::open(&app, shot)
}

#[tauri::command]
pub fn reveal_last(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    match last(&state)?.path {
        Some(p) => reveal(&p, true),
        None => {
            let dir = settings::save_dir(&app, &state.settings());
            let _ = std::fs::create_dir_all(&dir);
            reveal(&dir, false);
        }
    }
    Ok(())
}

#[tauri::command]
pub fn quick_hide(app: AppHandle) {
    hide_quick(&app);
}

#[tauri::command]
pub fn copy_text(text: String) -> Result<(), String> {
    set_clipboard_text(text)
}
