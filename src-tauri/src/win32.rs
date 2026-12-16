//! Direkter Zugriff auf die Windows-API:
//! - Fenster finden: echte Z-Reihenfolge, exakte Ränder ohne unsichtbaren
//!   Schatten-Rahmen (DWM), dazu Unterbereiche wie Inhaltsfläche oder Seitenleiste
//! - Win+Shift+S abfangen (Low-Level-Tastaturhook), damit Windows nicht nachfragt

use crate::capture::Rect;

/// Ein Fenster auf dem virtuellen Desktop (physische Pixel).
pub struct WindowInfo {
    pub rect: Rect,
    pub title: String,
    /// Sichtbare Unterbereiche (z. B. Inhaltsfläche ohne Titelleiste), größte zuerst
    pub children: Vec<Rect>,
}

#[cfg(windows)]
mod imp {
    use super::WindowInfo;
    use crate::capture::Rect;
    use std::ffi::c_void;
    use windows::Win32::Foundation::{BOOL, HWND, LPARAM, RECT, TRUE};
    use windows::Win32::Graphics::Dwm::{
        DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumChildWindows, EnumWindows, GetClassNameW, GetForegroundWindow, GetWindowLongW,
        GetWindowRect, GetWindowTextLengthW, GetWindowTextW, IsIconic, IsWindowVisible,
        GWL_EXSTYLE, GWL_STYLE, WS_CHILD, WS_EX_APPWINDOW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
        WS_EX_TRANSPARENT, WS_VISIBLE,
    };

    unsafe extern "system" fn collect(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let list = &mut *(lparam.0 as *mut Vec<HWND>);
        list.push(hwnd);
        TRUE
    }

    fn text(h: HWND) -> String {
        unsafe {
            let len = GetWindowTextLengthW(h);
            if len <= 0 {
                return String::new();
            }
            let mut buf = vec![0u16; len as usize + 1];
            let n = GetWindowTextW(h, &mut buf);
            String::from_utf16_lossy(&buf[..n.max(0) as usize])
        }
    }

    fn class(h: HWND) -> String {
        unsafe {
            let mut buf = [0u16; 128];
            let n = GetClassNameW(h, &mut buf);
            String::from_utf16_lossy(&buf[..n.max(0) as usize])
        }
    }

    fn to_rect(r: RECT) -> Option<Rect> {
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        (w > 0 && h > 0).then(|| Rect {
            x: r.left,
            y: r.top,
            w: w as u32,
            h: h as u32,
        })
    }

    /// Sichtbarer Rahmen ohne den unsichtbaren Schatten-/Größenänderungsrand.
    fn frame(h: HWND) -> Option<Rect> {
        unsafe {
            let mut r = RECT::default();
            let ok = DwmGetWindowAttribute(
                h,
                DWMWA_EXTENDED_FRAME_BOUNDS,
                &mut r as *mut RECT as *mut c_void,
                std::mem::size_of::<RECT>() as u32,
            )
            .is_ok();
            if !ok && GetWindowRect(h, &mut r).is_err() {
                return None;
            }
            to_rect(r)
        }
    }

    fn cloaked(h: HWND) -> bool {
        let mut value: u32 = 0;
        unsafe {
            DwmGetWindowAttribute(
                h,
                DWMWA_CLOAKED,
                &mut value as *mut u32 as *mut c_void,
                std::mem::size_of::<u32>() as u32,
            )
            .is_ok()
                && value != 0
        }
    }

