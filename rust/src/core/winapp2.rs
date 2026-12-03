//! Parser y deteccion de Winapp2.ini (solo FileKey: la app no borra registro).

use crate::core::paths;
use crate::win::*;
use std::ffi::c_void;

#[derive(Clone, Debug)]
pub struct FileKey {
    pub path: String,
    pub patterns: Vec<String>,
    pub recurse: bool,
    pub remove_self: bool,
}

impl FileKey {
    pub fn whole(path: String, recurse: bool) -> FileKey {
        FileKey {
            path,
            patterns: vec!["*".into()],
            recurse,
            remove_self: false,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Exclude {
    pub path: String,
    pub pattern: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub name: String,
    pub lang: i32,
    pub files: Vec<FileKey>,
    pub excludes: Vec<Exclude>,
    pub detect_reg: Vec<String>,
    pub detect_file: Vec<String>,
    pub special: Option<String>,
}

pub fn parse(text: &str) -> Vec<Entry> {
    let mut out: Vec<Entry> = Vec::new();
    let mut cur: Option<Entry> = None;
    for raw in text.split(['\r', '\n']) {
        let line = raw.trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            if let Some(e) = cur.take() {
                push(&mut out, e);
            }
            let name = line[1..line.len() - 1].trim();
            if name.to_lowercase().starts_with("winapp2") || name.to_lowercase().starts_with("version") {
                cur = None;
                continue;
            }
            cur = Some(Entry {
                name: name.trim_end_matches('*').trim().to_string(),
                lang: 0,
                files: Vec::new(),
                excludes: Vec::new(),
                detect_reg: Vec::new(),
                detect_file: Vec::new(),
                special: None,
            });
            continue;
        }
        let Some(e) = cur.as_mut() else { continue };
        let Some(eq) = line.find('=') else { continue };
        let key = line[..eq].trim().to_lowercase();
        let value = line[eq + 1..].trim();
        if value.is_empty() {
            continue;
        }
        if key.starts_with("filekey") {
            if let Some(fk) = parse_file_key(value) {
                e.files.push(fk);
            }
        } else if key.starts_with("detectfile") {
            e.detect_file.push(value.to_string());
        } else if key.starts_with("detect") {
            e.detect_reg.push(value.to_string());
        } else if key == "specialdetect" {
            e.special = Some(value.to_string());
        } else if key == "langsecref" {
            e.lang = value.parse().unwrap_or(0);
        } else if key.starts_with("excludekey") {
            if let Some(ex) = parse_exclude(value) {
                e.excludes.push(ex);
            }
        }
    }
    if let Some(e) = cur.take() {
        push(&mut out, e);
    }
    out
}

fn push(out: &mut Vec<Entry>, e: Entry) {
    if e.files.is_empty() {
        return;
    }
    if e.detect_reg.is_empty() && e.detect_file.is_empty() && e.special.is_none() {
        return;
    }
    out.push(e);
}

fn parse_file_key(v: &str) -> Option<FileKey> {
    let parts: Vec<&str> = v.split('|').collect();
    if parts.is_empty() || parts[0].trim().is_empty() {
        return None;
    }
    let mut fk = FileKey {
        path: parts[0].trim().to_string(),
        patterns: vec!["*".into()],
        recurse: false,
        remove_self: false,
    };
    if parts.len() >= 2 {
        let p1 = parts[1].trim();
        let up = p1.to_uppercase();
        if up == "RECURSE" || up == "REMOVESELF" {
            fk.recurse = true;
            fk.remove_self = up == "REMOVESELF";
        } else if !p1.is_empty() {
            fk.patterns = p1
                .split(';')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
            if fk.patterns.is_empty() {
                fk.patterns = vec!["*".into()];
            }
        }
    }
    if parts.len() >= 3 {
        let up = parts[2].trim().to_uppercase();
        if up == "RECURSE" || up == "REMOVESELF" {
            fk.recurse = true;
            fk.remove_self = up == "REMOVESELF";
        }
        if parts[2].trim().eq_ignore_ascii_case("REMOVESELF") {
            fk.remove_self = true;
        }
    }
    Some(fk)
}

fn parse_exclude(v: &str) -> Option<Exclude> {
    let parts: Vec<&str> = v.split('|').collect();
    if parts.len() < 2 {
        return None;
    }
    let kind = parts[0].trim().to_uppercase();
    if kind != "PATH" {
        return None;
    }
    Some(Exclude {
        path: parts[1].trim().to_string(),
        pattern: parts.get(2).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()),
    })
}

// ---------------- Registro (solo lectura, para Detect) ----------------

pub fn reg_open(path: &str) -> Option<HKEY> {
    let (hive, sub) = split_hive(path)?;
    let ws = wide(&sub);
    let mut key: HKEY = 0;
    let rc = unsafe { RegOpenKeyExW(hive, ws.as_ptr(), 0, KEY_READ | KEY_WOW64_64KEY, &mut key) };
    if rc == ERROR_SUCCESS {
        Some(key)
    } else {
        None
    }
}

pub fn split_hive(path: &str) -> Option<(HKEY, String)> {
    let mut it = path.splitn(2, '\\');
    let hive = it.next()?.trim().to_uppercase();
    let sub = it.next().unwrap_or("").to_string();
    let h = match hive.as_str() {
        "HKCU" | "HKEY_CURRENT_USER" => HKEY_CURRENT_USER,
        "HKLM" | "HKEY_LOCAL_MACHINE" => HKEY_LOCAL_MACHINE,
        "HKCR" | "HKEY_CLASSES_ROOT" => HKEY_CLASSES_ROOT,
        "HKU" | "HKEY_USERS" => HKEY_USERS,
        _ => return None,
    };
    Some((h, sub))
}

fn reg_key_exists(path: &str) -> bool {
    // "HKLM\...\Clave|Valor" -> clave + valor
    let (key_path, value) = match path.rsplit_once('|') {
        Some((k, v)) => (k, Some(v)),
        None => (path, None),
    };
    let Some(key) = reg_open(key_path) else {
        return false;
    };
    let ok = match value {
        None => true,
        Some(v) => {
            let wv = wide(v);
            let rc = unsafe {
                RegQueryValueExW(key, wv.as_ptr(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut())
            };
            rc == ERROR_SUCCESS
        }
    };
    unsafe { RegCloseKey(key) };
    ok
}

pub fn file_exists(raw: &str) -> bool {
    let expanded = paths::expand_env(raw);
    if expanded.contains('*') || expanded.contains('?') {
        // "%LocalAppData%\Google\Chrome*\User Data": basta con que exista la
        // carpeta anterior al primer comodin (es lo que usa Winapp2 para detectar).
        let segs: Vec<&str> = expanded.split('\\').filter(|s| !s.is_empty()).collect();
        let mut parent = String::new();
        for s in segs {
            if s.contains('*') || s.contains('?') {
                break;
            }
            if !parent.is_empty() {
                parent.push('\\');
            }
            parent.push_str(s);
        }
        if parent.is_empty() {
            return true;
        }
        return std::path::Path::new(&parent).exists();
    }
    std::path::Path::new(&expanded).exists()
}

pub fn is_installed(e: &Entry) -> bool {
    if let Some(sp) = &e.special {
        match sp.to_uppercase().as_str() {
            "DET_CHROME" => return file_exists("%LocalAppData%\\Google\\Chrome\\User Data"),
            "DET_FIREFOX" => return file_exists("%AppData%\\Mozilla\\Firefox"),
            "DET_EDGE" => return file_exists("%LocalAppData%\\Microsoft\\Edge\\User Data"),
            "DET_OPERA" => return file_exists("%AppData%\\Opera Software\\Opera Stable"),
            "DET_THUNDERBIRD" => return file_exists("%AppData%\\Thunderbird"),
            "DET_WINSTORE" => return file_exists("%LocalAppData%\\Packages"),
            "DET_IE" => {
                return reg_key_exists("HKLM\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\App Paths\\IEXPLORE.EXE")
            }
            _ => {}
        }
    }
    for r in &e.detect_reg {
        if reg_key_exists(r) {
            return true;
        }
    }
    for f in &e.detect_file {
        if file_exists(f) {
            return true;
        }
    }
    false
}

pub fn reg_read_string(root: HKEY, sub: &str, name: &str) -> Option<String> {
    let ws = wide(sub);
    let mut key: HKEY = 0;
    let rc = unsafe { RegOpenKeyExW(root, ws.as_ptr(), 0, KEY_READ | KEY_WOW64_64KEY, &mut key) };
    if rc != ERROR_SUCCESS {
        return None;
    }
    let wn = wide(name);
    let mut len: u32 = 0;
    let rc = unsafe { RegQueryValueExW(key, wn.as_ptr(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), &mut len) };
    if rc != ERROR_SUCCESS || len == 0 {
        unsafe { RegCloseKey(key) };
        return None;
    }
    let mut buf = vec![0u8; len as usize + 2];
    let mut len2 = len;
    let rc = unsafe {
        RegQueryValueExW(
            key,
            wn.as_ptr(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            buf.as_mut_ptr(),
            &mut len2,
        )
    };
    unsafe { RegCloseKey(key) };
    if rc != ERROR_SUCCESS {
        return None;
    }
    let u16s: Vec<u16> = buf[..len2 as usize]
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect();
    Some(from_wide(&u16s).trim().to_string())
}

pub fn reg_dword(root: HKEY, sub: &str, name: &str) -> Option<u32> {
    let s = reg_read_string(root, sub, name)?;
    s.parse().ok()
}

pub fn enum_subkeys(root: HKEY, sub: &str, flags: u32) -> Vec<String> {
    let mut out = Vec::new();
    let ws = wide(sub);
    let mut key: HKEY = 0;
    let rc = unsafe { RegOpenKeyExW(root, ws.as_ptr(), 0, KEY_READ | flags, &mut key) };
    if rc != ERROR_SUCCESS {
        return out;
    }
    let mut idx = 0u32;
    loop {
        let mut buf = [0u16; 512];
        let mut len = buf.len() as u32;
        let rc = unsafe {
            RegEnumKeyExW(
                key,
                idx,
                buf.as_mut_ptr(),
                &mut len,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut() as *mut c_void,
            )
        };
        if rc == ERROR_NO_MORE_ITEMS || rc != ERROR_SUCCESS {
            break;
        }
        out.push(from_wide(&buf[..len as usize]));
        idx += 1;
    }
    unsafe { RegCloseKey(key) };
    out
}
