fn main() {
    println!("cargo:rerun-if-env-changed=VAAK_VERSION");
    tauri_build::build();
}
