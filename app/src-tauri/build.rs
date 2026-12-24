use std::path::PathBuf;
use std::process::Command;

/// Compila la barra di stato (stato/), che lib.rs include nell'exe. In una cartella sua: quella del launcher è occupata da questa compilazione.
fn stato() {
    for f in ["stato/src/main.rs", "stato/Cargo.toml", "stato/Cargo.lock"] {
        println!("cargo:rerun-if-changed={f}");
    }
    let out = PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    let target = out.join("stato");
    // senza vcruntime140.dll, che su un PC appena installato può mancare; il resto è di pacchetto.mjs
    let mut flags = std::env::var("CARGO_ENCODED_RUSTFLAGS").unwrap_or_default();
    if !flags.is_empty() {
        flags.push('\x1f');
    }
    flags.push_str("-Ctarget-feature=+crt-static");
    let ok = Command::new(std::env::var_os("CARGO").unwrap())
        .args(["build", "--release", "--locked", "--manifest-path", "stato/Cargo.toml", "--target-dir"])
        .arg(&target)
        .env("CARGO_ENCODED_RUSTFLAGS", flags)
        .status()
        .is_ok_and(|s| s.success());
    assert!(ok, "claude-stato non compilato");
    std::fs::copy(target.join("release").join("claude-stato.exe"), out.join("claude-stato.exe")).unwrap();
}

fn main() {
    stato();
    tauri_build::build()
}
