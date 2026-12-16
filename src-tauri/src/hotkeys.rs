//! Globale Tastenkürzel: drei feste Aufnahmearten plus beliebig viele Workflows.

use std::collections::HashMap;

use tauri::plugin::TauriPlugin;
use tauri::{AppHandle, Manager, Wry};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

use crate::overlay::{self, Mode, Trigger};
use crate::state::AppState;

pub fn plugin() -> TauriPlugin<Wry> {
    tauri_plugin_global_shortcut::Builder::new()
        .with_handler(|app, shortcut, event| {
            if event.state() != ShortcutState::Pressed {
                return;
            }
            let trigger = app
                .state::<AppState>()
                .hotkeys
                .lock()
                .unwrap()
                .get(&shortcut.id())
                .cloned();
            if let Some(trigger) = trigger {
                overlay::spawn(app, trigger, 0);
            }
        })
        .build()
}

/// Alle Kürzel neu registrieren. Gibt lesbare Fehler zurück (z. B. "schon belegt").
pub fn register_all(app: &AppHandle) -> Vec<String> {
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();
    let s = app.state::<AppState>().settings();

    let mut wanted: Vec<(String, String, Trigger)> = vec![
        (
            s.hotkey_region.clone(),
            "Bereich".into(),
            Mode::Region.into(),
        ),
        (
            s.hotkey_fullscreen.clone(),
            "Ganzer Bildschirm".into(),
            Mode::Fullscreen.into(),
        ),
        (
            s.hotkey_last_region.clone(),
            "Letzter Bereich".into(),
            Mode::LastRegion.into(),
        ),
        (
            s.hotkey_window.clone(),
            "Aktives Fenster".into(),
            Mode::Window.into(),
        ),
    ];
    for wf in s.workflows.iter().filter(|w| w.enabled) {
        wanted.push((
            wf.hotkey.clone(),
            format!("Workflow „{}“", wf.name),
            Trigger {
                mode: Mode::parse(&wf.mode),
                workflow: Some(wf.clone()),
            },
        ));
    }

    let mut map = HashMap::new();
    let mut errors = Vec::new();
    for (accel, name, trigger) in wanted {
        let accel = accel.trim();
        if accel.is_empty() {
            continue;
        }
        match accel.parse::<Shortcut>() {
            Ok(shortcut) => {
                let id = shortcut.id();
                if map.contains_key(&id) {
                    errors.push(format!("{name}: {accel} ist doppelt vergeben"));
                    continue;
                }
                match gs.register(shortcut) {
                    Ok(()) => {
                        map.insert(id, trigger);
                    }
                    Err(_) => errors.push(format!(
                        "{name}: {accel} ist bereits von einer anderen App belegt"
                    )),
                }
            }
            Err(_) => errors.push(format!("{name}: \"{accel}\" ist kein gültiges Kürzel")),
        }
    }
    *app.state::<AppState>().hotkeys.lock().unwrap() = map;
    errors
}
