//! Tray-Icon, Tray-Menü und Einstellungsfenster.

use tauri::menu::{Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

use crate::overlay::{self, Mode, Trigger};
use crate::settings::Workflow;
use crate::state::AppState;

/// Kurze Pause, damit das Tray-Menü nicht mit aufs Bild kommt.
const MENU_DELAY: u64 = 220;

fn ocr_trigger() -> Trigger {
    Trigger {
        mode: Mode::Region,
        workflow: Some(Workflow {
            id: "tray-ocr".into(),
            name: "Text erkennen".into(),
            copy: false,
            ocr: true,
            ..Workflow::default()
        }),
    }
}

pub fn build(app: &AppHandle) -> tauri::Result<()> {
    let item = |id: &str, text: &str| MenuItem::with_id(app, id, text, true, None::<&str>);

    let region = item("region", "Bereich aufnehmen")?;
    let full = item("fullscreen", "Ganzen Bildschirm aufnehmen")?;
    let last = item("last", "Letzten Bereich wiederholen")?;
    let window = item("window", "Aktives Fenster aufnehmen")?;
    let ocr = item("ocr", "Text erkennen …")?;
    let t3 = item("timer3", "In 3 Sekunden")?;
    let t5 = item("timer5", "In 5 Sekunden")?;
    let t10 = item("timer10", "In 10 Sekunden")?;
    let timer = Submenu::with_items(app, "Selbstauslöser", true, &[&t3, &t5, &t10])?;
    let history = item("history", "Verlauf")?;
    let folder = item("folder", "Screenshot-Ordner öffnen")?;
    let settings = item("settings", "Einstellungen")?;
    let quit = item("quit", "Snapr beenden")?;
    let sep1 = PredefinedMenuItem::separator(app)?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let sep3 = PredefinedMenuItem::separator(app)?;

    let menu = Menu::with_items(
        app,
        &[
            &region, &window, &full, &last, &ocr, &timer, &sep1, &history, &folder, &sep2,
            &settings, &sep3, &quit,
        ],
    )?;

    let mut tray = TrayIconBuilder::with_id("snapr")
        .tooltip("Snapr – Klick für Screenshot")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "region" => overlay::spawn(app, Mode::Region, MENU_DELAY),
            "fullscreen" => overlay::spawn(app, Mode::Fullscreen, MENU_DELAY),
            "last" => overlay::spawn(app, Mode::LastRegion, MENU_DELAY),
            "window" => overlay::spawn(app, Mode::Window, MENU_DELAY),
            "ocr" => overlay::spawn(app, ocr_trigger(), MENU_DELAY),
            "timer3" => overlay::spawn(app, Mode::Region, 3_000),
            "timer5" => overlay::spawn(app, Mode::Region, 5_000),
            "timer10" => overlay::spawn(app, Mode::Region, 10_000),
            "history" => crate::history::open_window(app),
            "folder" => {
                let dir = crate::settings::save_dir(app, &app.state::<AppState>().settings());
                let _ = std::fs::create_dir_all(&dir);
                crate::output::reveal(&dir, false);
            }
            "settings" => open_settings(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                overlay::spawn(tray.app_handle(), Mode::Region, 120);
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}

pub fn open_settings(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("settings") {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
        return;
    }
    let _ = WebviewWindowBuilder::new(app, "settings", WebviewUrl::App("settings.html".into()))
        .title("Snapr – Einstellungen")
        .inner_size(860.0, 620.0)
        .min_inner_size(700.0, 500.0)
        .center()
        .visible(false)
        .build();
}
