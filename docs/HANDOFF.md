# `vaak` — Coding Agent Handoff & Onboarding Guide

Read this file first when starting a new coding session on **`vaak`**. It gives you the exact runtime environment, build/CI pipeline, deployment paths, invariants, and documentation index so you can be productive in under a minute.

---

## 1. What `vaak` Is

**`vaak`** is a local-first, developer-focused voice dictation, selection voice-editing, and contextual voice-action app. It is currently shipped and live-verified on **Windows 11 + WSL2** (`Rex`, `Ghostty`, `WezTerm`, `Windows Terminal`, `herdr`, `tmux`, `Zellij`, `Neovim`, CLI coding agents + everyday Windows apps), with an OS-agnostic Rust core (`crates/vaak-core`: config, Tier-0, plugin matching, pipeline policies). The orchestration that drives it (`run_daemon` in `crates/vaak-cli/src/main.rs`) is `#[cfg(windows)]` and built on concrete Win32 types, so bare Linux or macOS support needs new adapters **and** a port of that loop.

### Three-Binary Topology
1. **`vaak.exe`** (always-on Windows daemon): `WH_KEYBOARD_LL` hotkey hook (`Right Alt`; keys hard-coded in `vaak-win32/src/hotkey.rs`, only `hotkeys.double_tap_ms` is read from config), warm WASAPI capture, local `whisper-server.exe` (CUDA) + on-demand `llama-server.exe` (Vulkan) or Groq BYOK, single-pass Tier-0 Dictionary, 8 declarative TOML plugin packs, CPU-only **Rune** Tally floating pill (0 VRAM) + tray, named-pipe IPC (`\\.\pipe\vaak-ipc`), and `WslBridgeClient`.
2. **`vaak-settings.exe`** (on-demand Tauri v2 + React 19 + vendored Gesso UI): Opened from the tray and exits on close; also serves the frameless always-on-top Explain popup (`vaak-settings.exe --answer`).
3. **`vaak-bridge`** (static Linux `x86_64-unknown-linux-musl` binary in WSL2): Spawned over `wsl.exe --stdio` (resolving `~/.local/bin/vaak-bridge` first) for native `herdr`, `tmux`, `Zellij`, direct PTY, git repo term priming, and Neovim MessagePack-RPC injection.

### Current Status (2026-12-06)
**Slices A through E are complete and live-verified:**
- **Slice A & Stability:** Tally/Gesso UI polish (`Ctrl+K` Quick Jump, grouped sidebar, live test input, History search, Diagnostics sweep), kernel single-instance mutex (`Local\vaak-daemon-singleton`), silent `CREATE_NO_WINDOW` launch, `ERROR_PIPE_BUSY` retry loop, background-cached `nvidia-smi`.
- **Slice B:** Declarative TOML plugin packs (`youtube`, `github`, `gmail`, `slack-discord`, `vscode`, `spotify`, `zz-global`) + `open_url` / `paste_template` / media keys + live toggles in Modes UI.
- **Slice C:** Selection voice editing (`zz-edit.toml`: *"make this concise"*, *"fix grammar"*, *"make formal"*, *"explain this"*), frameless draggable Tally Explain popup, decoupled everyday dictation (`llm.apply_to_dictation = false`) vs on-demand AI, and local LLM anti-bleed/hallucination guards.
- **Slice D:** Multi-sample Voice-Calibrated Dictionary (single-pass longest-match-first Tier-0, smart VAD endpointing, live **Test sentence** IPC, unified expandable **Your words** UI).
- **Slice E:** Multi-terminal & multi-multiplexer bridge (`herdr pane current`, `tmux`, `Zellij`, direct PTY, distro-agnostic WSL bridge) + split-pane Windows shell title detection (`is_windows_shell_title`).

---

## 2. Development Environment & Tooling

