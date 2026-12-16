//! Pins: Screenshots als schwebende Fenster über allen anderen.

use std::sync::atomic::Ordering;

use tauri::ipc::Response;
use tauri::{
    AppHandle, LogicalSize, Manager, PhysicalPosition, State, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder,
};

use crate::output;
use crate::state::{pack_image, AppState, Shot};

pub fn open(app: &AppHandle, shot: Shot) -> Result<(), String> {
    let state = app.state::<AppState>();
    let n = state.next_window.fetch_add(1, Ordering::SeqCst);
    let label = format!("pin-{n}");
    let scale = if shot.scale > 0.0 { shot.scale } else { 1.0 };
    let (w, h) = (shot.width as f64 / scale, shot.height as f64 / scale);
    let (x, y) = (shot.screen_x, shot.screen_y);
    state.pins.lock().unwrap().insert(label.clone(), shot);

    let win = WebviewWindowBuilder::new(app, &label, WebviewUrl::App("pin.html".into()))
        .title("Snapr Pin")
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .resizable(false)
        .skip_taskbar(true)
        .always_on_top(true)
        .visible(false)
        .inner_size(w.max(16.0), h.max(16.0))
        .build()
        .map_err(|e| e.to_string())?;
    // An die Originalstelle setzen – der Pin liegt exakt über dem Ausschnitt.
    let _ = win.set_position(PhysicalPosition::new(x, y));
    Ok(())
}

fn pin(state: &State<'_, AppState>, window: &WebviewWindow) -> Result<Shot, String> {
    state
        .pins
        .lock()
        .unwrap()
        .get(window.label())
        .cloned()
        .ok_or_else(|| "Pin nicht gefunden".to_string())
}

// ---------------------------------------------------------------- Befehle

#[tauri::command]
pub fn pin_image(window: WebviewWindow, state: State<'_, AppState>) -> Result<Response, String> {
    let guard = state.pins.lock().unwrap();
    let shot = guard.get(window.label()).ok_or("Pin nicht gefunden")?;
    Ok(Response::new(pack_image(
        shot.width,
        shot.height,
        &shot.rgba,
    )))
}

#[tauri::command]
pub fn pin_ready(window: WebviewWindow) {
    let _ = window.show();
    let _ = window.set_focus();
}

#[tauri::command]
pub fn pin_close(window: WebviewWindow, state: State<'_, AppState>) {
    state.pins.lock().unwrap().remove(window.label());
    let _ = window.destroy();
}

#[tauri::command]
pub fn pin_copy(window: WebviewWindow, state: State<'_, AppState>) -> Result<(), String> {
    output::copy_image(&pin(&state, &window)?)
}

#[tauri::command]
pub async fn pin_save(app: AppHandle, window: WebviewWindow) -> Result<String, String> {
    let shot = pin(&app.state::<AppState>(), &window)?;
    output::save_file(&app, &shot).map(|p| p.to_string_lossy().into_owned())
}

/// Größe in logischen Pixeln (Zoom per Mausrad).
#[tauri::command]
pub async fn pin_edit(app: AppHandle, window: WebviewWindow) -> Result<(), String> {
    let shot = pin(&app.state::<AppState>(), &window)?;
    crate::editor::open(&app, shot)
}

#[tauri::command]
pub fn pin_resize(window: WebviewWindow, width: f64, height: f64) {
    let _ = window.set_size(LogicalSize::new(width.max(16.0), height.max(16.0)));
}
