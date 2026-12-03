//! Unidades, apps instaladas (registro) y desinstalacion.

use crate::win::*;

#[derive(Clone)]
pub struct Drive {
    pub letter: String,
    pub total: u64,
    pub free: u64,
}

impl Drive {
    pub fn used(&self) -> u64 {
        self.total.saturating_sub(self.free)
    }
    pub fn pct(&self) -> f32 {
        if self.total > 0 {
            self.used() as f32 * 100.0 / self.total as f32
        } else {
            0.0
        }
    }
}

pub fn drives() -> Vec<Drive> {
    let mut out = Vec::new();
    let mask = unsafe { GetLogicalDrives() };
    for i in 0..26u32 {
        if mask & (1 << i) == 0 {
            continue;
        }
        let letter = (b'A' + i as u8) as char;
        let root = format!("{}:\\", letter);
        let wr = wide(&root);
        if unsafe { GetDriveTypeW(wr.as_ptr()) } != DRIVE_FIXED {
            continue;
        }
        let mut free = 0u64;
        let mut total = 0u64;
        let mut total_free = 0u64;
        let ok = unsafe { GetDiskFreeSpaceExW(wr.as_ptr(), &mut free, &mut total, &mut total_free) };
        if ok == 0 || total == 0 {
            continue;
        }
        out.push(Drive { letter: letter.to_string(), total, free: total_free });
    }
    out
}

#[derive(Clone)]
pub struct App {
    pub name: String,
    pub version: String,
    pub publisher: String,
    pub uninstall: String,
    pub location: String,
}

fn read_str(root: HKEY, sub: &str, name: &str, flags: u32) -> Option<String> {
    let ws = wide(sub);
    let mut key: HKEY = 0;
    let rc = unsafe { RegOpenKeyExW(root, ws.as_ptr(), 0, KEY_READ | flags, &mut key) };
    if rc != ERROR_SUCCESS {
        return None;
    }
    let wn = wide(name);
    let mut kind: u32 = 0;
    let mut len: u32 = 0;
    let rc = unsafe {
        RegQueryValueExW(key, wn.as_ptr(), std::ptr::null_mut(), &mut kind, std::ptr::null_mut(), &mut len)
    };
    if rc != ERROR_SUCCESS || len == 0 || len > 32768 {
        unsafe { RegCloseKey(key) };
        return None;
    }
    let mut buf = vec![0u8; len as usize + 4];
    let mut len2 = len;
    let rc = unsafe {
        RegQueryValueExW(key, wn.as_ptr(), std::ptr::null_mut(), &mut kind, buf.as_mut_ptr(), &mut len2)
    };
    unsafe { RegCloseKey(key) };
    if rc != ERROR_SUCCESS {
        return None;
    }
    if kind != 1 && kind != 2 {
        // Solo REG_SZ / REG_EXPAND_SZ
        return None;
    }
    let u16s: Vec<u16> = buf[..len2 as usize]
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect();
    Some(from_wide(&u16s).trim().to_string())
}

pub fn installed_apps() -> Vec<App> {
    let mut out: Vec<App> = Vec::new();
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    let roots: [(HKEY, u32); 3] = [
        (HKEY_LOCAL_MACHINE, KEY_WOW64_64KEY),
        (HKEY_LOCAL_MACHINE, KEY_WOW64_32KEY),
        (HKEY_CURRENT_USER, KEY_WOW64_64KEY),
    ];
    for (hive, flags) in roots {
        let base = "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall";
        for sub in crate::core::winapp2::enum_subkeys(hive, base, flags) {
            let full = format!("{}\\{}", base, sub);
            let Some(name) = read_str(hive, &full, "DisplayName", flags) else { continue };
            if name.is_empty() || name.starts_with("KB") || name.contains("Update for") {
                continue;
            }
            let version = read_str(hive, &full, "DisplayVersion", flags).unwrap_or_default();
            let publisher = read_str(hive, &full, "Publisher", flags).unwrap_or_default();
            let uninstall = read_str(hive, &full, "UninstallString", flags).unwrap_or_default();
            let location = read_str(hive, &full, "InstallLocation", flags).unwrap_or_default();
            let key = format!("{}|{}", name.to_lowercase(), publisher.to_lowercase());
            if !seen.insert(key) {
                continue;
            }
            out.push(App { name, version, publisher, uninstall, location });
        }
    }
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    out
}

/// Lanza el desinstalador del programa (como PC Manager: abre el suyo propio).
pub fn uninstall(app: &App) -> bool {
    if app.uninstall.is_empty() {
        return false;
    }
    let raw = app.uninstall.trim();
    let (exe, args) = if raw.starts_with('"') {
        match raw[1..].find('"') {
            Some(pos) => (raw[1..pos + 1].to_string(), raw[pos + 2..].trim().to_string()),
            None => (raw.trim_matches('"').to_string(), String::new()),
        }
    } else if let Some(pos) = raw.to_lowercase().find(".exe") {
        (raw[..pos + 4].to_string(), raw[pos + 4..].trim().to_string())
    } else {
        (raw.to_string(), String::new())
    };
    if !std::path::Path::new(&exe).exists() {
        let _ = std::process::Command::new("cmd")
            .args(["/C", "start", "", raw])
            .spawn();
        return true;
    }
    let wexe = wide(&exe);
    let wargs = wide(&args);
    let wopen = wide("open");
    let r = unsafe {
        ShellExecuteW(
            0,
            wopen.as_ptr(),
            wexe.as_ptr(),
            if args.is_empty() { std::ptr::null() } else { wargs.as_ptr() },
            std::ptr::null(),
            1,
        )
    };
    r as isize > 32 || r != 0
}

/// Abre Explorer en una carpeta (o selecciona un archivo).
pub fn reveal(path: &str) {
    let w = wide(path);
    let wopen = wide("open");
    unsafe {
        ShellExecuteW(0, wopen.as_ptr(), w.as_ptr(), std::ptr::null(), std::ptr::null(), 1);
    }
}