| Area | Details |
| :--- | :--- |
| **Repo Location (WSL2)** | `/home/apatt/projects/vaak` (graduated from `/home/apatt/projects/Research_Project/01_projects/vaak/vaak`) |
| **GitHub Remote** | `https://github.com/amlan-pattnayak/vaak` (`main` branch) |
| **Host OS & GPU** | Windows 11 + WSL2 Ubuntu · NVIDIA RTX 4050 Laptop (6 GB VRAM) · Driver `546.18` (CUDA `12.3`) |
| **Frontend Toolchain (WSL)** | `pnpm` + Node.js ARE installed in WSL — always run `pnpm --dir apps/vaak-settings build` (~1 s) locally before committing any TypeScript/React/CSS edits. |
| **Rust Toolchain** | Rust (`cargo`) is **NOT** installed in WSL (intentional to keep laptop RAM free). All Rust/Tauri compilation and `cargo test` runs happen on **GitHub Actions CI**. |
| **Windows Runtime Dir** | `C:\Users\apatt\vaak-alpha\` (`vaak.exe`, `vaak-settings.exe`) |
| **Windows AppData Dir** | `C:\Users\apatt\AppData\Roaming\vaak\` (`/mnt/c/Users/apatt/AppData/Roaming/vaak/` from WSL) — holds `config.toml`, `dictionary.toml`, `modes/`, `plugins/`, `models/`, `bin/`, `history.json`, `logs/daemon.log`. |
| **WSL2 Bridge Binary** | `~/.local/bin/vaak-bridge` (preferred; no `sudo` needed). |

---

## 3. GitHub Actions CI & Deployment Flow

Every `git push origin main` triggers `.github/workflows/build.yml`, which runs 3 parallel jobs (~6–8 min warm-cached):
1. **Windows daemon (`vaak.exe`)** — runs `cargo test -p vaak-core -p vaak-bridge-proto -p vaak-win32` + builds `vaak-windows-x64/vaak.exe` (~30.9 MB).
2. **Windows settings app (`vaak-settings.exe`)** — runs `pnpm build` (`tsc -b && vite build`: typecheck + bundle, no tests) + Tauri v2 release build → `vaak-settings-windows-x64/vaak-settings.exe` (~15.5 MB).
3. **Linux WSL2 bridge (`vaak-bridge`)** — runs `cargo test -p vaak-core -p vaak-bridge-proto -p vaak-bridge` + builds static musl `vaak-bridge-linux-x64/vaak-bridge` (~1.05 MB).

There is no `cargo test --workspace` run. Not tested in CI: `vaak-cli` and `vaak-hud-rune` (no tests; only compiled as part of `vaak.exe`), the settings app's Tauri crate (`apps/vaak-settings/src-tauri`, no tests), and the TypeScript/React app (no test suite; `pnpm build` only typechecks).

### Standard Build → Download → Verify Commands (WSL bash)
```bash
# 1. Local frontend typecheck & bundle (whenever apps/vaak-settings/ changes)
pnpm --dir /home/apatt/projects/vaak/apps/vaak-settings build

# 2. Commit & push
git -C /home/apatt/projects/vaak push origin main

# 3. Watch CI run
gh run list --repo amlan-pattnayak/vaak --limit 1 --json databaseId,status,displayTitle
gh run watch <RUN_ID> --repo amlan-pattnayak/vaak --exit-status

# 4. Clean old artifacts & download fresh ones into bin/alpha-alpha/ (gitignored)
rm -f /home/apatt/projects/vaak/bin/alpha-alpha/vaak-windows-x64/vaak.exe \
      /home/apatt/projects/vaak/bin/alpha-alpha/vaak-settings-windows-x64/vaak-settings.exe \
      /home/apatt/projects/vaak/bin/alpha-alpha/vaak-bridge-linux-x64/vaak-bridge

gh run download <RUN_ID> --repo amlan-pattnayak/vaak --name vaak-windows-x64 --dir /home/apatt/projects/vaak/bin/alpha-alpha/vaak-windows-x64
gh run download <RUN_ID> --repo amlan-pattnayak/vaak --name vaak-settings-windows-x64 --dir /home/apatt/projects/vaak/bin/alpha-alpha/vaak-settings-windows-x64
gh run download <RUN_ID> --repo amlan-pattnayak/vaak --name vaak-bridge-linux-x64 --dir /home/apatt/projects/vaak/bin/alpha-alpha/vaak-bridge-linux-x64

# 5. ALWAYS verify exact byte sizes (guard against truncated downloads!)
stat -c "%s bytes %n" \
  /home/apatt/projects/vaak/bin/alpha-alpha/vaak-windows-x64/vaak.exe \
  /home/apatt/projects/vaak/bin/alpha-alpha/vaak-settings-windows-x64/vaak-settings.exe \
  /home/apatt/projects/vaak/bin/alpha-alpha/vaak-bridge-linux-x64/vaak-bridge
