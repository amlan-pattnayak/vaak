fn main() {
    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os == "linux" {
        // Allow `vaak-stt-onnx` to load `libonnxruntime.so*` placed alongside the binary.
        println!("cargo:rustc-link-arg=-Wl,-rpath,$ORIGIN");
    }
}
