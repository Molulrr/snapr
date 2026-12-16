//! Capture-Overlay: ein vorgeladenes, randloses Fenster pro Monitor.
//!
//! Ablauf: Hotkey -> Monitore einfrieren -> Fenster positionieren -> Event an die
//! Web-UI -> UI holt den Frame, zeichnet ihn und meldet `overlay_ready` -> erst dann
//! wird das Fenster sichtbar (kein Aufblitzen).

use std::sync::atomic::Ordering;
use std::time::Duration;

use serde::Serialize;
use tauri::ipc::{InvokeBody, Request, Response};
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, State, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder,
};

use crate::capture;
use crate::ocr;
use crate::output::{self, Delivery};
use crate::settings::Workflow;
use crate::state::{pack_image, AppState, Region, Shot, WinRect};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Region,
    Fullscreen,
    LastRegion,
    /// Aktives Fenster sofort, ohne Overlay
    Window,
}

impl Mode {
    pub fn parse(s: &str) -> Mode {
        match s {
            "fullscreen" => Mode::Fullscreen,
            "last" => Mode::LastRegion,
            "window" => Mode::Window,
            _ => Mode::Region,
        }
    }
}

/// Was eine Aufnahme auslöst: Modus + optional ein Workflow.
#[derive(Clone)]
pub struct Trigger {
    pub mode: Mode,
    pub workflow: Option<Workflow>,
}

