# `vaak` — Coding Agent Handoff & Onboarding Guide

Read this file first when starting a new coding session on **`vaak`**. It gives you the exact runtime environment, build/CI pipeline, deployment paths, invariants, and documentation index so you can be productive in under a minute.

---

## 1. What `vaak` Is

**`vaak`** is a local-first, developer-focused voice dictation, selection voice-editing, and contextual voice-action app targeting **Windows 11 + WSL2** and **Native Linux (x64, X11 + Wayland)**, built around an OS-agnostic Rust core (`crates/vaak-core`), platform adapters (`crates/vaak-win32` + `crates/vaak-linux`), CPU-only Rune pill (`crates/vaak-hud-rune`), ONNX INT8 STT sidecar (`crates/vaak-stt-onnx`), and Tauri v2 Settings app (`apps/vaak-settings`). The public website is live at **`https://vaak.amlan.io`** (Cloudflare Workers Static Assets from `website/`).

### Multi-Platform Runtime & Installers
1. **`vaak` (`vaak.exe` / `vaak`)** (always-on daemon): Global `Right Alt` hotkey, with `Ctrl + Right Alt` as the voice-command key (`WH_KEYBOARD_LL` on Windows; `evdev` + X11 fallback on Linux), warm audio capture (WASAPI / `cpal`), synthesized listening chimes (`vaak-core/src/sound.rs`), local `whisper-server` / `vaak-stt-onnx` / cloud STT + on-demand `llama-server` or external LLM providers, single-pass Tier-0 Dictionary, 9 declarative TOML plugin packs (re-read at the next key press after a file is saved), CPU-only **Rune** Tally Light & Dark Ceramic floating pill (0 VRAM) + tray, IPC (`\\.\pipe\vaak-ipc` / `$XDG_RUNTIME_DIR/vaak-ipc.sock`), `tracing-subscriber` logging, and terminal bridge (`WslBridgeClient`).
2. **`vaak-settings` (`vaak-settings.exe` / `vaak-settings`)** (on-demand Tauri v2 + React 19 + vendored Gesso UI): Opened from the tray and exits on close; serves the 2-step **First-Run Welcome**, frameless Explain popup (`--answer`), one-click model downloader/deleter, SHA-256 verified GitHub Releases updater (`updater.rs` for Windows & Linux), **About / Release history**, **Help & guide**, and screen-share-safe **Providers & API keys** sub-page (Windows Credential Manager / Linux Secret Service).
3. **`vaak-stt-onnx`** (on-demand local ONNX STT HTTP sidecar): Speaks `/health` + `/inference`, running **NVIDIA Parakeet TDT 0.6B v3** (default on Linux), **AI4Bharat IndicConformer 600M Multilingual**, and **FunASR SenseVoice-Small** offline on CPU INT8 (bundled with `DirectML.dll` on Windows and `libonnxruntime.so` + `$ORIGIN` rpath on Linux).
4. **`vaak-bridge`** (`crates/vaak-bridge`): Used as a Rust library in-process by `vaak-linux` (strictly scoped to the focused terminal PID subtree) and built as a static `x86_64-unknown-linux-musl` binary for Windows WSL2 (`~/.local/bin/vaak-bridge`).
5. **Installers:** Custom Tally Windows installer (`apps/vaak-installer` → `vaak-setup-x64.exe` + `vaak-win-x64.zip`) and SHA-256 verified Linux shell installer (`scripts/install.sh` + `vaak-linux-x64.tar.gz`).

### Where the current state is recorded

This file describes what does not change from week to week. For what has changed, read:

- [`CHANGELOG.md`](../CHANGELOG.md): what each release changed, with `[Unreleased]` for what is on `main` since the last tag.
- `git log --merges main` and the merged pull requests on GitHub: what each change was and why.
- [`docs/OPEN_ITEMS.md`](OPEN_ITEMS.md): the legacy list of known gaps (IDs `OI-01` …), which stay tracked there until they are done.
- GitHub issues: every problem found since. New items go there, not into `OPEN_ITEMS.md`.

The repository is public, the site is at `https://vaak.amlan.io`, and releases are tagged `v*` (see `git tag`).

---

## 2. Development Environment & Tooling

| Area | Details |
| :--- | :--- |
| **GitHub Remote** | `https://github.com/amlan-pattnayak/vaak` (`main` branch) |
| **Target OS** | Windows 11 x64 (+ optional WSL2) & Native Linux x64 (X11 + Wayland) |
| **Frontend Toolchain** | `pnpm` + Node.js 22 — always run `pnpm --dir apps/vaak-settings build` locally before committing any TypeScript/React/CSS edits. |
| **Rust Toolchain** | Rust `stable` (Windows MSVC, Linux `ubuntu-24.04` gnu, Linux `x86_64-unknown-linux-musl`). All Rust/Tauri compilation and `cargo test` runs are verified on **GitHub Actions CI**. |
| **Install Dirs** | Windows: `%LOCALAPPDATA%\vaak\` · Linux: `~/.local/share/vaak/` + symlinks in `~/.local/bin/{vaak,vaak-settings}` |
| **Config / Data Dirs** | Windows: `%APPDATA%\vaak\` · Linux: `~/.config/vaak/` — holds `config.toml`, `dictionary.toml`, `modes/`, `plugins/`, `models/`, `bin/`, `history/` (`history.json` and `audio/`), `logs/daemon.log`. |
| **Public Website** | `https://vaak.amlan.io` (`website/` deployed via Wrangler to Cloudflare Workers; auto-deploy workflow in `.github/workflows/website.yml`). |

