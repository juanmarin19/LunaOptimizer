use crate::core::paths;
use crate::win::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
pub struct Settings {
    pub light: bool,
    pub close_to_tray: bool,
    pub start_with_windows: bool,
    pub start_minimized: bool,
    pub show_all_procs: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            light: false,
            close_to_tray: true,
            start_with_windows: false,
            start_minimized: false,
            show_all_procs: false,
        }
    }
}

fn file() -> std::path::PathBuf {
    paths::data_dir().join("settings.json")
}

pub fn load() -> Settings {
    std::fs::read_to_string(file())
        .ok()
        .and_then(|s| serde_json::from_str::<Settings>(&s).ok())
        .unwrap_or_default()
}

pub fn save(s: &Settings) {
    let _ = std::fs::create_dir_all(paths::data_dir());
    if let Ok(txt) = serde_json::to_string_pretty(s) {
        let _ = std::fs::write(file(), txt);
    }
}

const REG_SZ: u32 = 1;

/// Alta/baja del arranque automatico con Windows (HKCU\...\Run).
pub fn set_autostart(enabled: bool) -> bool {
    let sub = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
    let name = "LunaOptimizer";
    unsafe {
        let mut key: HKEY = 0;
        if RegCreateKeyExW(
            HKEY_CURRENT_USER,
            wide(sub).as_ptr(),
            0,
            std::ptr::null_mut(),
            0,
            KEY_READ | KEY_WRITE,
            std::ptr::null_mut(),
            &mut key,
            std::ptr::null_mut(),
        ) != ERROR_SUCCESS
        {
            return false;
        }
        let ok = if enabled {
            let cmd = format!("\"{}\" --tray", paths::exe_path().to_string_lossy());
            let wv: Vec<u16> = cmd.encode_utf16().chain(std::iter::once(0)).collect();
            RegSetValueExW(
                key,
                wide(name).as_ptr(),
                0,
                REG_SZ,
                wv.as_ptr() as *const u8,
                (wv.len() * 2) as u32,
            ) == ERROR_SUCCESS
        } else {
            RegDeleteValueW(key, wide(name).as_ptr()) == ERROR_SUCCESS
        };
        RegCloseKey(key);
        ok
    }
}

pub fn is_autostart() -> bool {
    use crate::core::winapp2::reg_read_string;
    reg_read_string(
        HKEY_CURRENT_USER,
        "Software\\Microsoft\\Windows\\CurrentVersion\\Run",
        "LunaOptimizer",
    )
    .is_some()
}
