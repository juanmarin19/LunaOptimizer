//! Lista de procesos seguros de cerrar y cierre ordenado (WM_CLOSE -> Job Object),
//! igual que Microsoft PC Manager.

use crate::core::mem::snapshot;
use crate::win::*;
use std::collections::{HashMap, HashSet};

#[derive(Clone)]
pub struct Proc {
    pub pid: u32,
    pub name: String,
    pub title: String,
    pub ram_mb: u64,
    pub cpu: f32,
}

pub struct Sampler {
    last: HashMap<u32, u64>,
    last_tick: u64,
    cores: f32,
}

impl Sampler {
    pub fn new() -> Self {
        Sampler {
            last: HashMap::new(),
            last_tick: 0,
            cores: std::thread::available_parallelism()
                .map(|n| n.get() as f32)
                .unwrap_or(1.0),
        }
    }

    pub fn sample(&mut self, show_all: bool) -> Vec<Proc> {
        let now = unsafe { GetTickCount64() };
        let elapsed = if self.last_tick == 0 {
            0
        } else {
            now.saturating_sub(self.last_tick)
        };
        let wins = windows_map();
        let me = std::process::id();
        let mut out: Vec<Proc> = Vec::new();
        let mut next: HashMap<u32, u64> = HashMap::new();

        for (pid, name, _ppid) in snapshot() {
            if pid == 0 || pid == 4 || pid == me {
                continue;
            }
            if name.eq_ignore_ascii_case("LunaOptimizer.exe") || name.to_lowercase().starts_with("lunaoptimizer") {
                continue;
            }
            let title = wins.get(&pid).cloned().unwrap_or_default();
            if !show_all && title.is_empty() {
                continue;
            }
            let (ram_mb, ticks) = match proc_stats(pid) {
                Some(v) => v,
                None => continue,
            };
            next.insert(pid, ticks);
            let cpu = match self.last.get(&pid) {
                Some(prev) if elapsed > 0 && ticks >= *prev => {
                    let delta = ticks - prev;
                    (delta as f64 * 100.0 / (elapsed as f64 * 10_000.0) / self.cores as f64) as f32
                }
                _ => 0.0,
            };
            // Los procesos sin ventana y minusculos son ruido de fondo.
            if !show_all && ram_mb < 8 {
                continue;
            }
            out.push(Proc {
                pid,
                name: friendly(&name),
                title,
                ram_mb,
                cpu: cpu.min(100.0),
            });
        }

        self.last = next;
        self.last_tick = now;
        out.sort_by(|a, b| b.ram_mb.cmp(&a.ram_mb));
        out
    }
}

fn friendly(name: &str) -> String {
    let n = name.strip_suffix(".exe").unwrap_or(name);
    if n.is_empty() {
        name.to_string()
    } else {
        n.to_string()
    }
}

fn proc_stats(pid: u32) -> Option<(u64, u64)> {
    unsafe {
        let h = OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_QUERY_INFORMATION | PROCESS_VM_READ | SYNCHRONIZE,
            0,
            pid,
        );
        if h == 0 {
            return None;
        }
        let mut ram_mb = 0u64;
        if let Some(f) = process_memory_info() {
            let mut pmc: PROCESS_MEMORY_COUNTERS = std::mem::zeroed();
            pmc.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
            if f(h, &mut pmc, pmc.cb) != 0 {
                ram_mb = pmc.WorkingSetSize as u64 / (1024 * 1024);
            }
        }
        let mut c: FILETIME = std::mem::zeroed();
        let mut e: FILETIME = std::mem::zeroed();
        let mut k: FILETIME = std::mem::zeroed();
        let mut u: FILETIME = std::mem::zeroed();
        let mut ticks = 0u64;
        if GetProcessTimes(h, &mut c, &mut e, &mut k, &mut u) != 0 {
            let kt = ((k.high as u64) << 32) | k.low as u64;
            let ut = ((u.high as u64) << 32) | u.low as u64;
            ticks = kt + ut;
        }
        CloseHandle(h);
        Some((ram_mb, ticks))
    }
}

unsafe extern "system" fn enum_windows_cb(hwnd: HWND, lp: LPARAM) -> BOOL {
    let map = &mut *(lp as *mut HashMap<u32, String>);
    if IsWindowVisible(hwnd) != 0 {
        let len = GetWindowTextLengthW(hwnd);
        if len > 0 {
            let mut buf = vec![0u16; len as usize + 1];
            let got = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
            if got > 0 {
                let mut pid = 0u32;
                GetWindowThreadProcessId(hwnd, &mut pid);
                if pid != 0 {
                    let title = from_wide(&buf);
                    map.entry(pid).or_insert(title);
                }
            }
        }
    }
    TRUE
}

pub fn windows_map() -> HashMap<u32, String> {
    let mut map: HashMap<u32, String> = HashMap::new();
    unsafe {
        EnumWindows(Some(enum_windows_cb), &mut map as *mut _ as LPARAM);
    }
    map
}

unsafe extern "system" fn post_close_cb(hwnd: HWND, lp: LPARAM) -> BOOL {
    let set = &*(lp as *const HashSet<u32>);
    let mut pid = 0u32;
    GetWindowThreadProcessId(hwnd, &mut pid);
    if set.contains(&pid) {
        PostMessageW(hwnd, WM_CLOSE, 0, 0);
    }
    TRUE
}

fn alive(pid: u32) -> bool {
    unsafe {
        let h = OpenProcess(SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h == 0 {
            return false;
        }
        let r = WaitForSingleObject(h, 0);
        CloseHandle(h);
        r == WAIT_TIMEOUT
    }
}

/// Cierra una app: primero pide guardar (WM_CLOSE), espera 1,5 s y si sigue viva
/// mata el arbol completo con un Job Object (sin dejar hijos huerfanos).
pub fn close_app(pid: u32) -> bool {
    let snap = snapshot();
    let mut pids: Vec<u32> = vec![pid];
    // Arbol de descendientes (hasta 4 niveles: Chrome/Discord anidan poco).
    for _ in 0..4 {
        let current: HashSet<u32> = pids.iter().copied().collect();
        for (p, _name, ppid) in &snap {
            if current.contains(ppid) && !pids.contains(p) {
                pids.push(*p);
            }
        }
    }
    let set: HashSet<u32> = pids.iter().copied().collect();
    unsafe {
        EnumWindows(Some(post_close_cb), &set as *const _ as LPARAM);
    }
    for _ in 0..30 {
        if !alive(pid) {
            return true;
        }
        unsafe { Sleep(50) };
    }
    unsafe {
        let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if job == 0 {
            return false;
        }
        for p in &pids {
            let h = OpenProcess(PROCESS_TERMINATE | PROCESS_SET_QUOTA, 0, *p);
            if h != 0 {
                AssignProcessToJobObject(job, h);
                CloseHandle(h);
            }
        }
        let ok = TerminateJobObject(job, 0) != 0;
        CloseHandle(job);
        ok
    }
}