```

### Installing & Launching Updated Binaries

**WSL2 Bridge (bash, only needed when `vaak-bridge` changes):**
```bash
mkdir -p ~/.local/bin
cp /home/apatt/projects/vaak/bin/alpha-alpha/vaak-bridge-linux-x64/vaak-bridge ~/.local/bin/vaak-bridge
chmod +x ~/.local/bin/vaak-bridge
```

**Windows Binaries (PowerShell — copy from the WSL UNC path):**
```powershell
Get-Process vaak, vaak-settings, whisper-server, llama-server -ErrorAction SilentlyContinue | Stop-Process -Force
Copy-Item -Force "\\wsl.localhost\Ubuntu\home\apatt\projects\vaak\bin\alpha-alpha\vaak-windows-x64\vaak.exe" "C:\Users\apatt\vaak-alpha\vaak.exe"
Copy-Item -Force "\\wsl.localhost\Ubuntu\home\apatt\projects\vaak\bin\alpha-alpha\vaak-settings-windows-x64\vaak-settings.exe" "C:\Users\apatt\vaak-alpha\vaak-settings.exe"
Start-Process "C:\Users\apatt\vaak-alpha\vaak-settings.exe"
```
*(For frontend-only `vaak-settings.exe` updates, only stop `vaak-settings` and copy `vaak-settings.exe` — the daemon stays running.)*

---

## 4. Critical Rules & Hard-Won Gotchas

1. **Never execute a Windows `.exe` directly from a `\\wsl.localhost\...` 9p path** — Windows SmartScreen/Defender will hang. Always copy to `C:\Users\apatt\vaak-alpha\` first.
2. **Always verify downloaded binary sizes** with `stat -c "%s bytes %n"` (`vaak.exe` ≈ 30.9 MB, `vaak-settings.exe` ≈ 15.5 MB, `vaak-bridge` ≈ 1.05 MB).
3. **Follow `apps/vaak-settings/DESIGN.md` strictly:** Tally direction, vendored Gesso components only (`src/components/ui/`), `--spring` motion, ink accent + 3 reserved hues ONLY (red `--vaak-live`, green `--vaak-level`, amber `--vaak-cloud` for Groq only). **Keep the existing sidebar layout and theme switcher untouched.**
4. **Never straitjacket to one terminal/multiplexer/OS:** Keep `vaak-core` 100% OS-agnostic and support any terminal/multiplexer (`Rex`, `Ghostty`, `WezTerm`, `Windows Terminal`, `herdr`, `tmux`, `Zellij`, direct PTY).
5. **Respect safety & stability invariants:**
   - `never_auto_execute = true` on `shell-translate` (never auto-press Enter).
   - `llm.apply_to_dictation` defaults to `false` (everyday dictation stays pure Whisper + Tier-0).
   - `llama-server.exe` must run with `-np 1 --cache-reuse 0 --slot-prompt-similarity 0.0 --no-context-shift --flash-attn off` (prevents KV-cache bleed on `Qwen3-1.7B`).
   - IPC read timeouts: 3 s default for status/reload, 20 s for `RecordSample` / `TestDictionary`, 90 s for `Replay` (it may wait for cold models).
6. **Live logs for debugging:** Inspect `/mnt/c/Users/apatt/AppData/Roaming/vaak/logs/daemon.log` to see exact `[REC]` target badges, window titles, STT/LLM latencies, and injection methods.

---

## 5. Documentation Index

### Inside This Repo (`/home/apatt/projects/vaak/`)
| File | Purpose |
| :--- | :--- |
| [`README.md`](../README.md) | Repository overview, highlights, workspace layout, CI artifacts |
| [`docs/HANDOFF.md`](HANDOFF.md) | This file — fast agent onboarding, env, CI, deploy paths, gotchas |
| [`docs/TECHNICAL_ARCHITECTURE.md`](TECHNICAL_ARCHITECTURE.md) | Deep engineering & software architecture reference (for architects/engineers) |
| [`docs/PRODUCT_VISION.md`](PRODUCT_VISION.md) | Product thesis, competitive positioning, open-source GTM, roadmap |
| [`docs/HELP.md`](HELP.md) | Complete user manual: hotkeys, all 8 plugin packs & triggers, Dictionary, Modes, troubleshooting |
| [`apps/vaak-settings/DESIGN.md`](../apps/vaak-settings/DESIGN.md) | Locked visual & UX design rules (Tally tokens, Gesso, motion, unhappy states) |
| [`apps/vaak-settings/README.md`](../apps/vaak-settings/README.md) | Frontend dev workflow (`pnpm dev`, mock scenarios, review sheets) |

### Historical Research Archive (Outside Repo)
Original planning specs, ADRs, and competitive research notes remain archived at `/home/apatt/projects/Research_Project/01_projects/vaak/` (`SPEC.md`, `docs/ARCHITECTURE.md`, `docs/01-*` through `docs/06-plugin-seam-adr.md`, `docs/research/`).