    fn children(parent: HWND, bounds: &Rect) -> Vec<Rect> {
        let mut list: Vec<HWND> = Vec::new();
        unsafe {
            let _ = EnumChildWindows(
                parent,
                Some(collect),
                LPARAM(&mut list as *mut Vec<HWND> as isize),
            );
        }
        let mut rects: Vec<Rect> = list
            .into_iter()
            .take(400)
            .filter(|&h| unsafe { IsWindowVisible(h).as_bool() })
            .filter_map(|h| {
                let mut r = RECT::default();
                unsafe { GetWindowRect(h, &mut r).ok()? };
                let r = to_rect(r)?.intersect(bounds)?;
                // Winzige Teile und Bereiche, die praktisch das ganze Fenster sind, weglassen
                let tiny = r.w < 48 || r.h < 24;
                let whole = r.w * r.h > bounds.w * bounds.h * 96 / 100;
                (!tiny && !whole).then_some(r)
            })
            .collect();
        rects.sort_by_key(|r| std::cmp::Reverse(r.w as u64 * r.h as u64));
        rects.dedup_by(|a, b| a.x == b.x && a.y == b.y && a.w == b.w && a.h == b.h);
        rects.truncate(60);
        rects
    }

    fn describe(h: HWND) -> Option<WindowInfo> {
        unsafe {
            if !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() || cloaked(h) {
                return None;
            }
            let style = GetWindowLongW(h, GWL_STYLE) as u32;
            let ex = GetWindowLongW(h, GWL_EXSTYLE) as u32;
            if style & WS_VISIBLE.0 == 0 || style & WS_CHILD.0 != 0 {
                return None;
            }
            // Klick-durchlässige Overlays und Werkzeugfenster ohne Taskleisten-Eintrag überspringen
            if ex & WS_EX_TRANSPARENT.0 != 0 {
                return None;
            }
            if ex & (WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0) != 0 && ex & WS_EX_APPWINDOW.0 == 0 {
                return None;
            }
            let class_name = class(h);
            if matches!(class_name.as_str(), "Progman" | "WorkerW") {
                return None; // Desktop -> fällt auf "ganzer Bildschirm" zurück
            }
            let title = text(h);
            let taskbar = class_name == "Shell_TrayWnd" || class_name == "Shell_SecondaryTrayWnd";
            if title.is_empty() && !taskbar {
                return None;
            }
            if title.starts_with("Snapr Overlay") || title == "Snapr Vorschau" {
                return None;
            }
            let rect = frame(h)?;
            if rect.w < 40 || rect.h < 24 {
                return None;
            }
            let title = if taskbar {
                "Taskleiste".to_string()
            } else {
                title
            };
            Some(WindowInfo {
                children: children(h, &rect),
                rect,
                title,
            })
        }
    }

    /// Alle sichtbaren Fenster, oberstes zuerst.
    pub fn windows() -> Vec<WindowInfo> {
        let mut list: Vec<HWND> = Vec::new();
        unsafe {
            let _ = EnumWindows(Some(collect), LPARAM(&mut list as *mut Vec<HWND> as isize));
        }
        list.into_iter().filter_map(describe).collect()
    }

    /// Das aktive Fenster (für "Aktives Fenster aufnehmen").
    pub fn foreground() -> Option<WindowInfo> {
        let h = unsafe { GetForegroundWindow() };
        if h.is_invalid() {
            return None;
        }
        let class_name = class(h);
        if matches!(class_name.as_str(), "Progman" | "WorkerW") {
            return None;
        }
        Some(WindowInfo {
            rect: frame(h)?,
            title: text(h),
            children: Vec::new(),
        })
    }
}

#[cfg(not(windows))]
mod imp {
    use super::WindowInfo;

    pub fn windows() -> Vec<WindowInfo> {
        Vec::new()
    }

    pub fn foreground() -> Option<WindowInfo> {
        None
    }
}

pub use imp::{foreground, windows};

// ---------------------------------------------------------------- Win+Shift+S

pub mod hook {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::OnceLock;
    use tauri::AppHandle;

    static APP: OnceLock<AppHandle> = OnceLock::new();
    static ENABLED: AtomicBool = AtomicBool::new(false);

    pub fn set_enabled(on: bool) {
        ENABLED.store(on, Ordering::SeqCst);
    }