impl From<Mode> for Trigger {
    fn from(mode: Mode) -> Self {
        Trigger {
            mode,
            workflow: None,
        }
    }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenPayload {
    pub session: u64,
    pub index: usize,
    pub width: u32,
    pub height: u32,
    pub scale: f64,
    pub detect_windows: bool,
    pub show_magnifier: bool,
    pub theme: String,
    pub accent: String,
    /// Name des Workflows, falls einer aktiv ist (wird im Overlay angezeigt)
    pub workflow: Option<String>,
    /// Mauszeiger beim Auslösen (Monitor-Koordinaten), damit das Fenster darunter
    /// sofort markiert ist
    pub cursor: Option<(i32, i32)>,
    /// Speichert Enter zusätzlich? (für die Beschriftung des Knopfs)
    pub auto_save: bool,
}

/// Aktionen, die das Overlay schicken kann.
const ACT_SAVE: u32 = 1;
const ACT_PIN: u32 = 2;
const ACT_SCROLL: u32 = 3;
const ACT_OCR: u32 = 4;
const ACT_EDIT: u32 = 5;

fn label(i: usize) -> String {
    format!("overlay-{i}")
}

fn index_of(window: &WebviewWindow) -> Option<usize> {
    window.label().strip_prefix("overlay-")?.parse().ok()
}

fn ensure_window(app: &AppHandle, i: usize) -> tauri::Result<WebviewWindow> {
    if let Some(w) = app.get_webview_window(&label(i)) {
        return Ok(w);
    }
    WebviewWindowBuilder::new(app, label(i), WebviewUrl::App("overlay.html".into()))
        .title("Snapr Overlay")
        .decorations(false)
        .resizable(false)
        .skip_taskbar(true)
        .always_on_top(true)
        .shadow(false)
        .focused(false)
        .visible(false)
        .inner_size(320.0, 240.0)
        .build()
}

/// Overlay-Fenster beim Start unsichtbar vorbereiten -> Hotkey reagiert sofort.
pub fn prewarm(app: &AppHandle) {
    let count = app
        .available_monitors()
        .map(|m| m.len())
        .unwrap_or(1)
        .max(1);
    for i in 0..count {
        let _ = ensure_window(app, i);
    }
}

/// Aufnahme in einem eigenen Thread starten (optional mit Verzögerung,
/// z. B. Selbstauslöser oder damit sich das Tray-Menü erst schließen kann).
pub fn spawn(app: &AppHandle, trigger: impl Into<Trigger>, delay_ms: u64) {
    let app = app.clone();
    let trigger = trigger.into();
    std::thread::spawn(move || {
        if delay_ms > 0 {
            std::thread::sleep(Duration::from_millis(delay_ms));
        }
        if let Err(e) = start(&app, trigger) {
            eprintln!("[snapr] Aufnahme fehlgeschlagen: {e}");
        }
    });
}

fn delivery_for(workflow: &Option<Workflow>) -> Delivery {
    match workflow {
        Some(wf) => Delivery::Workflow(wf.clone()),
        None => Delivery::Default,
    }
}

fn start(app: &AppHandle, trigger: Trigger) -> Result<(), String> {
    let state = app.state::<AppState>();
    if state.session.lock().unwrap().active || state.scrolling.load(Ordering::SeqCst) {
        return Ok(());
    }
    output::hide_quick(app);

    let frames = capture::grab_monitors()?;
    let settings = state.settings();

    // Sofort-Modi ohne Overlay
    match trigger.mode {
        Mode::Window => {
            let target = crate::win32::foreground().and_then(|win| {
                let (cx, cy) = (
                    win.rect.x + win.rect.w as i32 / 2,
                    win.rect.y + win.rect.h as i32 / 2,
                );
                let i = capture::frame_at(&frames, cx, cy)?;
                Some((i, win.rect))
            });
            if let Some((i, r)) = target {
                let f = &frames[i];
                if let Some((w, h, rgba)) = capture::crop(f, r.x - f.x, r.y - f.y, r.w, r.h) {
                    let (sx, sy) = (r.x.max(f.x), r.y.max(f.y));
                    let shot = Shot::new(w, h, rgba, f.scale, sx, sy);
                    output::deliver(app, shot, delivery_for(&trigger.workflow));
                    return Ok(());
                }
            }
            // Kein Fenster aktiv -> normale Auswahl
        }
        Mode::Fullscreen => {
            let i = app
                .cursor_position()
                .ok()
                .and_then(|c| capture::frame_at(&frames, c.x as i32, c.y as i32))
                .unwrap_or(0);
            let f = &frames[i];
            let shot = Shot::new(f.width, f.height, f.rgba.clone(), f.scale, f.x, f.y);
            output::deliver(app, shot, delivery_for(&trigger.workflow));
            return Ok(());
        }
        Mode::LastRegion => {
            let last = *state.last_region.lock().unwrap();
            if let Some(r) = last {
                if let Some(i) = capture::frame_at(&frames, r.screen_x, r.screen_y) {
                    let f = &frames[i];
                    let (lx, ly) = (r.screen_x - f.x, r.screen_y - f.y);
                    if let Some((w, h, rgba)) = capture::crop(f, lx, ly, r.width, r.height) {
                        let shot = Shot::new(w, h, rgba, f.scale, r.screen_x, r.screen_y);
                        output::deliver(app, shot, delivery_for(&trigger.workflow));
                        return Ok(());
                    }
                }
            }
            // Noch kein Bereich bekannt -> normale Auswahl
        }
        Mode::Region => {}
    }

    let all_windows = if settings.detect_windows {
        capture::grab_windows()
    } else {
        Vec::new()
    };
    let session = state.next_session.fetch_add(1, Ordering::SeqCst) + 1;
    let windows: Vec<Vec<WinRect>> = frames
        .iter()
        .map(|f| capture::windows_on(f, &all_windows))
        .collect();
    let workflow_name = trigger.workflow.as_ref().map(|w| w.name.clone());
    let cursor = app.cursor_position().ok();
    let payloads: Vec<OpenPayload> = frames
        .iter()
        .enumerate()
        .map(|(index, f)| OpenPayload {
            session,
            index,
            width: f.width,
            height: f.height,
            scale: f.scale,
            detect_windows: settings.detect_windows,
            show_magnifier: settings.show_magnifier,
            theme: settings.theme.clone(),
            accent: settings.accent.clone(),
            workflow: workflow_name.clone(),
            cursor: cursor
                .map(|c| (c.x as i32 - f.x, c.y as i32 - f.y))
                .filter(|&(x, y)| x >= 0 && y >= 0 && x < f.width as i32 && y < f.height as i32),
            auto_save: settings.auto_save,
        })
        .collect();
    let geometry: Vec<(i32, i32, u32, u32)> = frames
        .iter()
        .map(|f| (f.x, f.y, f.width, f.height))
        .collect();

    {
        let mut s = state.session.lock().unwrap();
        s.id = session;
        s.active = true;
        s.frames = frames;
        s.windows = windows;
        s.payloads = payloads.clone();
        s.workflow = trigger.workflow;
    }

    for (p, (x, y, w, h)) in payloads.into_iter().zip(geometry) {
        let win = ensure_window(app, p.index).map_err(|e| e.to_string())?;
        // Erst Position (richtiger Monitor = richtige DPI), dann Größe.
        let _ = win.set_position(PhysicalPosition::new(x, y));
        let _ = win.set_size(PhysicalSize::new(w, h));
        let _ = win.set_position(PhysicalPosition::new(x, y));
        let _ = app.emit_to(label(p.index).as_str(), "overlay:open", p);
    }
    Ok(())
}

/// Overlay schließen und Speicher freigeben.
pub fn close_session(app: &AppHandle) {
    let state = app.state::<AppState>();
    {
        let mut s = state.session.lock().unwrap();
        s.active = false;
        s.frames = Vec::new();
        s.windows = Vec::new();
        s.payloads = Vec::new();
        s.workflow = None;
    }
    for (label, win) in app.webview_windows() {
        if label.starts_with("overlay-") {
            let _ = win.hide();
        }
    }
    let _ = app.emit("overlay:reset", ());
}

// ---------------------------------------------------------------- Befehle

/// Falls die Seite erst nach dem Event geladen wurde: offene Aufnahme abholen.
#[tauri::command]
pub fn overlay_pending(window: WebviewWindow, state: State<'_, AppState>) -> Option<OpenPayload> {
    let i = index_of(&window)?;
    let s = state.session.lock().unwrap();
    if !s.active {
        return None;
    }
    s.payloads.get(i).cloned()
}

#[tauri::command]
pub fn get_frame(index: usize, state: State<'_, AppState>) -> Result<Response, String> {
    let s = state.session.lock().unwrap();
    let f = s.frames.get(index).ok_or("Kein Bild für diesen Monitor")?;
    Ok(Response::new(pack_image(f.width, f.height, &f.rgba)))
}

#[tauri::command]
pub fn get_windows(index: usize, state: State<'_, AppState>) -> Vec<WinRect> {
    let s = state.session.lock().unwrap();
    s.windows.get(index).cloned().unwrap_or_default()
}

/// Frame ist gezeichnet -> Fenster zeigen; das Fenster unter dem Mauszeiger bekommt den Fokus.
#[tauri::command]
pub fn overlay_ready(app: AppHandle, window: WebviewWindow, session: u64) {
    let state = app.state::<AppState>();
    let focus = {
        let s = state.session.lock().unwrap();
        if !s.active || s.id != session {
            return;
        }
        let i = index_of(&window);
        let under_cursor = app
            .cursor_position()
            .ok()
            .and_then(|c| capture::frame_at(&s.frames, c.x as i32, c.y as i32));
        i.is_some() && (i == under_cursor || (under_cursor.is_none() && i == Some(0)))
    };
    let _ = window.show();
    if focus {
        let _ = window.set_focus();
    }
}

#[tauri::command]
pub fn overlay_cancel(app: AppHandle) {
    close_session(&app);
}

/// Text im gewählten Bereich erkennen (für "Sensible Daten schwärzen").
/// Koordinaten in Monitor-Pixeln, Ergebnis ebenso.
#[tauri::command]
pub async fn ocr_region(
    app: AppHandle,
    index: usize,
    x: i32,
    y: i32,
    w: u32,
    h: u32,
) -> Result<Vec<ocr::Word>, String> {
    let (cw, ch, rgba) = {
        let state = app.state::<AppState>();
        let s = state.session.lock().unwrap();
        let f = s.frames.get(index).ok_or("Monitor unbekannt")?;
        capture::crop(f, x, y, w, h).ok_or("Leerer Bereich")?
    };
    let result = ocr::recognize(cw, ch, &rgba)?;
    Ok(result
        .words
        .into_iter()
        .map(|mut word| {
            word.x += x as f32;
            word.y += y as f32;
            word
        })
        .collect())
}

/// Fertiger Ausschnitt aus der UI. Binärformat (Little Endian):
/// [aktion u32][monitor u32][x i32][y i32][breite u32][höhe u32][rgba ...]
/// Aktion: 0 = kopieren/Workflow, 1 = speichern, 2 = anpinnen, 3 = Scroll-Aufnahme
/// (ohne Pixel), 4 = Text erkennen, 5 = im Editor öffnen
#[tauri::command]
pub async fn overlay_finish(app: AppHandle, request: Request<'_>) -> Result<(), String> {
    let InvokeBody::Raw(body) = request.body() else {
        return Err("Binärdaten erwartet".into());
    };
    if body.len() < 24 {
        return Err("Ungültige Daten".into());
    }
    let word = |o: usize| u32::from_le_bytes([body[o], body[o + 1], body[o + 2], body[o + 3]]);
    let action = word(0);
    let index = word(4) as usize;
    let rx = word(8) as i32;
    let ry = word(12) as i32;
    let (w, h) = (word(16), word(20));
    let pixels_ok = body.len() == 24 + w as usize * h as usize * 4;
    if w == 0 || h == 0 || !(pixels_ok || action == ACT_SCROLL) {
        return Err("Bildgröße passt nicht".into());
    }

    let state = app.state::<AppState>();
    let (origin_x, origin_y, scale, workflow) = {
        let s = state.session.lock().unwrap();
        let f = s.frames.get(index).ok_or("Monitor unbekannt")?;
        (f.x, f.y, f.scale, s.workflow.clone())
    };
    close_session(&app);

    let (screen_x, screen_y) = (origin_x + rx, origin_y + ry);
    *state.last_region.lock().unwrap() = Some(Region {
        screen_x,
        screen_y,
        width: w,
        height: h,
    });

    if action == ACT_SCROLL {
        crate::scroll::spawn(&app, screen_x, screen_y, w, h, scale, workflow);
        return Ok(());
    }

    let shot = Shot::new(w, h, body[24..].to_vec(), scale, screen_x, screen_y);
    let delivery = match action {
        ACT_SAVE => Delivery::Save,
        ACT_PIN => Delivery::Pin,
        ACT_OCR => Delivery::Ocr,
        ACT_EDIT => Delivery::Edit,
        _ => delivery_for(&workflow).or_copy(),
    };
    output::deliver(&app, shot, delivery);
    Ok(())
}
