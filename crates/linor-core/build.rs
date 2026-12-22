use std::time::{SystemTime, UNIX_EPOCH};

fn main() {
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
