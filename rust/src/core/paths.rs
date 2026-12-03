use std::path::PathBuf;

pub fn env(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).filter(|s| !s.is_empty()).map(PathBuf::from)
}

pub fn local_app_data() -> PathBuf {
    env("LOCALAPPDATA").unwrap_or_else(|| PathBuf::from("C:\\Users\\Public"))
}

pub fn roaming_app_data() -> PathBuf {
    env("APPDATA").unwrap_or_else(|| PathBuf::from("C:\\Users\\Public"))
}

pub fn user_profile() -> PathBuf {
    env("USERPROFILE").unwrap_or_else(|| PathBuf::from("C:\\Users\\Public"))
}

pub fn windows_dir() -> PathBuf {
    env("SystemRoot").unwrap_or_else(|| PathBuf::from("C:\\Windows"))
}

pub fn program_data() -> PathBuf {
    env("ProgramData").unwrap_or_else(|| PathBuf::from("C:\\ProgramData"))
}

pub fn program_files() -> PathBuf {
    env("ProgramFiles").unwrap_or_else(|| PathBuf::from("C:\\Program Files"))
}

pub fn program_files_x86() -> PathBuf {
    env("ProgramFiles(x86)").unwrap_or_else(|| PathBuf::from("C:\\Program Files (x86)"))
}

/// %LOCALAPPDATA%\LunaOptimizer
pub fn data_dir() -> PathBuf {
    local_app_data().join("LunaOptimizer")
}

pub fn exe_path() -> PathBuf {
    std::env::current_exe().unwrap_or_else(|_| PathBuf::from("LunaOptimizer.exe"))
}

/// Perfiles reales de C:\Users (sin Default/Public/All Users).
pub fn user_profiles() -> Vec<PathBuf> {
    let mut out = Vec::new();
    let root = std::env::var_os("SystemDrive")
        .map(|d| PathBuf::from(format!("{}\\Users", d.to_string_lossy().trim_end_matches('\\'))))
        .unwrap_or_else(|| PathBuf::from("C:\\Users"));
    if let Ok(rd) = std::fs::read_dir(&root) {
        for e in rd.flatten() {
            if !e.path().is_dir() {
                continue;
            }
            let name = e.file_name().to_string_lossy().to_lowercase();
            if matches!(
                name.as_str(),
                "default" | "default user" | "public" | "all users" | "defaultuser0"
            ) {
                continue;
            }
            out.push(e.path());
        }
    }
    if !out.iter().any(|p| *p == user_profile()) {
        out.push(user_profile());
    }
    out
}

/// Expande %Vars% del estilo Winapp2 (+ variables del sistema que falten).
pub fn expand_env(raw: &str) -> String {
    let lad = local_app_data();
    let pf = program_files();
    let map: Vec<(&str, String)> = vec![
        ("%LocalAppData%", lad.to_string_lossy().trim_end_matches('\\').to_string()),
        ("%AppData%", roaming_app_data().to_string_lossy().trim_end_matches('\\').to_string()),
        ("%LocalLowAppData%", lad.parent().unwrap_or(&lad).join("LocalLow").to_string_lossy().to_string()),
        ("%ProgramFiles%", pf.to_string_lossy().trim_end_matches('\\').to_string()),
        ("%ProgramFiles(x86)%", program_files_x86().to_string_lossy().trim_end_matches('\\').to_string()),
        ("%ProgramFilesX86%", program_files_x86().to_string_lossy().trim_end_matches('\\').to_string()),
        ("%ProgramData%", program_data().to_string_lossy().trim_end_matches('\\').to_string()),
        ("%CommonAppData%", program_data().to_string_lossy().trim_end_matches('\\').to_string()),
        ("%UserProfile%", user_profile().to_string_lossy().trim_end_matches('\\').to_string()),
        ("%SystemRoot%", windows_dir().to_string_lossy().trim_end_matches('\\').to_string()),
        ("%WinDir%", windows_dir().to_string_lossy().trim_end_matches('\\').to_string()),
        ("%Temp%", std::env::temp_dir().to_string_lossy().trim_end_matches('\\').to_string()),
        ("%Tmp%", std::env::temp_dir().to_string_lossy().trim_end_matches('\\').to_string()),
        ("%SystemDrive%", std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into())),
        ("%Documents%", user_profile().join("Documents").to_string_lossy().to_string()),
        ("%Desktop%", user_profile().join("Desktop").to_string_lossy().to_string()),
        ("%Music%", user_profile().join("Music").to_string_lossy().to_string()),
        ("%Pictures%", user_profile().join("Pictures").to_string_lossy().to_string()),
        ("%Videos%", user_profile().join("Videos").to_string_lossy().to_string()),
        ("%Public%", "C:\\Users\\Public".to_string()),
    ];
    let mut s = raw.to_string();
    for (k, v) in map {
        let mut out = String::with_capacity(s.len());
        let kl = k.to_lowercase();
        let sl = s.to_lowercase();
        let mut i = 0;
        while i < s.len() {
            if sl[i..].starts_with(&kl) {
                out.push_str(&v);
                i += k.len();
            } else {
                let ch = s[i..].chars().next().unwrap();
                out.push(ch);
                i += ch.len_utf8();
            }
        }
        s = out;
    }
    // Variables sueltas que queden (%WINDIR% en mayusculas raras): las resuelve el SO.
    s
}

/// true si el proceso corre elevado (token con TokenElevation = 1).
pub fn is_elevated() -> bool {
    use crate::win::*;
    unsafe {
        let mut token: HANDLE = 0;
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return false;
        }
        let mut info = TOKEN_ELEVATION { token_is_elevated: 0 };
        let mut len = 0u32;
        let ok = GetTokenInformation(
            token,
            20, // TokenElevation
            &mut info as *mut _ as *mut std::ffi::c_void,
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut len,
        );
        CloseHandle(token);
        ok != 0 && info.token_is_elevated == 1
    }
}
