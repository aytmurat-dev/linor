use std::time::{SystemTime, UNIX_EPOCH};

fn main() {
    // A package of another commit gets its own time.
    println!("cargo:rerun-if-changed=src");
    println!("cargo:rerun-if-env-changed=LINOR_COMMIT");
    let ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock is before 1970")
        .as_millis();
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR"));
    std::fs::write(
        out.join("build_time.rs"),
        format!("pub const BUILD_TIME_MS: i64 = {ms};\n"),
    )
    .expect("write build_time.rs");
}
