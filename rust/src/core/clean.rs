//! Analisis y limpieza de temporales/caches: Winapp2.ini embebido + reglas
//! propias, todo en paralelo (rayon) y con la misma barrera de seguridad.

use crate::core::safety;
use crate::core::{paths, winapp2};
use rayon::prelude::*;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Instant;

const WINAPP2: &str = include_str!("../../assets/Winapp2.ini");
const MAX_FILES_PER_JOB: usize = 80_000;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Ico {
    File,
    Clock,
    Grid,
    Trash,
    Download,
    Alert,
    Flame,
    Monitor,
    Sparkle,
}

pub struct Item {
    pub name: String,
    pub ico: Ico,
    pub bytes: u64,
    pub files: Vec<(PathBuf, u64)>,
    pub enabled: bool,
    pub note: Option<String>,
    pub recycle: bool,
}

impl Item {
    fn new(name: &str, ico: Ico) -> Item {
        Item {
            name: name.to_string(),
            ico,
            bytes: 0,
            files: Vec::new(),
            enabled: true,
            note: None,
            recycle: false,
        }
    }
    pub fn has_any(&self) -> bool {
        !self.files.is_empty() || self.recycle
    }
}

pub struct Sub {
    pub name: String,
    pub items: Vec<Item>,
    pub enabled: bool,
    pub open: bool,
}

pub struct Cat {
    pub name: String,
    pub subs: Vec<Sub>,
    pub items: Vec<Item>,
    pub enabled: bool,
    pub open: bool,
}

pub struct Scan {
    pub cats: Vec<Cat>,
    pub total: u64,
    pub files: usize,
    pub ms: u128,
}

pub struct CleanResult {
    pub bytes: u64,
    pub files: usize,
    pub ms: u128,
}

#[derive(Default)]
pub struct Progress {
    pub bytes: AtomicU64,
    pub files: AtomicUsize,
    pub done: AtomicUsize,
    pub total: AtomicUsize,
    pub cancel: AtomicBool,
}

struct Job {
    c: usize,
    s: Option<usize>,
    i: usize,
    key: winapp2::FileKey,
    excludes: Vec<winapp2::Exclude>,
}

