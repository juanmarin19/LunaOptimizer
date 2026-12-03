//! Barrera unica de seguridad para TODO borrado (misma filosofia que la version C#):
//! ante la duda, no se borra.

use crate::core::paths;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;

fn protected_prefixes() -> &'static Vec<String> {
    static P: OnceLock<Vec<String>> = OnceLock::new();
    P.get_or_init(|| {
        let win = paths::windows_dir();
        let mut v: Vec<String> = Vec::new();
        let mut add = |p: PathBuf| {
            let s = p.to_string_lossy().trim_end_matches('\\').to_lowercase();
            if s.len() > 3 {
                v.push(format!("{}\\", s));
            }
        };
        for sub in [
            "System32",
            "SysWOW64",
            "WinSxS",
            "Boot",
            "servicing",
            "assembly",
            "Microsoft.NET",
            "Fonts",
            "INF",
            "SystemApps",
            "winevt",
            "Installer",
            "Logs",
            "ImmersiveControlPanel",
            "Provisioning",
        ] {
            add(win.join(sub));
        }
        add(win.join("System32").join("drivers"));
        add(win.join("System32").join("config"));
        add(paths::local_app_data().join("LunaOptimizer"));

        for f in ["Documents", "Desktop", "Pictures", "Videos", "Music"] {
            add(paths::user_profile().join(f));
        }
        v
    })
}

fn exe_own() -> &'static String {
    static E: OnceLock<String> = OnceLock::new();
    E.get_or_init(|| paths::exe_path().to_string_lossy().to_lowercase())
}

fn protected_ext(name: &str) -> bool {
    const EXT: [&str; 15] = [
        "exe", "dll", "sys", "ocx", "drv", "cpl", "scr", "msi", "msp", "msu", "com", "bat", "cmd",
        "ps1", "vbs",
    ];
    match name.rsplit_once('.') {
        Some((_, e)) => EXT.iter().any(|x| e.eq_ignore_ascii_case(x)),
        None => false,
    }
}

fn in_protected_zone(path_lower: &str) -> bool {
    protected_prefixes().iter().any(|p| path_lower.starts_with(p.as_str()))
}

/// Comprueba la ruta y sus metadatos ya leidos (la ruta caliente de la limpieza).
pub fn can_delete_with(path: &Path, attrs: u32, modified: Option<std::time::SystemTime>, protect_exe: bool) -> bool {
    let s = path.to_string_lossy();
    if !path.is_absolute() || s.contains("..") {
        return false;
    }
    let lower = s.to_lowercase();
    // Raiz de disco (c:\) o ruta demasiado corta.
    let trimmed = lower.trim_end_matches('\\');
    if trimmed.len() <= 2 {
        return false;
    }
    if trimmed == exe_own().as_str() {
        return false;
    }
    if in_protected_zone(&lower) {
        return false;
    }
    if attrs & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return false;
    }
    if protect_exe {
        let name = path.file_name().map(|n| n.to_string_lossy()).unwrap_or_default();
        if protected_ext(&name) {
            return false;
        }
    }
    if let Some(m) = modified {
        if let Ok(age) = std::time::SystemTime::now().duration_since(m) {
            if age.as_secs() < 300 {
                return false;
            }
        }
    }
    true
}

pub fn can_delete(path: &Path, protect_exe: bool) -> bool {
    let md = match std::fs::metadata(path) {
        Ok(m) => m,
        Err(_) => return false,
    };
    use std::os::windows::fs::MetadataExt;
    can_delete_with(path, md.file_attributes(), md.modified().ok(), protect_exe)
}

/// Version sin syscalls extra: la ruta ya paso el filtro en el analisis y en el
/// borrado masivo no hace falta releer atributos (miles de archivos).
pub fn can_delete_fast(path: &Path) -> bool {
    let s = path.to_string_lossy();
    if !path.is_absolute() || s.contains("..") {
        return false;
    }
    let lower = s.to_lowercase();
    let trimmed = lower.trim_end_matches('\\');
    if trimmed.len() <= 2 || trimmed == exe_own().as_str() {
        return false;
    }
    if in_protected_zone(&lower) {
        return false;
    }
    let name = path.file_name().map(|n| n.to_string_lossy()).unwrap_or_default();
    !protected_ext(&name)
}

/// Para borrar carpeta vacia: misma zona protegida, sin reglas de extension.
pub fn can_remove_dir(path: &Path) -> bool {
    let s = path.to_string_lossy().to_lowercase();
    if s.trim_end_matches('\\').len() <= 2 {
        return false;
    }
    if in_protected_zone(&s) {
        return false;
    }
    match std::fs::symlink_metadata(path) {
        Ok(m) => {
            use std::os::windows::fs::MetadataExt;
            m.is_dir() && m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0
        }
        Err(_) => false,
    }
}
