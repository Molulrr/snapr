//! Bildschirm einfrieren und Fenster finden. Kapselt `xcap`, damit ein
//! Versionswechsel nur diese Datei betrifft.

use crate::state::{Frame, WinRect};

/// Nimmt alle Monitore auf (physische Pixel, RGBA).
pub fn grab_monitors() -> Result<Vec<Frame>, String> {
    let monitors = xcap::Monitor::all().map_err(|e| e.to_string())?;
    let mut frames = Vec::with_capacity(monitors.len());
    for m in monitors {
        let x = m.x().map_err(|e| e.to_string())?;
        let y = m.y().map_err(|e| e.to_string())?;
        let scale = m.scale_factor().unwrap_or(1.0) as f64;
        let image = m.capture_image().map_err(|e| e.to_string())?;
        let (width, height) = (image.width(), image.height());
        frames.push(Frame {
            x,
            y,
            width,
            height,
            scale,
            rgba: image.into_raw(),
        });
    }
    if frames.is_empty() {
        return Err("Kein Monitor gefunden".into());
    }
    Ok(frames)
}

/// Nur den Monitor aufnehmen, der den Punkt (virtueller Desktop) enthält.
pub fn grab_monitor_at(px: i32, py: i32) -> Result<Frame, String> {
    let monitors = xcap::Monitor::all().map_err(|e| e.to_string())?;
    for m in monitors {
        let (x, y) = (m.x().unwrap_or(0), m.y().unwrap_or(0));
        let (w, h) = (
            m.width().unwrap_or(0) as i32,
            m.height().unwrap_or(0) as i32,
        );
        if px >= x && py >= y && px < x + w && py < y + h {
            let scale = m.scale_factor().unwrap_or(1.0) as f64;
            let image = m.capture_image().map_err(|e| e.to_string())?;
            let (width, height) = (image.width(), image.height());
            return Ok(Frame {
                x,
                y,
                width,
                height,
                scale,
                rgba: image.into_raw(),
            });
        }
    }
    Err("Kein Monitor an dieser Stelle".into())
}

/// Sichtbare Fenster (oberstes zuerst), auf dem virtuellen Desktop.
pub fn grab_windows() -> Vec<(i32, i32, u32, u32)> {
    let Ok(all) = xcap::Window::all() else {
        return Vec::new();
    };
    let mut list: Vec<(i32, (i32, i32, u32, u32))> = all
        .iter()
        .filter_map(|w| {
            if w.is_minimized().unwrap_or(true) {
                return None;
            }
            let title = w.title().unwrap_or_default();
            if title.trim().is_empty() || title.starts_with("Snapr") {
                return None;
            }
            let (x, y) = (w.x().ok()?, w.y().ok()?);
            let (width, height) = (w.width().ok()?, w.height().ok()?);
            if width < 24 || height < 24 {
                return None;
            }
            Some((w.z().unwrap_or(0), (x, y, width, height)))
        })
        .collect();
    // Höheres z = weiter vorne
    list.sort_by(|a, b| b.0.cmp(&a.0));
    list.into_iter().map(|(_, r)| r).collect()
}

/// Fenster auf einen Monitor zuschneiden und in Monitor-Koordinaten umrechnen.
pub fn windows_on(frame: &Frame, windows: &[(i32, i32, u32, u32)]) -> Vec<WinRect> {
    let (fx0, fy0) = (frame.x, frame.y);
    let (fx1, fy1) = (frame.x + frame.width as i32, frame.y + frame.height as i32);
    windows
        .iter()
        .filter_map(|&(x, y, w, h)| {
            let x0 = x.max(fx0);
            let y0 = y.max(fy0);
            let x1 = (x + w as i32).min(fx1);
            let y1 = (y + h as i32).min(fy1);
            (x1 - x0 > 8 && y1 - y0 > 8).then(|| WinRect {
                x: x0 - fx0,
                y: y0 - fy0,
                w: (x1 - x0) as u32,
                h: (y1 - y0) as u32,
            })
        })
        .collect()
}

/// Index des Monitors, der den Punkt (virtueller Desktop) enthält.
pub fn frame_at(frames: &[Frame], x: i32, y: i32) -> Option<usize> {
    frames
        .iter()
        .position(|f| x >= f.x && y >= f.y && x < f.x + f.width as i32 && y < f.y + f.height as i32)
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
