//! Puts the payload named by `LINOR_PAYLOAD` where the program can include it.
//! Without the variable the program is built with an empty payload.

use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-env-changed=LINOR_PAYLOAD");
    let out = PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR")).join("payload.zip");
    if let Some(payload) = std::env::var_os("LINOR_PAYLOAD").filter(|p| !p.is_empty()) {
        let payload = PathBuf::from(payload);
        println!("cargo:rerun-if-changed={}", payload.display());
        std::fs::copy(&payload, &out).expect("LINOR_PAYLOAD cannot be read");
    } else {
        std::fs::write(&out, []).expect("cannot write the empty payload");
    }
}