---

## 3. GitHub Actions CI & Deployment Flow

Every `git push origin main` or PR triggers `.github/workflows/build.yml` (and pushing a `v*` tag triggers `.github/workflows/release.yml`, which also publishes `SHA256SUMS.txt` and GitHub Release assets; avoid `[skip ci]` on tagged commits). It runs 9 jobs across `windows-latest` and `ubuntu-24.04` (the WSL bridge job alone uses `ubuntu-latest`):
1. **Windows daemon (`vaak.exe`)** — runs `cargo test -p vaak-core -p vaak-bridge-proto -p vaak-win32` + builds `vaak-windows-x64/vaak.exe`.
2. **Windows ONNX STT sidecar (`vaak-stt-onnx.exe`)** — runs `cargo test -p vaak-stt-onnx` + builds `vaak-stt-onnx-windows-x64/`.
3. **Windows settings app (`vaak-settings.exe`)** — runs `pnpm build` + Tauri v2 release build → `vaak-settings-windows-x64/vaak-settings.exe` and `vaak-installer-ui`.
4. **Windows installer (`vaak-setup-x64.exe` + `vaak-win-x64.zip`)** — stages Windows binaries + `vaak-bridge` into `vaak-win-x64.zip` and compiles `vaak-setup-x64.exe`.
5. **Linux WSL2 bridge (`vaak-bridge`)** — runs `cargo test -p vaak-core -p vaak-bridge-proto -p vaak-bridge` + builds static musl `vaak-bridge-linux-x64/vaak-bridge`.
6. **Linux daemon (`vaak`)** — runs `cargo test -p vaak-core -p vaak-bridge-proto -p vaak-bridge -p vaak-linux` + builds `vaak-linux-daemon-x64/vaak`.
7. **Linux ONNX STT sidecar (`vaak-stt-onnx`)** — runs `cargo test -p vaak-stt-onnx` + stages `vaak-stt-onnx` + `libonnxruntime.so`.
8. **Linux settings app (`vaak-settings`)** — runs `pnpm build` + Tauri v2 release build + `cargo test --release --bin vaak-settings` → `vaak-settings-linux-x64/vaak-settings`.
9. **Linux archive (`vaak-linux-x64.tar.gz`)** — runs `sh -n scripts/install.sh` and packages the Linux release tarball.

