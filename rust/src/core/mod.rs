pub mod clean;
pub mod mem;
pub mod paths;
pub mod procs;
pub mod safety;
pub mod settings;
pub mod sysinfo;
pub mod winapp2;

/// "833MB", "7,0GB": formato compacto de PC Manager (coma decimal, es-AR).
pub fn fmt_bytes(b: u64) -> String {
    if b < 512 {
        return "0KB".to_string();
    }
    let kb = b as f64 / 1024.0;
    if kb < 1024.0 {
        return if kb < 10.0 {
            format!("{:.1}KB", kb)
        } else {
            format!("{:.0}KB", kb)
        };
    }
    let mb = kb / 1024.0;
    if mb < 1024.0 {
        return if mb < 10.0 {
            format!("{:.1}MB", mb).replace('.', ",")
        } else {
            format!("{:.0}MB", mb)
        };
    }
    format!("{:.1}GB", mb / 1024.0).replace('.', ",")
}

/// "1,2 GB" con espacio, para tarjetas de estado.
pub fn fmt_bytes_sp(b: u64) -> String {
    let s = fmt_bytes(b);
    if let Some(pos) = s.find(|c: char| c.is_alphabetic()) {
        format!("{} {}", &s[..pos], &s[pos..])
    } else {
        s
    }
}

/// Log minimo en %LOCALAPPDATA%\LunaOptimizer\luna.log (diagnostico).
pub fn log(msg: &str) {
    let dir = paths::data_dir();
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("luna.log")) {
        use std::io::Write;
        let _ = writeln!(f, "{}", msg);
    }
}
