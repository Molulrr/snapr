//! Gemeinsamer App-Zustand. Alles, was zwischen Hotkey, Overlay, Ausgabe, Pins,
//! Editor und Verlauf geteilt wird, liegt hier – sonst nirgends.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64};
use std::sync::Mutex;

use serde::Serialize;

use crate::history::Item;
use crate::overlay::{OpenPayload, Trigger};
use crate::settings::{Settings, Workflow};

/// Ein eingefrorener Monitor (physische Pixel, RGBA).
pub struct Frame {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub scale: f64,
    pub rgba: Vec<u8>,
}

/// Fenster relativ zum jeweiligen Monitor (physische Pixel), mit Titel und
/// Unterbereichen (z. B. Inhaltsfläche ohne Titelleiste).
#[derive(Clone, Serialize)]
pub struct WinRect {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
    pub title: String,
    pub children: Vec<crate::capture::Rect>,
}

/// Ein fertiger Screenshot.
#[derive(Clone)]
pub struct Shot {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    /// Skalierung des Monitors, auf dem aufgenommen wurde (für Pins in Originalgröße).
    pub scale: f64,
    /// Linke obere Ecke auf dem virtuellen Desktop (physische Pixel).
    pub screen_x: i32,
    pub screen_y: i32,
    /// Gespeicherte Datei, falls schon gespeichert.
    pub path: Option<PathBuf>,
    /// Eintrag im Verlauf, falls vorhanden.
    pub history_id: Option<String>,
}

impl Shot {
    pub fn new(
        width: u32,
        height: u32,
        rgba: Vec<u8>,
        scale: f64,
        screen_x: i32,
        screen_y: i32,
    ) -> Self {
        Self {
            width,
            height,
            rgba,
            scale,
            screen_x,
            screen_y,
            path: None,
            history_id: None,
        }
    }
}

/// Zuletzt gewählter Bereich, für "Letzten Bereich wiederholen".
#[derive(Clone, Copy)]
pub struct Region {
    pub screen_x: i32,
    pub screen_y: i32,
    pub width: u32,
    pub height: u32,
}

/// Eine laufende Aufnahme (Overlay offen).
#[derive(Default)]
pub struct Session {
    pub id: u64,
    pub active: bool,
    pub frames: Vec<Frame>,
    /// Pro Monitor die Fenster, die auf ihm liegen (oberstes zuerst).
    pub windows: Vec<Vec<WinRect>>,
    pub payloads: Vec<OpenPayload>,
    /// Workflow, der diese Aufnahme ausgelöst hat (bestimmt, was Enter macht).
    pub workflow: Option<Workflow>,
}

pub struct AppState {
    pub session: Mutex<Session>,
    pub last: Mutex<Option<Shot>>,
    pub last_region: Mutex<Option<Region>>,
    pub pins: Mutex<HashMap<String, Shot>>,
    pub editors: Mutex<HashMap<String, Shot>>,
    pub history: Mutex<Vec<Item>>,
    pub settings: Mutex<Settings>,
    /// Hotkey-ID -> was ausgelöst wird
    pub hotkeys: Mutex<HashMap<u32, Trigger>>,
    pub next_window: AtomicU32,
    pub next_session: AtomicU64,
    pub scrolling: AtomicBool,
}

impl AppState {
    pub fn new(settings: Settings, history: Vec<Item>) -> Self {
        Self {
            session: Mutex::new(Session::default()),
            last: Mutex::new(None),
            last_region: Mutex::new(None),
            pins: Mutex::new(HashMap::new()),
            editors: Mutex::new(HashMap::new()),
            history: Mutex::new(history),
            settings: Mutex::new(settings),
            hotkeys: Mutex::new(HashMap::new()),
            next_window: AtomicU32::new(1),
            next_session: AtomicU64::new(0),
            scrolling: AtomicBool::new(false),
        }
    }

    pub fn settings(&self) -> Settings {
        self.settings.lock().unwrap().clone()
    }
}

/// Bilddaten für die Web-UI: [breite u32 LE][höhe u32 LE][rgba ...]
pub fn pack_image(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(8 + rgba.len());
    out.extend_from_slice(&width.to_le_bytes());
    out.extend_from_slice(&height.to_le_bytes());
    out.extend_from_slice(rgba);
    out
}