fn push_item(cats: &mut [Cat], c: usize, s: Option<usize>, item: Item) -> usize {
    match s {
        Some(si) => {
            cats[c].subs[si].items.push(item);
            cats[c].subs[si].items.len() - 1
        }
        None => {
            cats[c].items.push(item);
            cats[c].items.len() - 1
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn add_builtin(
    cats: &mut [Cat],
    jobs: &mut Vec<Job>,
    c: usize,
    s: Option<usize>,
    name: &str,
    ico: Ico,
    dirs: Vec<String>,
    patterns: &str,
    recurse: bool,
    remove_self: bool,
) {
    let pats: Vec<String> = patterns
        .split(';')
        .map(|x| x.trim().to_string())
        .filter(|x| !x.is_empty())
        .collect();
    let mut item = Item::new(name, ico);
    item.files.reserve(16);
    let idx = push_item(cats, c, s, item);
    let mut vistos: std::collections::HashSet<String> = std::collections::HashSet::new();
    for d in dirs {
        if !vistos.insert(d.to_lowercase()) {
            continue;
        }
        jobs.push(Job {
            c,
            s,
            i: idx,
            key: winapp2::FileKey {
                path: d,
                patterns: if pats.is_empty() { vec!["*".into()] } else { pats.clone() },
                recurse,
                remove_self,
            },
            excludes: Vec::new(),
        });
    }
}

/// true para entradas de Winapp2 que en realidad son componentes de Windows:
/// ya las cubren los elementos del sistema.
/// Entradas de Winapp2 que borran datos personales del navegador (historial,
/// cookies, logins, favoritos): no son "limpieza de temporales".
fn browser_private_entry(name: &str) -> bool {
    let n = name.to_lowercase();
    const W: [&str; 23] = [
        "history",
        "cookie",
        "bookmark",
        "autofill",
        "password",
        "login",
        "session storage",
        "local storage",
        "indexeddb",
        "web data",
        "form data",
        "preferences",
        "favicon",
        "top sites",
        "visited links",
        "saved passwords",
        "web browsing",
        "web storage",
        "sync data",
        "privacy sandbox",
        "shopping insights",
        "telemetry",
        "app handlers",
    ];
    W.iter().any(|w| n.contains(w))
}

fn system_component(name: &str) -> bool {
    let n = name.to_lowercase();
    if n.starts_with("windows ") || n.starts_with("microsoft windows") || n.starts_with(".net") {
        return true;
    }
    const WORDS: [&str; 11] = [
        "event log",
        "recycle bin",
        "temporary files",
        "registry",
        "installer",
        "update",
        " logs",
        "error reporting",
        "prefetch",
        "delivery optimization",
        "windows defender",
    ];
    WORDS.iter().any(|w| n.contains(w))
}

fn nice_app_name(name: &str) -> String {
    let mut n = name.trim().to_string();
    for suf in [" Caches", " Cache", " Caché", " caches", " cache"] {
        if n.to_lowercase().ends_with(&suf.to_lowercase()) {
            n.truncate(n.len() - suf.len());
            n = n.trim_end_matches([' ', '-', ':']).to_string();
            break;
        }
    }
    if n.is_empty() {
        return name.to_string();
    }
    if n.to_lowercase().starts_with("caché de ") {
        return n;
    }
    format!("Caché de {}", n)
}

// ------------------------- rutas y comodines -------------------------

pub fn wild_match(pat: &str, name: &str) -> bool {
    if pat == "*" || pat == "*.*" {
        return true;
    }
    let p = pat.as_bytes();
    let n = name.as_bytes();
    let (mut pi, mut ni) = (0usize, 0usize);
    let mut star: Option<usize> = None;
    let mut mark = 0usize;
    while ni < n.len() {
        if pi < p.len() && (p[pi] == b'?' || p[pi].eq_ignore_ascii_case(&n[ni])) {
            pi += 1;
            ni += 1;
        } else if pi < p.len() && p[pi] == b'*' {
            star = Some(pi);
            mark = ni;
            pi += 1;
        } else if let Some(s) = star {
            pi = s + 1;
            mark += 1;
            ni = mark;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == b'*' {
        pi += 1;
    }
    pi == p.len()
}

fn split_root(p: &str) -> (PathBuf, String) {
    let bytes = p.as_bytes();
    if bytes.len() >= 2 && bytes[1] == b':' {
        let root = if p.len() >= 3 { &p[..3] } else { "" };
        let (root, rest) = if p.len() > 3 { (root, p[3..].to_string()) } else { (root, String::new()) };
        let root = if root.is_empty() { format!("{}\\", &p[..2]) } else { root.to_string() };
        (PathBuf::from(root), rest)
    } else {
        (PathBuf::from(""), p.to_string())
    }
}

fn descend(base: &Path, segs: &[&str], idx: usize, out: &mut Vec<PathBuf>) {
    if out.len() >= 4000 || idx > 24 {
        return;
    }
    if idx >= segs.len() {
        out.push(base.to_path_buf());
        return;
    }
    let seg = segs[idx];
    if seg.contains('*') || seg.contains('?') {
        if let Ok(rd) = fs::read_dir(base) {
            for e in rd.flatten().take(4000) {
                let name = e.file_name().to_string_lossy().to_string();
                if wild_match(seg, &name) {
                    descend(&e.path(), segs, idx + 1, out);
                }
            }
        }
    } else {
        descend(&base.join(seg), segs, idx + 1, out);
    }
}

pub fn resolve_paths(raw: &str) -> Vec<PathBuf> {
    let expanded = paths::expand_env(raw);
    let expanded = expanded.trim_end_matches('\\');
    if expanded.is_empty() {
        return Vec::new();
    }
    if !expanded.contains('*') && !expanded.contains('?') {
        return vec![PathBuf::from(expanded)];
    }
    let (root, rest) = split_root(expanded);
    let segs: Vec<&str> = rest.split('\\').filter(|s| !s.is_empty()).collect();
    let mut out = Vec::new();
    descend(&root, &segs, 0, &mut out);
    out
}

fn excluded(path: &Path, excludes: &[(PathBuf, Option<String>)]) -> bool {
    if excludes.is_empty() {
        return false;
    }
    let name = path.file_name().map(|n| n.to_string_lossy()).unwrap_or_default();
    for (ex_path, pat) in excludes {
        if path.starts_with(ex_path) {
            match pat {
                None => return true,
                Some(p) => {
                    if wild_match(p, &name) {
                        return true;
                    }
                }
            }
        }
    }
    false
}

/// Datos personales de navegadores (historial, cookies, sesiones, logins): un
/// limpiador de caches no los toca.
fn browser_data(name: &str) -> bool {
    const NAMES: [&str; 20] = [
        "history",
        "cookies",
        "login data",
        "web data",
        "bookmarks",
        "preferences",
        "local state",
        "top sites",
        "visited links",
        "network persistent state",
        "quotamanager",
        "local storage",
        "session storage",
        "indexeddb",
        "favicons",
        "current session",
        "current tabs",
        "last session",
        "last tabs",
        "affiliation database",
    ];
    let n = name.to_lowercase();
    NAMES.iter().any(|x| n == *x || n.contains(&format!("{}.", x)))
}

fn walk(dir: &Path, key: &winapp2::FileKey, excludes: &[(PathBuf, Option<String>)], out: &mut Vec<(PathBuf, u64)>, depth: u32, cancel: &AtomicBool) {
    if out.len() >= MAX_FILES_PER_JOB || depth > 12 {
        return;
    }
    if cancel.load(Ordering::Relaxed) {
        return;
    }
    let rd = match fs::read_dir(dir) {
        Ok(r) => r,
        Err(_) => return,
    };
    for entry in rd.flatten() {
        if out.len() >= MAX_FILES_PER_JOB {
            return;
        }
        let Ok(ft) = entry.file_type() else { continue };
        let name = entry.file_name().to_string_lossy().to_string();
        if ft.is_dir() {
            if key.recurse && !name.eq_ignore_ascii_case("System Volume Information") {
                walk(&entry.path(), key, excludes, out, depth + 1, cancel);
            }
            continue;
        }
        if !ft.is_file() {
            continue;
        }
        if !key.patterns.iter().any(|p| wild_match(p, &name)) {
            continue;
        }
        if browser_data(&name) {
            continue;
        }
        let path = entry.path();
        if excluded(&path, excludes) {
            continue;
        }
        let md = match entry.metadata() {
            Ok(m) => m,
            Err(_) => continue,
        };
        use std::os::windows::fs::MetadataExt;
        if !safety::can_delete_with(&path, md.file_attributes(), md.modified().ok(), true) {
            continue;
        }
        out.push((path, md.len()));
    }
}

fn run_key(key: &winapp2::FileKey, excludes: &[winapp2::Exclude], cancel: &AtomicBool) -> Vec<(PathBuf, u64)> {
    let ex: Vec<(PathBuf, Option<String>)> = excludes
        .iter()
        .flat_map(|e| {
            resolve_paths(&e.path)
                .into_iter()
                .map(|p| (p, e.pattern.clone()))
                .collect::<Vec<_>>()
        })
        .collect();
    let mut out = Vec::new();
    for dir in resolve_paths(&key.path) {
        if !dir.is_dir() {
            continue;
        }
        walk(&dir, key, &ex, &mut out, 0, cancel);
        if out.len() >= MAX_FILES_PER_JOB || cancel.load(Ordering::Relaxed) {
            break;
        }
    }
    out
}

// ------------------------- analisis -------------------------

pub fn scan(prog: Arc<Progress>) -> Scan {
    let t0 = Instant::now();
    let mut cats = vec![
        Cat {
            name: "Elementos recomendados".into(),
            subs: vec![
                Sub { name: "Elementos de la aplicación".into(), items: Vec::new(), enabled: true, open: true },
                Sub { name: "Elementos del sistema".into(), items: Vec::new(), enabled: true, open: true },
            ],
            items: Vec::new(),
            enabled: true,
            open: true,
        },
        Cat { name: "Otros elementos del sistema".into(), subs: Vec::new(), items: Vec::new(), enabled: true, open: true },
        Cat { name: "Seguimiento de uso del equipo".into(), subs: Vec::new(), items: Vec::new(), enabled: true, open: true },
        Cat { name: "Papelera de reciclaje".into(), subs: Vec::new(), items: Vec::new(), enabled: true, open: true },
    ];
    let mut jobs: Vec<Job> = Vec::new();

    // --- Aplicaciones (Winapp2.ini embebido) ---
    let entries = winapp2::parse(WINAPP2);
    for e in entries.iter() {
        if system_component(&e.name) || browser_private_entry(&e.name) || !winapp2::is_installed(e) {
            continue;
        }
        let item = Item::new(&nice_app_name(&e.name), Ico::Grid);
        let idx = push_item(&mut cats, 0, Some(0), item);
        for fk in &e.files {
            jobs.push(Job { c: 0, s: Some(0), i: idx, key: fk.clone(), excludes: e.excludes.clone() });
        }
    }

    // --- Elementos del sistema ---
    let mut temps: Vec<String> = Vec::new();
    temps.push(std::env::temp_dir().to_string_lossy().to_string());
    temps.push(paths::windows_dir().join("Temp").to_string_lossy().to_string());
    for u in paths::user_profiles() {
        temps.push(u.join("AppData").join("Local").join("Temp").to_string_lossy().to_string());
    }
    add_builtin(&mut cats, &mut jobs, 0, Some(1), "Archivos temporales", Ico::Clock, temps, "*", true, false);

    let mut inet: Vec<String> = Vec::new();
    for u in paths::user_profiles() {
        inet.push(u.join("AppData\\Local\\Microsoft\\Windows\\INetCache").to_string_lossy().to_string());
    }
    add_builtin(&mut cats, &mut jobs, 0, Some(1), "Archivos temporales de Internet", Ico::Monitor, inet, "*", true, false);

    let mut thumbs: Vec<String> = Vec::new();
    for u in paths::user_profiles() {
        thumbs.push(u.join("AppData\\Local\\Microsoft\\Windows\\Explorer").to_string_lossy().to_string());
    }
    add_builtin(
        &mut cats,
        &mut jobs,
        0,
        Some(1),
        "Caché de miniaturas",
        Ico::Grid,
        thumbs,
        "thumbcache_*;iconcache_*",
        false,
        false,
    );

    let mut shaders: Vec<String> = Vec::new();
    for u in paths::user_profiles() {
        let local = u.join("AppData").join("Local");
        shaders.push(local.join("D3DSCache").to_string_lossy().to_string());
        shaders.push(local.join("NVIDIA\\GLCache").to_string_lossy().to_string());
        shaders.push(local.join("NVIDIA\\DXCache").to_string_lossy().to_string());
        shaders.push(local.join("AMD\\DxCache").to_string_lossy().to_string());
    }
    add_builtin(&mut cats, &mut jobs, 0, Some(1), "Caché de sombreadores", Ico::Flame, shaders, "*", true, false);

    // --- Otros elementos ---
    add_builtin(
        &mut cats,
        &mut jobs,
        1,
        None,
        "Archivos de Windows Update",
        Ico::Download,
        vec![paths::windows_dir().join("SoftwareDistribution\\Download").to_string_lossy().to_string()],
        "*",
        true,
        false,
    );
    add_builtin(
        &mut cats,
        &mut jobs,
        1,
        None,
        "Optimización de entrega",
        Ico::Download,
        vec![paths::windows_dir()
            .join("ServiceProfiles\\NetworkService\\AppData\\Local\\Microsoft\\Windows\\DeliveryOptimization\\Cache")
            .to_string_lossy()
            .to_string()],
        "*",
        true,
        false,
    );
    add_builtin(
        &mut cats,
        &mut jobs,
        1,
        None,
        "Informes de errores de Windows",
        Ico::Alert,
        vec![
            paths::local_app_data().join("Microsoft\\Windows\\WER").to_string_lossy().to_string(),
            paths::program_data().join("Microsoft\\Windows\\WER\\ReportArchive").to_string_lossy().to_string(),
            paths::program_data().join("Microsoft\\Windows\\WER\\ReportQueue").to_string_lossy().to_string(),
        ],
        "*",
        true,
        false,
    );

    // --- Seguimientos de uso ---
    let mut recent: Vec<String> = Vec::new();
    for u in paths::user_profiles() {
        recent.push(u.join("AppData\\Roaming\\Microsoft\\Windows\\Recent").to_string_lossy().to_string());
    }
    add_builtin(&mut cats, &mut jobs, 2, None, "Accesos recientes", Ico::Clock, recent, "*", true, false);

    // --- Papelera ---
    let mut bins: Vec<String> = Vec::new();
    for d in crate::core::sysinfo::drives() {
        let root = format!("{}\\$Recycle.Bin", d.letter);
        if Path::new(&root).exists() {
            bins.push(root);
        }
    }
    let idx = push_item(&mut cats, 3, None, {
        let mut it = Item::new("Archivos en la papelera", Ico::Trash);
        it.recycle = true;
        it
    });
    for b in bins {
        jobs.push(Job {
            c: 3,
            s: None,
            i: idx,
            key: winapp2::FileKey {
                path: b,
                patterns: vec!["*".into()],
                recurse: true,
                remove_self: false,
            },
            excludes: Vec::new(),
        });
    }

    prog.total.store(jobs.len(), Ordering::Relaxed);

    // --- Escaneo en paralelo ---
    let results: Vec<Vec<(PathBuf, u64)>> = jobs
        .par_iter()
        .map(|j| {
            let r = run_key(&j.key, &j.excludes, &prog.cancel);
            let bytes: u64 = r.iter().map(|(_, b)| *b).sum();
            prog.bytes.fetch_add(bytes, Ordering::Relaxed);
            prog.files.fetch_add(r.len(), Ordering::Relaxed);
            prog.done.fetch_add(1, Ordering::Relaxed);
            r
        })
        .collect();

    for (j, files) in jobs.iter().zip(results.into_iter()) {
        let bytes: u64 = files.iter().map(|(_, b)| *b).sum();
        let item = match j.s {
            Some(s) => &mut cats[j.c].subs[s].items[j.i],
            None => &mut cats[j.c].items[j.i],
        };
        // Un item puede tener varios FileKey (una entrada de Winapp2 tiene decenas):
        // se ACUMULAN. Antes cada job pisaba a los anteriores y el total salia corto.
        item.bytes += bytes;
        item.files.extend(files);
    }

    // Dedupe: la misma carpeta puede venir de dos fuentes (TEMP del usuario y
    // TEMP del perfil, por ejemplo) y el total se inflaba.
    let dedupe = |items: &mut Vec<Item>| {
        for it in items.iter_mut() {
            it.files.sort();
            it.files.dedup();
            it.bytes = it.files.iter().map(|(_, b)| *b).sum();
        }
    };
    for cat in cats.iter_mut() {
        dedupe(&mut cat.items);
        for sub in cat.subs.iter_mut() {
            dedupe(&mut sub.items);
        }
    }

    // Quitar items sin nada, ordenar apps por peso.
    for cat in cats.iter_mut() {
        cat.items.retain(|i| i.has_any());
        for sub in cat.subs.iter_mut() {
            sub.items.retain(|i| i.has_any());
            sub.items.sort_by(|a, b| b.bytes.cmp(&a.bytes));
        }
        cat.items.sort_by(|a, b| b.bytes.cmp(&a.bytes));
    }

    let total: u64 = cats.iter().flat_map(|c| c.items.iter()).map(|i| i.bytes).sum::<u64>()
        + cats
            .iter()
            .flat_map(|c| c.subs.iter())
            .flat_map(|s| s.items.iter())
            .map(|i| i.bytes)
            .sum::<u64>();

    Scan { cats, total, files: prog.files.load(Ordering::Relaxed), ms: t0.elapsed().as_millis() }
}

pub fn totals(cats: &[Cat]) -> (u64, usize) {
    let mut bytes = 0u64;
    let mut files = 0usize;
    for cat in cats.iter().filter(|c| c.enabled) {
        for it in cat.items.iter().filter(|i| i.enabled) {
            bytes += it.bytes;
            files += it.files.len();
        }
        for sub in cat.subs.iter().filter(|s| s.enabled) {
            for it in sub.items.iter().filter(|i| i.enabled) {
                bytes += it.bytes;
                files += it.files.len();
            }
        }
    }
    (bytes, files)
}

pub fn selected_jobs(cats: &[Cat]) -> (Vec<(PathBuf, u64)>, bool, u64) {
    let mut jobs: Vec<(PathBuf, u64)> = Vec::new();
    let mut recycle = false;
    let mut recycle_bytes = 0u64;
    for cat in cats.iter().filter(|c| c.enabled) {
        for it in cat.items.iter().filter(|i| i.enabled) {
            if it.recycle {
                recycle = true;
                recycle_bytes += it.bytes;
            } else {
                jobs.extend(it.files.iter().cloned());
            }
        }
        for sub in cat.subs.iter().filter(|s| s.enabled) {
            for it in sub.items.iter().filter(|i| i.enabled) {
                if it.recycle {
                    recycle = true;
                    recycle_bytes += it.bytes;
                } else {
                    jobs.extend(it.files.iter().cloned());
                }
            }
        }
    }
    (jobs, recycle, recycle_bytes)
}

pub fn clean(cats: &[Cat], prog: Arc<Progress>) -> CleanResult {
    let (jobs, recycle, bytes) = selected_jobs(cats);
    clean_jobs(jobs, recycle, bytes, prog)
}

pub fn clean_jobs(
    jobs: Vec<(PathBuf, u64)>,
    recycle: bool,
    recycle_bytes: u64,
    prog: Arc<Progress>,
) -> CleanResult {
    let t0 = Instant::now();
    prog.total.store(jobs.len(), Ordering::Relaxed);

    if recycle {
        crate::core::mem::empty_recycle_bin();
    }

    let (bytes, files) = jobs
        .par_iter()
        .map(|(p, size)| {
            if !safety::can_delete_fast(p) {
                return (0u64, 0usize);
            }
            match fs::remove_file(p) {
                Ok(_) => {
                    prog.done.fetch_add(1, Ordering::Relaxed);
                    (*size, 1usize)
                }
                Err(_) => (0, 0),
            }
        })
        .reduce(|| (0, 0), |a, b| (a.0 + b.0, a.1 + b.1));

    CleanResult {
        bytes: bytes + if recycle { recycle_bytes } else { 0 },
        files: files + if recycle { 1 } else { 0 },
        ms: t0.elapsed().as_millis(),
    }
}
