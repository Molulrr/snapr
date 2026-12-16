//! Win+Shift+S übernehmen.
//!
//! Windows startet bei Win+Shift+S das Protokoll `ms-screenclip:`. Snapr meldet
//! sich als Handler dafür an (nur für den aktuellen Benutzer, ohne Admin-Rechte).
//! Danach fragt Windows einmal, welche App genutzt werden soll – oder man wählt
//! Snapr unter Einstellungen > Apps > Standard-Apps > "MS-SCREENCLIP".

use serde::Serialize;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub supported: bool,
    pub registered: bool,
    pub is_default: bool,
}

#[cfg(windows)]
mod imp {
    use std::io;
    use winreg::enums::{HKEY_CURRENT_USER, KEY_SET_VALUE};
    use winreg::RegKey;

    pub const PROGID: &str = "Snapr.ScreenClip";
    const CAPS: &str = r"Software\Snapr\Capabilities";

    pub fn enable() -> io::Result<()> {
        let exe = std::env::current_exe()?;
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);

        let (prog, _) = hkcu.create_subkey(format!(r"Software\Classes\{PROGID}"))?;
        prog.set_value("", &"Snapr – Bildschirmausschnitt")?;
        prog.set_value("URL Protocol", &"")?;
        let (cmd, _) =
            hkcu.create_subkey(format!(r"Software\Classes\{PROGID}\shell\open\command"))?;
        cmd.set_value("", &format!("\"{}\" --screenclip \"%1\"", exe.display()))?;

        let (caps, _) = hkcu.create_subkey(CAPS)?;
        caps.set_value("ApplicationName", &"Snapr")?;
        caps.set_value("ApplicationDescription", &"Schlanke Screenshot-App")?;
        let (assoc, _) = hkcu.create_subkey(format!(r"{CAPS}\URLAssociations"))?;
        assoc.set_value("ms-screenclip", &PROGID)?;

        let (apps, _) = hkcu.create_subkey(r"Software\RegisteredApplications")?;
        apps.set_value("Snapr", &CAPS)?;
        Ok(())
    }

    pub fn disable() -> io::Result<()> {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let _ = hkcu.delete_subkey_all(format!(r"Software\Classes\{PROGID}"));
        let _ = hkcu.delete_subkey_all(r"Software\Snapr");
        if let Ok(apps) =
            hkcu.open_subkey_with_flags(r"Software\RegisteredApplications", KEY_SET_VALUE)
        {
            let _ = apps.delete_value("Snapr");
        }
        Ok(())
    }

    pub fn registered() -> bool {
        RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey(format!(r"Software\Classes\{PROGID}\shell\open\command"))
            .is_ok()
    }

    pub fn is_default() -> bool {
        RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey(
                r"Software\Microsoft\Windows\Shell\Associations\UrlAssociations\ms-screenclip\UserChoice",
            )
            .and_then(|k| k.get_value::<String, _>("ProgId"))
            .map(|id| id == PROGID)
            .unwrap_or(false)
    }

    pub fn open_default_apps() {
        let _ = std::process::Command::new("explorer")
            .arg("ms-settings:defaultapps?registeredAppUser=Snapr")
            .spawn();
    }
}

/// Wurde Snapr über `ms-screenclip:` / `--screenclip` gestartet?
pub fn is_screenclip_launch(args: &[String]) -> bool {
    args.iter()
        .skip(1)
        .any(|a| a == "--screenclip" || a.to_ascii_lowercase().starts_with("ms-screenclip"))
}

#[tauri::command]
pub fn screenclip_status() -> Status {
    #[cfg(windows)]
    {
        Status {
            supported: true,
            registered: imp::registered(),
            is_default: imp::is_default(),
        }
    }
    #[cfg(not(windows))]
    {
        Status {
            supported: false,
            registered: false,
            is_default: false,
        }
    }
}

#[tauri::command]
pub fn screenclip_enable() -> Result<(), String> {
    #[cfg(windows)]
    {
        imp::enable().map_err(|e| e.to_string())?;
        imp::open_default_apps();
        Ok(())
    }
    #[cfg(not(windows))]
    {
        Err("Nur unter Windows verfügbar".into())
    }
}

#[tauri::command]
pub fn screenclip_disable() -> Result<(), String> {
    #[cfg(windows)]
    {
        imp::disable().map_err(|e| e.to_string())?;
        imp::open_default_apps();
        Ok(())
    }
    #[cfg(not(windows))]
    {
        Err("Nur unter Windows verfügbar".into())
    }
}
