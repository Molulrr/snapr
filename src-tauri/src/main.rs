// Kein Konsolenfenster im Release-Build
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod capture;
mod editor;
mod history;
mod hotkeys;
mod ocr;
mod output;
mod overlay;
mod pins;
mod screenclip;
mod scroll;
mod settings;
mod state;
mod tray;
mod win32;

use tauri::{AppHandle, Manager, RunEvent, WebviewWindow};

use crate::overlay::Mode;
use crate::state::AppState;

/// Startparameter auswerten (erster Start oder zweiter Aufruf über Single-Instance).
/// Gibt `true` zurück, wenn eine Aufnahme ausgelöst wurde.
fn handle_args(app: &AppHandle, args: &[String], first_start: bool) -> bool {
    if screenclip::is_screenclip_launch(args) {
        overlay::spawn(app, Mode::Region, if first_start { 150 } else { 0 });
        return true;
    }
    if args.iter().any(|a| a == "--history") {
        history::open_window(app);
        return false;
    }
    let wants_settings = args.iter().any(|a| a == "--settings");
    // Zweiter manueller Start (z. B. Doppelklick auf die .exe) -> Einstellungen zeigen
    if wants_settings || (!first_start && !args.iter().any(|a| a == "--autostart")) {
        tray::open_settings(app);
    }
    false
}

/// Wird von Einstellungen, Editor und Verlauf aufgerufen, sobald es gezeichnet ist (kein weißes Aufblitzen).
#[tauri::command]
fn window_ready(window: WebviewWindow) {
    let _ = window.show();
    let _ = window.set_focus();
}

/// Öffnet eine Seite der Windows-Einstellungen (nur `ms-settings:`-Adressen).
#[tauri::command]
fn open_windows_settings(page: String) -> Result<(), String> {
    if !page.starts_with("ms-settings:") || page.contains(['"', ' ', '&']) {
        return Err("Ungültige Einstellungsseite".into());
    }
    std::process::Command::new("explorer")
        .arg(page)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

fn main() {
    tauri::Builder::default()
        // muss als erstes Plugin registriert werden
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            handle_args(app, &argv, false);
        }))
        .plugin(hotkeys::plugin())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--autostart"]),
        ))
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let handle = app.handle().clone();
            let (settings, first_run) = settings::load(&handle);
            let history = history::load(&handle);
            app.manage(AppState::new(settings, history));

            tray::build(&handle)?;
            win32::hook::install(&handle);
            win32::hook::set_enabled(handle.state::<AppState>().settings().intercept_win_shift_s);
            let errors = hotkeys::register_all(&handle);
            for e in &errors {
                eprintln!("[snapr] {e}");
            }
            overlay::prewarm(&handle);
            output::prewarm_quick(&handle);

            let args: Vec<String> = std::env::args().collect();
            let captured = handle_args(&handle, &args, true);
            if first_run && !captured {
                let _ = settings::save(&handle, &handle.state::<AppState>().settings());
                tray::open_settings(&handle);
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            window_ready,
            open_windows_settings,
            overlay::overlay_pending,
            overlay::get_frame,
            overlay::get_windows,
            overlay::overlay_ready,
            overlay::overlay_cancel,
            overlay::overlay_finish,
            overlay::ocr_region,
            output::get_last_image,
            output::copy_last,
            output::save_last,
            output::pin_last,
            output::edit_last,
            output::reveal_last,
            output::quick_hide,
            output::copy_text,
            pins::pin_image,
            pins::pin_ready,
            pins::pin_close,
            pins::pin_copy,
            pins::pin_save,
            pins::pin_resize,
            pins::pin_edit,
            editor::editor_image,
            editor::editor_ocr,
            editor::editor_export,
            history::history_list,
            history::history_thumb,
            history::history_favorite,
            history::history_delete,
            history::history_clear,
            history::history_copy,
            history::history_copy_text,
            history::history_edit,
            history::history_pin,
            history::history_reveal,
            history::open_history,
            settings::get_settings,
            settings::set_settings,
            settings::pick_folder,
            settings::open_save_folder,
            screenclip::screenclip_status,
            screenclip::screenclip_enable,
            screenclip::screenclip_disable,
        ])
        .build(tauri::generate_context!())
        .expect("Snapr konnte nicht gestartet werden")
        .run(|_app, event| {
            // Tray-App: nicht beenden, wenn das letzte Fenster geschlossen wird
            if let RunEvent::ExitRequested { api, code, .. } = event {
                if code.is_none() {
                    api.prevent_exit();
                }
            }
        });
}
