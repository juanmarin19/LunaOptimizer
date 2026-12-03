//! Compila el icono y el manifiesto (admin/DPI) dentro del .exe.
//! Se hace a mano con windres/rc.exe para que los errores se vean: winres 0.1
//! fallaba en silencio con MinGW y el exe quedaba sin manifiesto.

use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=assets/LunaOptimizer.ico");
    println!("cargo:rerun-if-changed=app.manifest");
    println!("cargo:rerun-if-changed=app-dev.manifest");
    println!("cargo:rerun-if-env-changed=LUNA_INVOKER");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());

    // En debug (o con LUNA_INVOKER=1) el exe no pide administrador, para poder
    // probarlo sin UAC. Release usa el manifiesto con requireAdministrator.
    let dev = env::var("PROFILE").map(|p| p == "debug").unwrap_or(false)
        || env::var("LUNA_INVOKER").is_ok();
    let manifest = manifest_dir.join(if dev {
        "app-dev.manifest"
    } else {
        "app.manifest"
    });
    let icon = manifest_dir.join("assets/LunaOptimizer.ico");

    let rc_path = out.join("luna.rc");
    // En un .rc la barra invertida es escape (\r, \n): hay que duplicarla o
    // windres corta la ruta ("...\\rust\\assets" -> "...rustssets").
    let esc = |p: &PathBuf| p.display().to_string().replace('\\', "\\\\");
    let rc = format!("1 ICON \"{}\"\n1 24 \"{}\"\n", esc(&icon), esc(&manifest));
    fs::write(&rc_path, rc).expect("no se pudo escribir el .rc");

    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();

    if target_env == "msvc" {
        let obj = out.join("luna_res.res");
        match Command::new("rc")
            .args(["/nologo", "/fo"])
            .arg(&obj)
            .arg(&rc_path)
            .status()
        {
            Ok(s) if s.success() => {}
            Ok(s) => panic!("rc.exe fallo con {s}"),
            Err(e) => panic!("no se encontro rc.exe: {e}"),
        }
        println!("cargo:rustc-link-arg={}", obj.display());
        return;
    }

    let obj = out.join("luna_res.o");
    match Command::new("windres")
        .arg("-I")
        .arg(&manifest_dir)
        .arg(&rc_path)
        .arg("-o")
        .arg(&obj)
        .status()
    {
        Ok(s) if s.success() => {}
        Ok(s) => panic!("windres fallo con {s}"),
        Err(e) => panic!("no se encontro windres en el PATH: {e}"),
    }

    // El .o se pasa directo al linker: dentro de un .a no se enlazaria porque
    // un recurso no exporta simbolos.
    println!("cargo:rustc-link-arg={}", obj.display());
}
