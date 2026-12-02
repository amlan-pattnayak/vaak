# vaak

Developer-first, local-first voice dictation built from day one for **Windows 11 + WSL2** (`WezTerm`, `tmux`, `Neovim`, `herdr`, CLI coding agents) alongside everyday Windows apps.

- **Spec:** `../SPEC.md`
- **Hardware baseline:** RTX 4050 6 GB VRAM (CUDA) · ~2.0 GB total disk · ~2.7 GB resident VRAM · $0/mo local default (+ opt-in Groq BYOK).

## Workspace Layout

- `crates/vaak-core/` — OS-agnostic traits, config/mode router, Tier 0 phonetic/filler fast-path, ring buffers, pipeline state machine.
- `crates/vaak-bridge-proto/` — Shared JSON-RPC wire types for the Phase 2 WSL2 `vaak-bridge`.
- `crates/vaak-win32/` — Windows platform adapters (WASAPI, `WH_KEYBOARD_LL`, Win32 foreground detector, `Win+V`-clean clipboard injector with `Ctrl+Shift+V` for terminals).
- `crates/vaak-cli/` — `vaak` CLI (`vaak doctor`).
- `apps/vaak-desktop/` — Minimal Tauri v2 non-focus-stealing floating pill overlay.
- `defaults/` — Starter `config.toml`, `dictionary.toml`, and `modes/*.toml`.
- `scripts/fetch-models.ps1` — Seeds `%APPDATA%\vaak\` and downloads Whisper Turbo Q5_0, Qwen3-1.7B Q4_K_M, and Silero VAD v5.

## Windows Quickstart (Recommended on Windows NTFS)

For fast MSVC builds, copy or clone this repo onto your Windows filesystem (e.g., `C:\Users\<you>\projects\vaak`):

1. **Install Rust (Windows MSVC toolchain):**
   ```powershell
   winget install Rustlang.Rustup
   ```
   *(Ensure Visual Studio C++ Build Tools are installed when prompted.)*

2. **Seed config & download local models (~1.8 GB):**
   ```powershell
   powershell -ExecutionPolicy Bypass -File .\scripts\fetch-models.ps1
   ```

3. **Run unit tests & diagnostics:**
   ```powershell
   cargo test --workspace
   cargo run --bin vaak -- doctor
   ```
