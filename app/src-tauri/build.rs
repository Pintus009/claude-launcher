use std::path::PathBuf;
use std::process::Command;

/// Compila un programma a parte (la barra in stato/, il controllo del PC in schermo/), che lib.rs include nell'exe. In una cartella sua:
/// quella del launcher è occupata da questa compilazione.
fn programma(dir: &str, exe: &str) {
    for f in ["src", "build.rs", "app.manifest", "Cargo.toml", "Cargo.lock"].iter().map(|f| format!("{dir}/{f}")).filter(|f| std::path::Path::new(f).exists()) {
        println!("cargo:rerun-if-changed={f}");
    }
    let out = PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    let target = out.join(dir);
    // senza vcruntime140.dll, che su un PC appena installato può mancare; il resto è di pacchetto.mjs
    let mut flags = std::env::var("CARGO_ENCODED_RUSTFLAGS").unwrap_or_default();
    if !flags.is_empty() {
        flags.push('\x1f');
    }
    flags.push_str("-Ctarget-feature=+crt-static");
    let ok = Command::new(std::env::var_os("CARGO").unwrap())
        .args(["build", "--release", "--locked", "--manifest-path", &format!("{dir}/Cargo.toml"), "--target-dir"])
        .arg(&target)
        .env("CARGO_ENCODED_RUSTFLAGS", flags)
        .status()
        .is_ok_and(|s| s.success());
    assert!(ok, "{exe} non compilato");
    std::fs::copy(target.join("release").join(exe), out.join(exe)).unwrap();
}

/// Elenco dei file di configurazione/ (la configurazione personale, preparata da scripts/configurazione.mjs), che prepara.rs include nell'exe.
/// Vuoto se la cartella non c'è o con SENZA_CONFIGURAZIONE=1, come fa pubblica.mjs: il setup pubblico non la contiene mai.
fn configurazione() {
    println!("cargo:rerun-if-env-changed=SENZA_CONFIGURAZIONE");
    let dir = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap()).join("..").join("..").join("configurazione");
    println!("cargo:rerun-if-changed={}", dir.display());
    let mut files = vec![];
    if std::env::var_os("SENZA_CONFIGURAZIONE").is_none() {
        let mut todo = vec![dir.clone()];
        while let Some(d) = todo.pop() {
            for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
                let p = e.path();
                if p.is_dir() {
                    todo.push(p);
                } else {
                    println!("cargo:rerun-if-changed={}", p.display());
                    files.push((p.strip_prefix(&dir).unwrap().to_string_lossy().replace('\\', "/"), p));
                }
            }
        }
    }
    files.sort();
    let rows: String = files.iter().map(|(n, p)| format!("    ({n:?}, include_bytes!({:?})),\n", p.to_string_lossy())).collect();
    let out = PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("configurazione.rs");
    std::fs::write(out, format!("static CONFIG: [(&str, &[u8]); {}] = [\n{rows}];\n", files.len())).unwrap();
}

fn main() {
    programma("stato", "claude-stato.exe");
    programma("schermo", "claude-schermo.exe");
    configurazione();
    tauri_build::build()
}
