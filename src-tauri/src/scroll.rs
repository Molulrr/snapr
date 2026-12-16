//! Scroll-Aufnahme: scrollt den Inhalt unter dem gewählten Bereich automatisch
//! und setzt die Einzelbilder zu einem langen Screenshot zusammen.
//!
//! Stopp: Ende der Seite erreicht, maximale Höhe erreicht oder Maus bewegt.

use std::sync::atomic::Ordering;
use std::time::Duration;

use tauri::{AppHandle, Manager};

use crate::capture;
use crate::output::{self, Delivery};
use crate::settings::Workflow;
use crate::state::{AppState, Shot};

const MAX_HEIGHT: usize = 30_000;
const MAX_STEPS: usize = 120;

pub fn spawn(
    app: &AppHandle,
    sx: i32,
    sy: i32,
    w: u32,
    h: u32,
    scale: f64,
    workflow: Option<Workflow>,
) {
    let app = app.clone();
    std::thread::spawn(move || {
        let state = app.state::<AppState>();
        if state.scrolling.swap(true, Ordering::SeqCst) {
            return;
        }
        let result = run(&app, sx, sy, w, h);
        state.scrolling.store(false, Ordering::SeqCst);
        match result {
            Ok((rgba, height, steps)) => {
                let shot = Shot::new(w, height, rgba, scale, sx, sy);
                let how = match workflow {
                    Some(wf) => Delivery::Workflow(wf),
                    None => Delivery::Copy,
                };
                eprintln!("[snapr] Scroll-Aufnahme: {steps} Schritte, {height} px");
                output::deliver(&app, shot, how);
            }
            Err(e) => eprintln!("[snapr] Scroll-Aufnahme fehlgeschlagen: {e}"),
        }
    });
}

fn grab(sx: i32, sy: i32, w: u32, h: u32) -> Result<Vec<u8>, String> {
    let f = capture::grab_monitor_at(sx, sy)?;
    capture::crop(&f, sx - f.x, sy - f.y, w, h)
        .filter(|(cw, ch, _)| *cw == w && *ch == h)
        .map(|(_, _, rgba)| rgba)
        .ok_or_else(|| "Bereich liegt nicht vollständig auf einem Monitor".to_string())
}

fn run(app: &AppHandle, sx: i32, sy: i32, w: u32, h: u32) -> Result<(Vec<u8>, u32, usize), String> {
    let (cx, cy) = (sx + w as i32 / 2, sy + h as i32 / 2);
    std::thread::sleep(Duration::from_millis(220)); // Overlay ausblenden lassen
    input::move_cursor(cx, cy);
    std::thread::sleep(Duration::from_millis(60));

    let stride = w as usize * 4;
    let mut prev = grab(sx, sy, w, h)?;
    let mut out = prev.clone();
    let mut rows = h as usize;
    let notches = ((h / 260) as i32).clamp(1, 5);
    let mut still = 0;
    let mut steps = 0;

    while steps < MAX_STEPS && rows < MAX_HEIGHT {
        input::wheel(-notches);
        std::thread::sleep(Duration::from_millis(320));

        // Maus bewegt? -> Benutzer bricht ab
        if let Ok(p) = app.cursor_position() {
            if (p.x as i32 - cx).abs() > 40 || (p.y as i32 - cy).abs() > 40 {
                break;
            }
        }

        let next = grab(sx, sy, w, h)?;
        steps += 1;
        let shift = find_shift(&prev, &next, w as usize, h as usize);
        if shift == 0 {
            still += 1;
            if still >= 2 {
                break; // Seitenende
            }
            continue;
        }
        still = 0;
        let start = (h as usize - shift) * stride;
        out.extend_from_slice(&next[start..]);
        rows += shift;
        prev = next;
    }
    Ok((out, rows as u32, steps))
}

/// Zeilen-Fingerabdrücke (jedes 2. Pixel). `None` = einfarbige Zeile (taugt nicht zum Vergleich).
fn row_hashes(img: &[u8], w: usize, h: usize) -> Vec<Option<u64>> {
    let stride = w * 4;
    (0..h)
        .map(|y| {
            let row = &img[y * stride..(y + 1) * stride];
            let first = &row[..4];
            let mut uniform = true;
            let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
            for px in row.chunks_exact(8) {
                if uniform && px[..3] != first[..3] {
                    uniform = false;
                }
                for &b in &px[..3] {
                    hash ^= b as u64;
                    hash = hash.wrapping_mul(0x0100_0000_01b3);
                }
            }
            (!uniform).then_some(hash)
        })
        .collect()
}

/// Um wie viele Zeilen ist `next` gegenüber `prev` nach oben gewandert?
/// 0 = keine Bewegung erkannt.
fn find_shift(prev: &[u8], next: &[u8], w: usize, h: usize) -> usize {
    let a = row_hashes(prev, w, h);
    let b = row_hashes(next, w, h);
    if a == b {
        return 0;
    }
    let mut best = (0usize, 0usize); // (shift, Treffer)
    for s in 1..h {
        let overlap = h - s;
        if overlap < 16 {
            break;
        }
        let mut hits = 0;
        let mut usable = 0;
        for i in 0..overlap {
            if let Some(x) = b[i] {
                usable += 1;
                if a[i + s] == Some(x) {
                    hits += 1;
                }
            }
        }
        if usable >= 8 && hits * 10 >= usable * 6 && hits > best.1 {
            best = (s, hits);
        }
    }
    best.0
}

#[cfg(windows)]
mod input {
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_WHEEL, MOUSEINPUT,
    };
    use windows::Win32::UI::WindowsAndMessaging::SetCursorPos;

    pub fn move_cursor(x: i32, y: i32) {
        unsafe {
            let _ = SetCursorPos(x, y);
        }
    }

    /// Negative Werte scrollen nach unten.
    pub fn wheel(notches: i32) {
        let input = INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dx: 0,
                    dy: 0,
                    mouseData: (120 * notches) as _,
                    dwFlags: MOUSEEVENTF_WHEEL,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        };
        unsafe {
            SendInput(&[input], std::mem::size_of::<INPUT>() as i32);
        }
    }
}

#[cfg(not(windows))]
mod input {
    pub fn move_cursor(_x: i32, _y: i32) {}
    pub fn wheel(_notches: i32) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(w: usize, total: usize) -> Vec<u8> {
        let mut v = Vec::with_capacity(w * total * 4);
        for y in 0..total {
            for x in 0..w {
                let c = ((x * 7 + y * 13) ^ (y * 31)) as u8;
                v.extend_from_slice(&[c, c.wrapping_mul(3), (y % 251) as u8, 255]);
            }
        }
        v
    }

    #[test]
    fn detects_shift() {
        let (w, h, total) = (64, 200, 600);
        let p = page(w, total);
        let view = |top: usize| p[top * w * 4..(top + h) * w * 4].to_vec();
        assert_eq!(find_shift(&view(0), &view(73), w, h), 73);
        assert_eq!(find_shift(&view(100), &view(100), w, h), 0);
    }
}
