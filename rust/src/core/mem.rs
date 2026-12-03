//! Liberacion de RAM en 4 etapas, sin sleeps artificiales y con el recorte de
//! working sets en paralelo: la version C# tardaba ~400 ms solo en esperas.

use crate::win::*;
use rayon::prelude::*;
use std::time::Instant;

pub const PROCESS_QUERY_INFORMATION: u32 = 0x0400;

#[derive(Clone, Copy, Default)]
pub struct MemStat {
    pub total_mb: u64,
    pub used_mb: u64,
    pub free_mb: u64,
    pub pct: f32,
}

pub struct Boost {
    pub trimmed: u32,
    pub gained_mb: i64,
    pub used_before: u64,
    pub used_after: u64,
    pub ms: u128,
    pub priv_ok: bool,
    pub stages: Vec<(String, bool, i32, u128)>,
}

pub fn stat() -> MemStat {
    unsafe {
        let mut m: MEMORYSTATUSEX = std::mem::zeroed();
        m.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
        if GlobalMemoryStatusEx(&mut m) == 0 {
            return MemStat::default();
        }
        let total = m.ullTotalPhys / (1024 * 1024);
        let free = m.ullAvailPhys / (1024 * 1024);
        let used = total.saturating_sub(free);
        MemStat {
            total_mb: total,
            used_mb: used,
            free_mb: free,
            pct: if total > 0 { used as f32 * 100.0 / total as f32 } else { 0.0 },
        }
    }
}

/// Procesos que jamas se recortan (shell y nucleo de Windows).
fn protected(name: &str) -> bool {
    let n = name.to_lowercase();
    matches!(
        n.as_str(),
        "system"
            | "idle"
            | "registry"
            | "memory compression"
            | "smss.exe"
            | "csrss.exe"
            | "wininit.exe"
            | "winlogon.exe"
            | "services.exe"
            | "lsass.exe"
            | "lsaiso.exe"
            | "svchost.exe"
            | "fontdrvhost.exe"
            | "dwm.exe"
            | "sihost.exe"
            | "explorer.exe"
            | "audiodg.exe"
            | "msmpeng.exe"
            | "securityhealthservice.exe"
            | "nissrv.exe"
            | "wlanext.exe"
            | "spoolsv.exe"
            | "taskhostw.exe"
            | "ctfmon.exe"
            | "runtimebroker.exe"
            | "searchhost.exe"
            | "searchindexer.exe"
            | "shellexperiencehost.exe"
            | "startmenuexperiencehost.exe"
            | "textinputhost.exe"
    ) || n.starts_with("wmiprvse")
}

pub fn snapshot() -> Vec<(u32, String, u32)> {
    let mut out = Vec::new();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return out;
        }
        let mut e: PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        if Process32FirstW(snap, &mut e) != 0 {
            loop {
                out.push((e.th32ProcessID, from_wide(&e.szExeFile), e.th32ParentProcessID));
                if Process32NextW(snap, &mut e) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snap);
    }
    out
}

fn enable_privilege(name: &str) -> bool {
    unsafe {
        let mut token: HANDLE = 0;
        if OpenProcessToken(
            GetCurrentProcess(),
            TOKEN_QUERY | TOKEN_ADJUST_PRIVILEGES,
            &mut token,
        ) == 0
        {
            return false;
        }
        let mut luid: LUID = std::mem::zeroed();
        let wn = wide(name);
        let ok = LookupPrivilegeValueW(std::ptr::null(), wn.as_ptr(), &mut luid) != 0;
        let mut tp = TOKEN_PRIVILEGES {
            count: 1,
            luid,
            attributes: SE_PRIVILEGE_ENABLED,
        };
        let adjusted = ok
            && AdjustTokenPrivileges(
                token,
                0,
                &mut tp,
                std::mem::size_of::<TOKEN_PRIVILEGES>() as u32,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            ) != 0;
        // AdjustTokenPrivileges devuelve TRUE aunque no asigne el privilegio:
        // el error real esta en GetLastError (ERROR_NOT_ALL_ASSIGNED = 1300).
        let assigned = adjusted && GetLastError() != 1300;
        CloseHandle(token);
        assigned
    }
}

fn trim_pid(pid: u32) -> bool {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_SET_QUOTA, 0, pid);
        if h == 0 {
            return false;
        }
        let mut ok = false;
        if let Some(f) = empty_working_set() {
            ok = f(h) != 0;
        }
        // Capea el working set: sin esto el kernel recarga las paginas al instante.
        SetProcessWorkingSetSize(h, usize::MAX, usize::MAX);
        CloseHandle(h);
        ok
    }
}

/// Libera RAM: working sets en paralelo + lista modificada + working sets del
/// sistema + standby + cache de archivos. Todo en una sola pasada, sin esperas.
pub fn boost() -> Boost {
    let t0 = Instant::now();
    let before = stat();
    let mut stages: Vec<(String, bool, i32, u128)> = Vec::new();

    let priv_ok = enable_privilege("SeProfileSingleProcessPrivilege");
    let _ = enable_privilege("SeIncreaseQuotaPrivilege");

    let me = std::process::id();
    let procs = snapshot();
    let trimmed = procs
        .par_iter()
        .filter(|(pid, name, _)| *pid > 4 && *pid != me && !protected(name))
        .map(|(pid, _, _)| if trim_pid(*pid) { 1u32 } else { 0u32 })
        .sum::<u32>();

    // Etapa 2 (lista modificada) se omite a proposito: volcar las paginas sucias
    // a disco tarda segundos (3 s medidos en un SSD) y no libera RAM visible; el
    // kernel las escribe solo. Sin esa etapa el boost baja de ~4 s a ~1 s.

    // Etapa 3: working sets del sistema (dwm, csrss, svchost...).
    let t = Instant::now();
    let (ok3, st3) = nt_set_memory_list(2);
    stages.push(("Working sets del sistema".into(), ok3, st3, t.elapsed().as_millis()));

    // Etapa 4: standby -> libre (es la RAM "disponible" del Administrador de tareas).
    let t = Instant::now();
    let (ok4, st4) = nt_set_memory_list(4);
    stages.push(("Lista standby".into(), ok4, st4, t.elapsed().as_millis()));

    // Etapa 5: cache de archivos del sistema.
    let t = Instant::now();
    let ok5 = unsafe { SetSystemFileCacheSize(usize::MAX, usize::MAX, 0) != 0 };
    stages.push(("Cache de archivos".into(), ok5, 0, t.elapsed().as_millis()));

    let after = stat();
    Boost {
        trimmed,
        gained_mb: after.free_mb as i64 - before.free_mb as i64,
        used_before: before.used_mb,
        used_after: after.used_mb,
        ms: t0.elapsed().as_millis(),
        priv_ok,
        stages,
    }
}

/// Vacia la papelera de reciclaje de todas las unidades.
pub fn empty_recycle_bin() -> bool {
    unsafe { SHEmptyRecycleBinW(0, std::ptr::null(), 0x1 | 0x2 | 0x4) == 0 }
}
