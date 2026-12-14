# Contributing to vaak

Thanks for your interest in contributing to **vaak**! Whether you want to fix a bug, add a voice-action plugin pack, improve language/STT support, or refine Windows and Linux desktop integrations, contributions are welcome.

## Project Layout

- `crates/vaak-core/` — OS-agnostic pipeline, config/mode router, Tier-0 dictionary, plugin engine, history, shared sound/IPC/WAV utilities, and STT/LLM clients.
- `crates/vaak-win32/` — Windows adapters (WASAPI, global hotkey hook, UIA focus safety, clipboard, named-pipe IPC, Credential Manager).
- `crates/vaak-linux/` — Native Linux adapters (`cpal` audio, `evdev`/X11 global hotkeys, Hyprland/Sway/i3/X11 context, Wayland/X11 clipboard & actions, Unix-socket IPC, in-process terminal bridge).
- `crates/vaak-hud-rune/` — CPU-only Rune floating pill overlay and system tray (Windows + Linux).
- `crates/vaak-cli/` — Always-on `vaak` daemon (`vaak run`, `vaak doctor`, `vaak test-record`).
- `crates/vaak-stt-onnx/` — Local CPU INT8 ONNX STT HTTP sidecar (Parakeet v3, IndicConformer 600M, SenseVoice Small on Windows + Linux).
- `crates/vaak-bridge/` & `crates/vaak-bridge-proto/` — `herdr` / `tmux` / `Zellij` / `Neovim` integration library (in-process on Linux, static `musl` binary for WSL2).
- `apps/vaak-settings/` — Tauri v2 + React 19 settings app and First-Run Welcome (Windows + Linux, excluded from root workspace).
- `apps/vaak-installer/` — Custom Tally Windows installer (`vaak-setup-x64.exe`).
- `scripts/install.sh` — SHA-256 verified per-user Linux installer.
- `defaults/` — Shipped `config.toml`, `dictionary.toml`, `modes/*.toml`, and `plugins/*.toml`.

See [`docs/TECHNICAL_ARCHITECTURE.md`](docs/TECHNICAL_ARCHITECTURE.md) and [`docs/HANDOFF.md`](docs/HANDOFF.md) for architecture details and invariants.

## Development Workflow

### Frontend (`apps/vaak-settings`)
```bash
pnpm --dir apps/vaak-settings install
pnpm --dir apps/vaak-settings dev    # browser dev mode with mock scenarios (?s=ok)
pnpm --dir apps/vaak-settings build  # TypeScript check + production bundle
```
Please follow [`apps/vaak-settings/DESIGN.md`](apps/vaak-settings/DESIGN.md) when modifying UI components or styles.

### Rust Crates
```bash
# OS-agnostic core, bridge & Linux adapter tests (Linux)
cargo test -p vaak-core -p vaak-bridge-proto -p vaak-bridge -p vaak-linux

# Windows daemon & ONNX sidecar tests (Windows)
cargo test -p vaak-core -p vaak-bridge-proto -p vaak-win32
cargo test -p vaak-stt-onnx
```

## Contributing Plugin Packs (`defaults/plugins/*.toml`)
Declarative voice-action packs are plain TOML files. Keep these safety rules in mind:
- Set `allow_in_editable = false` for single-key shortcuts so normal dictation inside text boxes is never interrupted.
- Only set `auto_submit = true` on `safety = "read_only"` actions.
- Add unit tests in `crates/vaak-core/src/plugins.rs` covering trigger matching and edge cases.

## Pull Requests
1. Create a focused branch off `main`.
2. Run local checks (`pnpm --dir apps/vaak-settings build` and/or `cargo test`) before pushing.
3. Keep PR descriptions clear about what changed, how it was tested, and any safety or UX considerations.
4. For bugs, include OS version, active speech/AI model, and (if applicable) a redacted report from **Settings → Diagnostics → Copy a report**.
