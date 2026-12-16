//! Bildschirm einfrieren und Fenster finden. Monitore über `xcap`, Fenster unter
//! Windows direkt über die Windows-API (genauere Ränder, echte Reihenfolge).

use serde::Serialize;

use crate::state::{Frame, WinRect};

/// Rechteck in physischen Pixeln.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
}

impl Rect {
    pub fn intersect(&self, o: &Rect) -> Option<Rect> {
        let x0 = self.x.max(o.x);
        let y0 = self.y.max(o.y);
        let x1 = (self.x + self.w as i32).min(o.x + o.w as i32);
        let y1 = (self.y + self.h as i32).min(o.y + o.h as i32);
        (x1 > x0 && y1 > y0).then(|| Rect {
            x: x0,
            y: y0,
            w: (x1 - x0) as u32,
            h: (y1 - y0) as u32,
        })
    }

    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.w as i32 && y < self.y + self.h as i32
    }
}

fn frame_from(m: &xcap::Monitor) -> Result<Frame, String> {
    let x = m.x().map_err(|e| e.to_string())?;
    let y = m.y().map_err(|e| e.to_string())?;
    let scale = m.scale_factor().unwrap_or(1.0) as f64;
    let image = m.capture_image().map_err(|e| e.to_string())?;
    let (width, height) = (image.width(), image.height());
    Ok(Frame {
        x,
        y,
        width,
        height,
        scale,
        rgba: image.into_raw(),
    })
}

/// Nimmt alle Monitore auf (physische Pixel, RGBA).
pub fn grab_monitors() -> Result<Vec<Frame>, String> {
    let monitors = xcap::Monitor::all().map_err(|e| e.to_string())?;
    let frames = monitors
        .iter()
        .map(frame_from)
        .collect::<Result<Vec<_>, _>>()?;
    if frames.is_empty() {
        return Err("Kein Monitor gefunden".into());
    }
    Ok(frames)
}

/// Nur den Monitor aufnehmen, der den Punkt (virtueller Desktop) enthält.
pub fn grab_monitor_at(px: i32, py: i32) -> Result<Frame, String> {
    let monitors = xcap::Monitor::all().map_err(|e| e.to_string())?;
    for m in &monitors {
        let r = Rect {
            x: m.x().unwrap_or(0),
            y: m.y().unwrap_or(0),
            w: m.width().unwrap_or(0),
            h: m.height().unwrap_or(0),
        };
        if r.contains(px, py) {
            return frame_from(m);
        }
    }
    Err("Kein Monitor an dieser Stelle".into())
}

/// Sichtbare Fenster, oberstes zuerst (virtueller Desktop).
pub fn grab_windows() -> Vec<crate::win32::WindowInfo> {
    let list = crate::win32::windows();
    if !list.is_empty() || cfg!(windows) {
        return list;
    }
    // Andere Systeme (nur Entwicklung): xcap als Ersatz
    let Ok(all) = xcap::Window::all() else {
        return Vec::new();
    };
    all.iter()
        .filter_map(|w| {
            if w.is_minimized().unwrap_or(true) {
                return None;
            }
            let title = w.title().unwrap_or_default();
            if title.trim().is_empty() || title.starts_with("Snapr Overlay") {
                return None;
            }
            Some(crate::win32::WindowInfo {
                rect: Rect {
                    x: w.x().ok()?,
                    y: w.y().ok()?,
                    w: w.width().ok()?,
                    h: w.height().ok()?,
                },
                title,
                children: Vec::new(),
            })
        })
        .collect()
}

/// Fenster auf einen Monitor zuschneiden und in Monitor-Koordinaten umrechnen.
pub fn windows_on(frame: &Frame, windows: &[crate::win32::WindowInfo]) -> Vec<WinRect> {
    let screen = Rect {
        x: frame.x,
        y: frame.y,
        w: frame.width,
        h: frame.height,
    };
    let local = |r: Rect| Rect {
        x: r.x - frame.x,
        y: r.y - frame.y,
        w: r.w,
        h: r.h,
    };
    windows
        .iter()
        .filter_map(|win| {
            let r = win.rect.intersect(&screen)?;
            if r.w < 16 || r.h < 16 {
                return None;
            }
            Some(WinRect {
                x: r.x - frame.x,
                y: r.y - frame.y,
                w: r.w,
                h: r.h,
                title: win.title.clone(),
                children: win
                    .children
                    .iter()
                    .filter_map(|c| c.intersect(&screen))
                    .map(local)
                    .collect(),
            })
        })
        .collect()
}

/// Index des Monitors, der den Punkt (virtueller Desktop) enthält.
pub fn frame_at(frames: &[Frame], x: i32, y: i32) -> Option<usize> {
    frames.iter().position(|f| {
        Rect {
            x: f.x,
            y: f.y,
            w: f.width,
            h: f.height,
        }
        .contains(x, y)
    })
}

/// Rechteck aus einem Frame ausschneiden (Monitor-Koordinaten, wird geklemmt).
pub fn crop(frame: &Frame, x: i32, y: i32, w: u32, h: u32) -> Option<(u32, u32, Vec<u8>)> {
    let x0 = x.clamp(0, frame.width as i32) as u32;
    let y0 = y.clamp(0, frame.height as i32) as u32;
    let x1 = (x + w as i32).clamp(0, frame.width as i32) as u32;
    let y1 = (y + h as i32).clamp(0, frame.height as i32) as u32;
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    let (cw, ch) = (x1 - x0, y1 - y0);
    let stride = frame.width as usize * 4;
    let mut out = Vec::with_capacity(cw as usize * ch as usize * 4);
    for row in y0..y1 {
        let start = row as usize * stride + x0 as usize * 4;
        out.extend_from_slice(&frame.rgba[start..start + cw as usize * 4]);
    }
    Some((cw, ch, out))
}
