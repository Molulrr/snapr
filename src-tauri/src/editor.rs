//! Editor-Fenster: Screenshot nachträglich bearbeiten (Zeichnen, Zuschneiden,
//! Schwärzen, Rahmen & Hintergrund) und exportieren.

use std::sync::atomic::Ordering;

use tauri::ipc::{InvokeBody, Request, Response};
use tauri::{
    AppHandle, Manager, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent,
};

use crate::ocr;
use crate::output;
use crate::state::{pack_image, AppState, Shot};

pub fn open(app: &AppHandle, shot: Shot) -> Result<(), String> {
    let state = app.state::<AppState>();
    let n = state.next_window.fetch_add(1, Ordering::SeqCst);
    let label = format!("editor-{n}");

    // Fenstergröße: Bild + Werkzeugleiste, begrenzt auf 85 % des Monitors
    let (mut w, mut h) = (1100.0_f64, 760.0_f64);
    if let Ok(Some(m)) = app.primary_monitor() {
        let sf = m.scale_factor();
        let (mw, mh) = (m.size().width as f64 / sf, m.size().height as f64 / sf);
        let (iw, ih) = (
            shot.width as f64 / shot.scale.max(1.0),
            shot.height as f64 / shot.scale.max(1.0),
        );
        w = (iw + 140.0).clamp(900.0, mw * 0.85);
        h = (ih + 190.0).clamp(620.0, mh * 0.85);
    }
    state.editors.lock().unwrap().insert(label.clone(), shot);

    let win = WebviewWindowBuilder::new(app, &label, WebviewUrl::App("editor.html".into()))
        .title("Snapr – Editor")
        .inner_size(w, h)
        .min_inner_size(760.0, 520.0)
        .center()
        .visible(false)
        .build()
        .map_err(|e| e.to_string())?;

    // Bild freigeben, wenn das Fenster zu ist
    let handle = app.clone();
    win.on_window_event(move |event| {
        if let WindowEvent::Destroyed = event {
            handle
                .state::<AppState>()
                .editors
                .lock()
                .unwrap()
                .remove(&label);
        }
    });
    Ok(())
}

fn shot_of(state: &State<'_, AppState>, window: &WebviewWindow) -> Result<Shot, String> {
    state
        .editors
        .lock()
        .unwrap()
        .get(window.label())
        .cloned()
        .ok_or_else(|| "Editor-Bild nicht gefunden".to_string())
}

// ---------------------------------------------------------------- Befehle

#[tauri::command]
pub fn editor_image(window: WebviewWindow, state: State<'_, AppState>) -> Result<Response, String> {
    let guard = state.editors.lock().unwrap();
    let shot = guard
        .get(window.label())
        .ok_or("Editor-Bild nicht gefunden")?;
    Ok(Response::new(pack_image(
        shot.width,
        shot.height,
        &shot.rgba,
    )))
}

/// Text im Originalbild erkennen (für "Sensible Daten schwärzen").
#[tauri::command]
pub async fn editor_ocr(app: AppHandle, window: WebviewWindow) -> Result<Vec<ocr::Word>, String> {
    let shot = shot_of(&app.state::<AppState>(), &window)?;
    Ok(ocr::recognize(shot.width, shot.height, &shot.rgba)?.words)
}

/// Fertiges Bild aus dem Editor. Binärformat (Little Endian):
/// [aktion u32][breite u32][höhe u32][rgba ...]
/// Aktion: 0 = kopieren, 1 = speichern, 2 = speichern unter, 3 = anpinnen, 4 = Text kopieren
/// Antwort: Pfad, Text oder leer.
#[tauri::command]
pub async fn editor_export(
    app: AppHandle,
    window: WebviewWindow,
    request: Request<'_>,
) -> Result<String, String> {
    let InvokeBody::Raw(body) = request.body() else {
        return Err("Binärdaten erwartet".into());
    };
    if body.len() < 12 {
        return Err("Ungültige Daten".into());
    }
    let word = |o: usize| u32::from_le_bytes([body[o], body[o + 1], body[o + 2], body[o + 3]]);
    let (action, w, h) = (word(0), word(4), word(8));
    if w == 0 || h == 0 || body.len() != 12 + w as usize * h as usize * 4 {
        return Err("Bildgröße passt nicht".into());
    }
    let base = shot_of(&app.state::<AppState>(), &window)?;
    let mut shot = Shot::new(
        w,
        h,
        body[12..].to_vec(),
        base.scale,
        base.screen_x,
        base.screen_y,
    );

    match action {
        0 => {
            output::copy_image(&shot)?;
            Ok(String::new())
        }
        1 => {
            let path = output::save_file(&app, &shot)?;
            Ok(path.to_string_lossy().into_owned())
        }
        2 => Ok(output::save_as(&app, &shot)?
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default()),
        3 => {
            shot.history_id = None;
            crate::pins::open(&app, shot)?;
            Ok(String::new())
        }
        4 => {
            let text = ocr::recognize(w, h, &shot.rgba)?.text;
            if text.trim().is_empty() {
                return Err("Kein Text gefunden".into());
            }
            output::set_clipboard_text(text.clone())?;
            Ok(text)
        }
        _ => Err("Unbekannte Aktion".into()),
    }
}
