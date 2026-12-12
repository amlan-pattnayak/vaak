# vaak

Developer-first, local-first voice dictation, voice editing, and contextual command layer built for **Windows 11 + WSL2** (`Rex`, `Ghostty`, `WezTerm`, `Windows Terminal`, `herdr`, `tmux`, `Zellij`, `Neovim`, CLI coding agents) alongside everyday Windows apps. The core logic (`vaak-core`) is OS-agnostic and tested on Linux, but the daemon that drives it is Windows-only today; Linux and macOS would need new adapters and a port of that orchestration.

## Documentation

- **Agent Handoff & Onboarding:** [`docs/HANDOFF.md`](docs/HANDOFF.md)
- **Technical Architecture (for engineers & architects):** [`docs/TECHNICAL_ARCHITECTURE.md`](docs/TECHNICAL_ARCHITECTURE.md)
- **Product Vision & Positioning:** [`docs/PRODUCT_VISION.md`](docs/PRODUCT_VISION.md)
- **User Help & Feature Reference:** [`docs/HELP.md`](docs/HELP.md)
- **UI Design Rules (Tally / Gesso):** [`apps/vaak-settings/DESIGN.md`](apps/vaak-settings/DESIGN.md)

## Highlights

- **Decoupled Dictation vs. On-Demand AI:** Everyday dictation (`Right Alt`) stays pure local STT (Whisper GPU, or CPU INT8 ONNX via Parakeet v3 / AI4Bharat IndicConformer 600M / SenseVoice Small) + deterministic single-pass Tier-0 Dictionary (~450 ms, zero LLM drift). Local LLM (`Qwen3-1.7B`), local Ollama, or opt-in cloud providers (OpenRouter, Cloudflare AI Gateway, Groq, OpenAI, Gemini, Anthropic, etc.) run on demand for selection voice editing, `Right Alt + Shift` Structured Prompt, and `shell-translate`.
- **Multi-Language Speech to Text (Local & Cloud):** One-click download, switch, and delete for Whisper, NVIDIA Parakeet v3 (25 European languages), AI4Bharat IndicConformer 600M (all 22 official Indian languages), and SenseVoice Small (Chinese/English/Japanese/Korean), plus cloud STT adapters for Sarvam AI (`saaras:v4`), ElevenLabs (`scribe_v2`), Groq, OpenAI, Hugging Face Router, Mistral Voxtral, Fireworks, and Together.
- **Contextual Voice Actions (8 Plugin Packs):** Declarative TOML packs (`youtube`, `github`, `gmail`, `slack-discord`, `vscode`, `spotify`, `zz-global`, `zz-edit`) with UI Automation focus safety and a frameless draggable Tally popup for *"explain this"*.
- **Voice-Calibrated Dictionary:** Unified expandable **Your words** list with 1–3 VAD voice samples and live **Test sentence** verification.
- **Multi-Terminal & Cross-OS Bridge:** Native `herdr` (`herdr pane current`), `tmux`, `Zellij`, direct PTY, and Neovim MessagePack-RPC support across any WSL2 distro + split-pane Windows shell detection.
- **Hardware baseline:** Works on any Windows 11 PC (CPU INT8 ONNX models or cloud STT) and accelerates Whisper/Qwen on NVIDIA GPUs (e.g. RTX 4050 6 GB VRAM) · $0/mo local default (+ opt-in cloud keys stored in Windows Credential Manager).

## Four-Binary Architecture

1. **`vaak.exe` (always-on daemon):** Single-instance kernel mutex, self-healing warm WASAPI → local Whisper / ONNX / cloud STT → single-pass Tier-0 / declarative plugins / on-demand LLM → `Win+V`-clean clipboard, `Win32ActionExecutor`, or WSL2 bridge, CPU-only **Rune** Tally floating pill (0 VRAM), system tray, persistent history, and named-pipe IPC (`\\.\pipe\vaak-ipc`).
2. **`vaak-settings.exe` (on-demand Tauri v2 window):** React 19 + vendored Gesso settings UI (plus frameless `--answer` Explain popup, one-click model downloader/deleter, and screen-share-safe Providers & API keys sub-page) talking to `vaak.exe` over `%APPDATA%\vaak\` TOML files + named-pipe IPC.
3. **`vaak-stt-onnx.exe` + `DirectML.dll` (on-demand local ONNX STT sidecar):** Runs NVIDIA Parakeet TDT 0.6B v3, AI4Bharat IndicConformer 600M Multilingual, and FunASR SenseVoice-Small offline on CPU INT8.
4. **`vaak-bridge` (static Linux musl binary in WSL2):** Spawned over `wsl.exe --stdio` (resolving `~/.local/bin/vaak-bridge` first, distro-agnostic) for `herdr` / `tmux` / `Zellij` / direct PTY context, git repo term priming, and surgical Neovim RPC + multiplexer injection.

## Workspace Layout

- `crates/vaak-core/` — OS-agnostic hexagonal traits (`ports.rs`), config/mode router, declarative contextual plugin engine (`plugins.rs`), single-pass Tier-0 dictionary (`tier0.rs`), pipeline policies & badge formatting (`pipeline.rs`), persistent history, IPC protocol, and sidecar + Groq BYOK supervisor.
- `crates/vaak-bridge-proto/` — Shared JSON-RPC wire types for `vaak-bridge`.
- `crates/vaak-bridge/` — Static Linux (`x86_64-unknown-linux-musl`) `herdr` / `tmux` / `Zellij` / direct PTY / Neovim bridge.
- `crates/vaak-hud-rune/` — Windows-only Rune Tally floating pill overlay + system tray.
- `crates/vaak-win32/` — Windows adapters (single-instance mutex, warm WASAPI, `WH_KEYBOARD_LL`, foreground + UIA focus-safety detector, `Win32ActionExecutor`, `Win+V`-clean clipboard + selection capture, named-pipe IPC server, distro-agnostic WSL bridge client, GDI fallback pill).
- `crates/vaak-cli/` — `vaak.exe` entrypoint (`vaak doctor`, `vaak test-record`, `vaak run`).
- `crates/vaak-stt-onnx/` — `vaak-stt-onnx.exe` local ONNX STT sidecar (Parakeet v3, IndicConformer 600M, SenseVoice Small).
- `apps/vaak-settings/` — Standalone Tauri v2 + React + Gesso settings app (excluded from root workspace so Rune and Tauri never mix).
- `defaults/` — Starter `config.toml`, `dictionary.toml`, `modes/*.toml`, and 8 `plugins/*.toml` packs.
- `scripts/` — `fetch-models.ps1` and `fetch-sidecars.ps1` for `%APPDATA%\vaak\`.

## Building (GitHub Actions CI)

Pushing to `main` triggers `.github/workflows/build.yml`, which runs Rust unit tests across `vaak-core`, `vaak-bridge-proto`, `vaak-win32`, `vaak-stt-onnx` (Windows) and `vaak-core`, `vaak-bridge-proto`, `vaak-bridge` (Linux), typechecks the settings app (`tsc -b`), and builds all artifacts:
- `vaak-windows-x64/vaak.exe`
- `vaak-stt-onnx-windows-x64/` (`vaak-stt-onnx.exe` + `DirectML.dll`)
- `vaak-settings-windows-x64/vaak-settings.exe`
- `vaak-bridge-linux-x64/vaak-bridge`