There is no `cargo test --workspace` run. Not tested in CI: `vaak-cli` and `vaak-hud-rune` (no tests; only compiled as part of `vaak.exe`), the Installer Tauri crate (`apps/vaak-installer/src-tauri`, no tests; the Settings crate's few tests run in the Linux settings job only), and the TypeScript/React app (no test suite; `pnpm build` only typechecks).

### Standard Build → Download → Verify Commands (from repo root)
```bash
# 1. Local frontend typecheck & bundle (whenever apps/vaak-settings/ changes)
pnpm --dir apps/vaak-settings build

# 2. Commit on a branch & push, then start CI for that branch
git push -u origin <branch>
gh workflow run build.yml --repo amlan-pattnayak/vaak --ref <branch>

# 3. Watch CI run (read a failed job's log with: gh api repos/amlan-pattnayak/vaak/actions/jobs/<JOB_ID>/logs)
gh run list --repo amlan-pattnayak/vaak --branch <branch> --limit 1 --json databaseId,status,displayTitle
gh run watch <RUN_ID> --repo amlan-pattnayak/vaak --exit-status

# 4. Download the packaged installer or individual artifacts into bin/ (gitignored)
gh run download <RUN_ID> --repo amlan-pattnayak/vaak --name vaak-installer-windows-x64 --dir bin/release

# 5. Verify exact byte sizes (guard against truncated downloads)
stat -c "%s bytes %n" bin/release/vaak-setup-x64.exe bin/release/vaak-win-x64.zip
```

### Branches & Pull Requests
- Work on a branch, never on `main`. Each fix gets a branch, a CI build, hands-on verification on Windows against `daemon.log`, then a PR.
- PRs may be stacked (each based on the previous branch). The repo deletes a branch when its PR merges (`delete_branch_on_merge = true`), and GitHub then retargets the next PR in the stack to `main`. Merge a stack in order.
- Stage files by explicit path (`git add <file>…`), never a folder, so work in progress stays out of a commit.

### Installing & Testing Builds on Windows
Copy `vaak-setup-x64.exe` out of any WSL UNC path to a native Windows folder first (for example `$env:USERPROFILE\Downloads\vaak-setup-x64.exe`), then run it:
```powershell
Copy-Item "\\wsl.localhost\Ubuntu\<repo>\bin\release\vaak-setup-x64.exe" "$env:USERPROFILE\Downloads\vaak-setup-x64.exe" -Force
Start-Process "$env:USERPROFILE\Downloads\vaak-setup-x64.exe"
```

---

## 4. Critical Rules & Hard-Won Gotchas

1. **Never execute a Windows `.exe` directly from a `\\wsl.localhost\...` 9p path** — Windows SmartScreen/Defender will hang. Always copy to a native Windows path (such as `$env:USERPROFILE\Downloads\` or `%LOCALAPPDATA%\vaak\`) first.
2. **Always verify downloaded binary sizes** with `stat -c "%s bytes %n"` before installing.
3. **Follow `apps/vaak-settings/DESIGN.md` strictly:** Tally direction, vendored Gesso components only (`src/components/ui/`), `--spring` motion, ink accent + 3 reserved hues ONLY (red `--vaak-live`, green `--vaak-level`, amber `--vaak-cloud` strictly when data leaves this PC). **Keep the existing sidebar layout and theme switcher untouched.** API keys live strictly on the **Providers & API keys** sub-page (never on main pages) and are shown only as a write-only prefix+suffix masked fingerprint.
4. **Never straitjacket to one terminal/multiplexer/OS:** Keep `vaak-core` 100% OS-agnostic and support any terminal/multiplexer (`Rex`, `Ghostty`, `WezTerm`, `Windows Terminal`, `herdr`, `tmux`, `Zellij`, direct PTY).
5. **Respect safety & stability invariants:**
   - `never_auto_execute = true` on `shell-translate` (never auto-press Enter).
   - `llm.apply_to_dictation` defaults to `false` (everyday dictation stays pure Whisper + Tier-0).
   - `llama-server.exe` must run with `-np 1 --cache-reuse 0 --slot-prompt-similarity 0.0 --no-context-shift --flash-attn off` (prevents KV-cache bleed on `Qwen3-1.7B`).
   - IPC read timeouts: 3 s default for status/reload, 75 s for `RecordSample` / `TestDictionary`, 60 s for `RestartSpeech` (the daemon waits up to 45 s), 90 s for `Replay` (it may wait for cold models).
   - Paste only into the window that was focused at key-down (`TargetContext.hwnd`); otherwise copy and say so.
   - History's Play, the `PasteAgain` IPC request and the tray's Replay copy to the clipboard; they never paste into the window in front (that is usually Settings).
   - Ctrl+C for a selection command is never sent to a terminal or an unidentified window (it interrupts the running program).
6. **Live logs for debugging:** Inspect `%APPDATA%\vaak\logs\daemon.log` to see exact `[REC]` target badges, window titles, STT/LLM latencies, and injection methods. Tags: `[REC]`, `[RAW]`, `[DONE]`, `[LLM]`, `[EDIT]`, `[PLUG]`, `[Plugin]`, `[CMD]`, `[LIST]`, `[HINT]`, `[CFG]`, `[IDLE]`, `[IPC]`, `[TRAY]`, `[VAD]`, `[WARN]`, `[ERR]`, `[SKIP]`. Find a session's start with the last `Booting vaak sidecars` line.
7. **Checking local-LLM behavior without Rust:** while vaak runs with `provider = "local"`, its llama-server answers on `http://127.0.0.1:18172/v1/chat/completions`, reachable from WSL. POST the body `cleanup_text_checked` builds (`crates/vaak-core/src/sidecar.rs`) to see what a mode or guard does.

---

## 5. Documentation Index

| File | Purpose |
| :--- | :--- |
| [`README.md`](../README.md) | Repository overview, highlights, installation, workspace layout |
| [`CONTRIBUTING.md`](../CONTRIBUTING.md) | Contributor setup, PR workflow, and plugin authoring |
| [`SECURITY.md`](../SECURITY.md) | Security model, credential storage, and vulnerability reporting |
| [`CHANGELOG.md`](../CHANGELOG.md) | Release notes and version history |
| [`docs/HANDOFF.md`](HANDOFF.md) | This file — contributor onboarding, CI, invariants |
| [`docs/TECHNICAL_ARCHITECTURE.md`](TECHNICAL_ARCHITECTURE.md) | Deep engineering & software architecture reference |
| [`docs/HELP.md`](HELP.md) | Complete user manual: install, hotkeys, multi-STT/LLM models, 9 plugin packs, Dictionary, Modes, troubleshooting |
| [`docs/modes-test-guide.md`](modes-test-guide.md) | Spoken prompt playbook & expected outputs for verifying every mode and voice action |
| [`docs/OPEN_ITEMS.md`](OPEN_ITEMS.md) | Open-items tracker: known gaps and unfinished work, each with risk, work size and value |
| [`apps/vaak-settings/DESIGN.md`](../apps/vaak-settings/DESIGN.md) | Locked visual & UX design rules (Tally tokens, Gesso, motion, unhappy states) |
| [`apps/vaak-settings/README.md`](../apps/vaak-settings/README.md) | Frontend dev workflow (`pnpm dev`, mock scenarios, review sheets) |