    fn trigger() {
        if let Some(app) = APP.get() {
            crate::overlay::spawn(app, crate::overlay::Mode::Region, 0);
        }
    }

    /// Hook einmalig installieren. Ob er eingreift, steuert `set_enabled`.
    pub fn install(app: &AppHandle) {
        if APP.set(app.clone()).is_err() {
            return;
        }
        imp::install();
    }

    #[cfg(windows)]
    mod imp {
        use super::{trigger, ENABLED};
        use std::sync::atomic::{AtomicBool, Ordering};
        use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
        use windows::Win32::System::LibraryLoader::GetModuleHandleW;
        use windows::Win32::UI::Input::KeyboardAndMouse::{
            GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT,
            KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, VIRTUAL_KEY, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN,
            VK_SHIFT,
        };
        use windows::Win32::UI::WindowsAndMessaging::{
            CallNextHookEx, DispatchMessageW, GetMessageW, SetWindowsHookExW, TranslateMessage,
            HHOOK, KBDLLHOOKSTRUCT, LLKHF_INJECTED, MSG, WH_KEYBOARD_LL, WM_KEYDOWN, WM_KEYUP,
            WM_SYSKEYDOWN, WM_SYSKEYUP,
        };

        const VK_S: u32 = 0x53;
        /// Taste ist gerade durch uns abgefangen (auch das Loslassen schlucken)
        static HELD: AtomicBool = AtomicBool::new(false);

        fn pressed(vk: VIRTUAL_KEY) -> bool {
            unsafe { (GetAsyncKeyState(vk.0 as i32) as u16) & 0x8000 != 0 }
        }

        /// Ein unbelegter Tastendruck verhindert, dass beim Loslassen der Win-Taste
        /// das Startmenü aufgeht (gleicher Trick wie PowerToys).
        fn mask_start_menu() {
            let key = |flags: KEYBD_EVENT_FLAGS| INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: VIRTUAL_KEY(0xE8),
                        wScan: 0,
                        dwFlags: flags,
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            };
            let inputs = [key(KEYBD_EVENT_FLAGS(0)), key(KEYEVENTF_KEYUP)];
            unsafe {
                SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
            }
        }

        unsafe extern "system" fn on_key(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
            if code >= 0 && ENABLED.load(Ordering::Relaxed) {
                let k = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
                let injected = k.flags.0 & LLKHF_INJECTED.0 != 0;
                if !injected && k.vkCode == VK_S {
                    let msg = wparam.0 as u32;
                    let down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
                    let up = msg == WM_KEYUP || msg == WM_SYSKEYUP;
                    let win = pressed(VK_LWIN) || pressed(VK_RWIN);
                    if down && win && pressed(VK_SHIFT) && !pressed(VK_CONTROL) && !pressed(VK_MENU)
                    {
                        if !HELD.swap(true, Ordering::SeqCst) {
                            mask_start_menu();
                            trigger();
                        }
                        return LRESULT(1);
                    }
                    if up && HELD.swap(false, Ordering::SeqCst) {
                        return LRESULT(1);
                    }
                }
            }
            CallNextHookEx(HHOOK::default(), code, wparam, lparam)
        }

        pub fn install() {
            std::thread::spawn(|| unsafe {
                let module = GetModuleHandleW(None)
                    .map(|m| HINSTANCE(m.0))
                    .unwrap_or_default();
                if SetWindowsHookExW(WH_KEYBOARD_LL, Some(on_key), module, 0).is_err() {
                    eprintln!("[snapr] Tastaturhook konnte nicht installiert werden");
                    return;
                }
                // Der Hook braucht eine laufende Nachrichtenschleife in diesem Thread.
                let mut msg = MSG::default();
                while GetMessageW(&mut msg, HWND::default(), 0, 0).as_bool() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            });
        }
    }

    #[cfg(not(windows))]
    mod imp {
        pub fn install() {
            let _ = (super::trigger, &super::ENABLED);
        }
    }
}
