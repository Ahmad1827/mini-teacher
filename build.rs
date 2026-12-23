// Gives the Windows exe its icon.
use std::{env, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    if env::var("CARGO_CFG_WINDOWS").is_err() {
        return;
    }
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    std::fs::write(out.join("app.rc"), "1 ICON \"assets/icon.ico\"\n").unwrap();
    let tool = if env::var("HOST").unwrap().contains("windows") { "windres" } else { "x86_64-w64-mingw32-windres" };
    let ok = Command::new(tool).arg(out.join("app.rc")).arg(out.join("app.o")).status().is_ok_and(|s| s.success());
    if ok {
        println!("cargo:rustc-link-arg-bins={}", out.join("app.o").display());
    } else {
        println!("cargo:warning=windres is missing, building without an icon");
    }
}
