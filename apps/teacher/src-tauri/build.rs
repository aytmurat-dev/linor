use tauri_build::{AppManifest, Attributes};

/// The commands become permissions, so that a window gets only its own (`capabilities`). The list
/// is the one of `generate_handler!`.
fn main() {
    println!("cargo:rerun-if-changed=src/main.rs");
    let main = std::fs::read_to_string("src/main.rs").expect("src/main.rs");
    let names: Vec<&'static str> = main
        .lines()
        .filter_map(|l| l.trim().strip_prefix("commands::")?.strip_suffix(','))
        .map(|name| &*name.to_owned().leak())
        .collect();
    let manifest = AppManifest::new().commands(names.leak());
    tauri_build::try_build(Attributes::new().app_manifest(manifest)).expect("tauri build");
}
