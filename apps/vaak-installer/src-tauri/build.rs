use std::env;
use std::fs;
use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-env-changed=VAAK_PAYLOAD_ZIP");
    println!("cargo:rerun-if-env-changed=VAAK_VERSION");

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR not set"));
    let dst = out_dir.join("payload.zip");

    if let Ok(src) = env::var("VAAK_PAYLOAD_ZIP") {
        let src_path = PathBuf::from(&src);
        println!("cargo:rerun-if-changed={}", src_path.display());
        fs::copy(&src_path, &dst).unwrap_or_else(|e| {
            panic!(
                "Failed to copy VAAK_PAYLOAD_ZIP from {} to {}: {}",
                src_path.display(),
                dst.display(),
                e
            )
        });
    } else {
        // Empty stub so cargo check / local dev compiles without a packaged zip.
        fs::write(&dst, b"").expect("failed writing empty payload stub");
    }

    tauri_build::build();
}
