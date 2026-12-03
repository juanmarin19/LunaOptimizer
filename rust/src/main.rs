#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod core;
mod theme;
mod tray;
mod ui;
mod views;
mod win;

/// Los modos CLI escriben a consola (si la hay) y al log, porque el exe de
/// release no tiene consola propia.
fn emit(s: &str) {
    print!("{}", s);
    core::log(s.trim_end());
}

/// Si el manifiesto no logro elevar el proceso (o el usuario lo abrio sin
/// permisos), se relanza con "runas" para que todo funcione igual.
fn ensure_elevated() -> bool {
    if core::paths::is_elevated() {
        return true;
    }
    let exe = core::paths::exe_path();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let params = args
        .iter()
        .map(|a| format!("\"{}\"", a))
        .collect::<Vec<_>>()
        .join(" ");
    let wexe = win::wide(&exe.to_string_lossy());
    let wparams = win::wide(&params);
    let wrunas = win::wide("runas");
    let r = unsafe {
        win::ShellExecuteW(
            0,
            wrunas.as_ptr(),
            wexe.as_ptr(),
            if params.is_empty() { std::ptr::null() } else { wparams.as_ptr() },
            std::ptr::null(),
            1,
        )
    };
    r as isize > 32
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let hidden_arg = args.iter().any(|a| a == "--tray");

    if args.iter().any(|a| a == "--scan") {
        let prog = std::sync::Arc::new(core::clean::Progress::default());
        let t0 = std::time::Instant::now();
        let scan = core::clean::scan(prog);
        let mut out = format!(
            "TOTAL {} en {} archivos · escaneo {} ms (pared {} ms)\n",
            core::fmt_bytes(scan.total),
            scan.files,
            scan.ms,
            t0.elapsed().as_millis()
        );
        for c in &scan.cats {
            let mut bytes = 0u64;
            let mut n = 0usize;
            for i in &c.items {
                bytes += i.bytes;
                n += i.files.len();
            }
            for s in &c.subs {
                for i in &s.items {
                    bytes += i.bytes;
                    n += i.files.len();
                }
            }
            out.push_str(&format!("  [{}] {} · {} archivos\n", c.name, core::fmt_bytes(bytes), n));
            for s in &c.subs {
                for i in &s.items {
                    out.push_str(&format!("     - {:<42} {}\n", i.name, core::fmt_bytes(i.bytes)));
                }
                out.push_str(&format!("     -- {}\n", s.name));
            }
            for i in &c.items {
                out.push_str(&format!("     - {:<42} {}\n", i.name, core::fmt_bytes(i.bytes)));
            }
        }
        emit(&out);
        return;
    }

    if args.iter().any(|a| a == "--boost") {
        let before = core::mem::stat();
        let t0 = std::time::Instant::now();
        let r = core::mem::boost();
        let mut out = format!(
            "boost: {} ms (pared {}) · recortados {} · libre {} -> {} MB (ganado {} MB) · privilegio={}\n",
            r.ms,
            t0.elapsed().as_millis(),
            r.trimmed,
            before.free_mb,
            before.free_mb as i64 + r.gained_mb,
            r.gained_mb,
            r.priv_ok
        );
        for (name, ok, st, ms) in &r.stages {
            out.push_str(&format!("  {}: ok={} status={:#x} {} ms\n", name, ok, st, ms));
        }
        emit(&out);
        return;
    }

    if args.iter().any(|a| a == "--clean") {
        let prog = std::sync::Arc::new(core::clean::Progress::default());
        let scan = core::clean::scan(prog);
        let filter = args
            .iter()
            .position(|a| a == "--filter")
            .and_then(|i| args.get(i + 1))
            .map(|s| s.to_lowercase());
        let (mut jobs, mut recycle, mut rbytes) = core::clean::selected_jobs(&scan.cats);
        if let Some(f) = &filter {
            jobs.retain(|(p, _)| p.to_string_lossy().to_lowercase().contains(f.as_str()));
            recycle = false;
            rbytes = 0;
        }
        let prog2 = std::sync::Arc::new(core::clean::Progress::default());
        let r = core::clean::clean_jobs(jobs, recycle, rbytes, prog2);
        emit(&format!(
            "detectado {} · limpiado {} en {} archivos ({} ms)\n",
            core::fmt_bytes(scan.total),
            core::fmt_bytes(r.bytes),
            r.files,
            r.ms
        ));
        return;
    }

    if !ensure_elevated() {
        return;
    }

    if !tray::single_instance() {
        tray::signal_show();
        return;
    }

    let settings = core::settings::load();
    let start_hidden = hidden_arg || settings.start_minimized;
    let tab = args
        .iter()
        .position(|a| a == "--tab")
        .and_then(|i| args.get(i + 1))
        .cloned();

    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([456.0, 664.0])
            .with_min_inner_size([456.0, 664.0])
            .with_max_inner_size([456.0, 664.0])
            .with_resizable(false)
            .with_decorations(false)
            .with_transparent(false)
            .with_visible(!start_hidden)
            .with_title("LunaOptimizer"),
        centered: true,
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };

    let result = eframe::run_native(
        "LunaOptimizer",
        opts,
        Box::new(move |cc| Ok(Box::new(app::App::new(cc, settings, tab.clone())))),
    );

    if let Err(e) = result {
        unsafe {
            let msg = win::wide(&format!("No se pudo abrir la ventana:\n{}", e));
            let cap = win::wide("LunaOptimizer");
            win::MessageBoxW(0, msg.as_ptr(), cap.as_ptr(), 0x10);
        }
    }
}
