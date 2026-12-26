/// Il manifest serve anche alle prove: senza i controlli comuni 6 Windows non carica un exe che usa TaskDialogIndirect.
fn main() {
    println!("cargo:rerun-if-changed=app.manifest");
    let f = std::path::Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("app.manifest");
    println!("cargo:rustc-link-arg=/MANIFEST:EMBED");
    println!("cargo:rustc-link-arg=/MANIFESTINPUT:{}", f.display());
}
