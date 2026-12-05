# vaak

Developer-first, local-first voice dictation built from day one for **Windows 11 + WSL2** (`WezTerm`, `tmux`, `Neovim`, `herdr`, CLI coding agents) alongside everyday Windows apps.

- **Architecture & Status:** `../docs/ARCHITECTURE.md`
- **Design Rules:** `apps/vaak-settings/DESIGN.md`
- **Plugin Seam ADR:** `../docs/06-plugin-seam-adr.md`
- **Hardware baseline:** RTX 4050 6 GB VRAM (CUDA) · ~2.0 GB total disk · $0/mo local default (+ opt-in Groq BYOK via Windows Credential Manager).

## Two-Process Architecture

1. **`vaak.exe` (always-on daemon):** Dictation pipeline (self-healing WASAPI → Whisper Turbo → Tier 0 / contextual plugins / optional LLM → Windows clipboard, action executor, or WSL2 bridge), **Rune** Tally floating pill overlay (CPU-only, zero VRAM), Windows system tray, persistent history, and named-pipe IPC (`\\.\pipe\vaak-ipc`).
2. **`vaak-settings.exe` (on-demand Tauri v2 window):** React + vendored Gesso settings UI opened from the tray and exiting on close, talking to `vaak.exe` over `%APPDATA%\vaak\` TOML files + named-pipe IPC.
3. **`vaak-bridge` (static Linux binary in WSL2):** Spawned over `wsl.exe --stdio` for live `tmux` pane / `/proc` leaf / `git` context and surgical Neovim RPC (`nvim_paste` / atomic `nvim_put`) + `tmux paste-buffer -p`.

## Workspace Layout

- `crates/vaak-core/` — OS-agnostic traits, config/mode router, declarative contextual plugin engine (`plugins.rs`), Tier 0 phonetic/filler fast-path, persistent history, IPC protocol, sidecar + Groq BYOK supervisor.
- `crates/vaak-bridge-proto/` — Shared JSON-RPC wire types for `vaak-bridge`.
- `crates/vaak-bridge/` — Static Linux (`x86_64-unknown-linux-musl`) WSL2/tmux/Neovim bridge.
- `crates/vaak-hud-rune/` — Windows-only Rune Tally floating pill overlay + system tray.
- `crates/vaak-win32/` — Windows adapters (self-healing warm WASAPI, `WH_KEYBOARD_LL`, foreground + UIA focus-safety detector, `Win32ActionExecutor`, `Win+V`-clean clipboard, named-pipe IPC server, WSL bridge client, GDI fallback pill).
- `crates/vaak-cli/` — `vaak.exe` entrypoint (`vaak doctor`, `vaak test-record`, `vaak run`).
- `apps/vaak-settings/` — Standalone Tauri v2 + React + Gesso settings app (`src-tauri/` excluded from root workspace so Rune and Tauri never mix).
- `defaults/` — Starter `config.toml`, `dictionary.toml`, `modes/*.toml`, and `plugins/*.toml` (`youtube.toml`).
- `scripts/` — `fetch-models.ps1` and `fetch-sidecars.ps1` for `%APPDATA%\vaak\`.

## Building (GitHub Actions CI)

Pushing to `main` triggers `.github/workflows/build.yml`, which tests and builds all three binaries as downloadable artifacts:
- `vaak-windows-x64/vaak.exe`
- `vaak-settings-windows-x64/vaak-settings.exe`
- `vaak-bridge-linux-x64/vaak-bridge`
