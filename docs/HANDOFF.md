# `vaak` — Coding Agent Handoff & Onboarding Guide

Read this file first when starting a new coding session on **`vaak`**. It gives you the exact runtime environment, build/CI pipeline, deployment paths, invariants, and documentation index so you can be productive in under a minute.

---

## 1. What `vaak` Is

**`vaak`** is a local-first, developer-focused voice dictation, selection voice-editing, and contextual voice-action app. It is currently shipped and live-verified on **Windows 11 + WSL2** (`Rex`, `Ghostty`, `WezTerm`, `Windows Terminal`, `herdr`, `tmux`, `Zellij`, `Neovim`, CLI coding agents + everyday Windows apps), with an OS-agnostic Rust core (`crates/vaak-core`: config, Tier-0, plugin matching, pipeline policies). The orchestration that drives it (`run_daemon` in `crates/vaak-cli/src/main.rs`) is `#[cfg(windows)]` and built on concrete Win32 types, so bare Linux or macOS support needs new adapters **and** a port of that loop.

### Four-Binary Runtime + Custom Windows Installer
1. **`vaak.exe`** (always-on Windows daemon): `WH_KEYBOARD_LL` hotkey hook (`Right Alt`; keys hard-coded in `vaak-win32/src/hotkey.rs`, only `hotkeys.double_tap_ms` is read from config; Right Alt passes through to Windows while vaak is paused), warm WASAPI capture, synthesized listening sound cues (`vaak-win32/src/sound.rs`), local `whisper-server.exe` (CUDA) / `vaak-stt-onnx.exe` (CPU INT8 ONNX) / cloud STT providers + on-demand `llama-server.exe` (Vulkan) or external LLM providers (OpenRouter, Cloudflare AI Gateway, Ollama, Groq, OpenAI, Gemini, Anthropic, LM Studio, custom), single-pass Tier-0 Dictionary, 8 declarative TOML plugin packs, CPU-only **Rune** Tally Light & Dark Ceramic floating pill (0 VRAM) + tray, named-pipe IPC (`\\.\pipe\vaak-ipc`), `tracing-subscriber` logging to stderr/log, and `WslBridgeClient`.
2. **`vaak-settings.exe`** (on-demand Tauri v2 + React 19 + vendored Gesso UI): Opened from the tray and exits on close; also serves the guided 2-step **First-Run Welcome**, frameless always-on-top Explain popup (`vaak-settings.exe --answer`), one-click model downloader/deleter, in-app GitHub Releases updater (`updater.rs`) with **About / Release history** and **Help & guide**, and screen-share-safe **Providers & API keys** sub-page (backed by Windows Credential Manager via `keyring` `windows-native`).
3. **`vaak-stt-onnx.exe`** + **`DirectML.dll`** (on-demand local ONNX STT HTTP sidecar): Speaks the same `/health` + `/inference` API as `whisper-server.exe`, running **NVIDIA Parakeet TDT 0.6B v3**, **AI4Bharat IndicConformer 600M Multilingual** (all 22 Indian languages), and **FunASR SenseVoice-Small** offline on CPU INT8 (keeping GPU VRAM free).
4. **`vaak-bridge`** (static Linux `x86_64-unknown-linux-musl` binary in WSL2): Spawned over `wsl.exe --stdio` (resolving `~/.local/bin/vaak-bridge` first) for native `herdr`, `tmux`, `Zellij`, direct PTY, git repo term priming, and Neovim MessagePack-RPC injection.
5. **`vaak-setup-x64.exe`** (`apps/vaak-installer`, Tauri v2): Custom Tally Windows installer embedding the offline payload zip, Start Menu shortcuts, Add/Remove Programs uninstall registration (reusing `InstallLocation` on upgrades), and optional WSL2 `vaak-bridge` installation.

### Current Status (2026-12-13)
**PRs #1–#15 are all merged into `main` (`2d37ed2`).**

| PR | Branch | What it changes |
| :--- | :--- | :--- |
| #1, #2 | merged | The daemon survives clipboard and paste errors instead of exiting; a failed clipboard write never wipes the user's clipboard. |
| #3 | merged | Plugin triggers no longer take over ordinary dictation in terminals: selection actions and one-word global triggers are skipped there, and a selection command with nothing selected is pasted as dictation. |
| #4 | merged | Structured and Shell modes reach the local LLM; a rejected output pastes the spoken words, with the pill "Couldn't transform — pasted your words" and the reason in History (`CleanupVerdict`, `judge_cleanup`). |
| #5 | merged | The bridge names a herdr pane's real foreground program (`herdr pane process-info`), so herdr panes get Agent and Shell modes. |
| #6 | merged | Dictation is not pasted into a window the user switched to; it is copied, with the pill "Window changed — copied to clipboard" (`foreground_unchanged`, `inject_into_start_window`). |
| #7 | merged | Press Enter after pasting works in every app (never in Shell mode); Right Alt passes through while paused; History's Play and tray Replay copy instead of paste, in the original mode; transient warning pills hide after 2.4 s; a broken plugin file is skipped and logged; toggling a pack keeps its comments; atomic plugin writes; dead `PipelineState` / ring buffer / Silero download removed. |
| #8 | merged | A selection command after a window switch edits nothing ("Window changed — nothing edited"); triggers ignore case and Whisper punctuation and accept a few first-word mishearings (`FIRST_WORD_ALIASES`); pausing cancels a recording in progress; Settings' Play waits 90 s; `audio.vad_min_silence_ms` is read; Settings → Input shows the hotkeys read-only; `docs/OPEN_ITEMS.md` added. |
| #9 | merged | Brand: व. app and tray icon (the tray dot follows vaak's state), the "vaak." wordmark, Phosphor icons, the `apps/vaak-web` landing page. Settings: Home rebuilt as Setup rows (microphone, speech model, clean-up Off / This PC / Cloud, memory in use, Stop vaak) and recent dictations; memory meters for the graphics card and RAM, each with vaak's share shaded apart, gliding on a spring, also on Models; Modes and Dictionary split into pages; delete one dictation; custom modes (Raw too) can be deleted; the stage says "Paused" while models are unloaded. Daemon: `DaemonStatus.memory`; graphics memory split by vaak's pids (Windows "GPU Process Memory" counters); read every second for 10 s after a load or unload; `nvidia-smi` stopped after 3 s. Decisions and reasons in `apps/vaak-settings/DESIGN.md`. |
| #10 | merged | Multi-provider LLM support (OpenRouter, Cloudflare AI Gateway Unified REST, Ollama local & Cloud, Groq, OpenAI, Google Gemini, Anthropic, LM Studio, Custom OpenAI-compatible); `keyring` `windows-native` backend so daemon and Settings share Windows Credential Manager; automatic retry without reasoning suppression for mandatory-reasoning endpoints; Option A 1-click model switching on Models + dedicated screen-share-safe **Providers & API keys** sub-page with write-only prefix+suffix masked keys. |
| #11 | merged | STT Wave 1: unified 1-click Speech-to-Text selector on Models; expanded Indian/multilingual language picker (Hindi, Gujarati, Odia, Tamil, Telugu, Bengali, Marathi, Kannada, Malayalam, Punjabi, Chinese, etc.); drop-in local IndicWhisper (`.bin`/`.gguf`) discovery; cloud STT adapters for Sarvam AI (`saaras:v4`), ElevenLabs (`scribe_v2`), Groq, OpenAI, Hugging Face Router, Mistral Voxtral, Fireworks, Together, and Custom; stops `whisper-server` when cloud STT is active; tightened Home Clean-up subtitle copy. |
| #12 | merged | STT Wave 2: standalone `vaak-stt-onnx.exe` HTTP sidecar (`transcribe-rs` 0.3 + `ort = "=2.0.0-rc.12"`) for offline CPU INT8 **NVIDIA Parakeet TDT 0.6B v3**, **AI4Bharat IndicConformer 600M Multilingual** (all 22 Indian languages), and **FunASR SenseVoice-Small**; streaming one-click Hugging Face model downloader with progress bar; safe deletion of any downloaded local STT model (including Whisper large-v3 turbo and the active model, stopping the sidecar first via `IpcRequest::StopSpeech`). |
| #13 | merged | Custom Tally Windows installer (`apps/vaak-installer` -> `vaak-setup-x64.exe`), 2-step **First-Run Welcome** with While-Downloading Tour and mic check, automatic `whisper-server` / `llama-server` engine bootstrapping with CUDA runtime verification, Start Menu / Uninstall registry integration (reusing `InstallLocation` on upgrades), and `.github/workflows/release.yml`. |
| #14 | merged | Fixed Explorer `open_folder`, wired synthesized listening sound cues (`vaak-win32/src/sound.rs`, closing `OI-14`), added in-app GitHub Releases updater (`updater.rs`) with strict SHA-256 verification, scoped process stops, rollback on copy failure, and daemon restart; added **About / Release history** and **Help & guide** pages; added independent **Tally Light Ceramic & Tally Dark Ceramic** pill themes with 1:1 Rune parity; History **Show less** + Copy confirmation; collapsed sidebar icon alignment. |
| #15 | merged | Fixed `SHELL` and `STRUCTURED` transform judge (`judge_transform`, `strip_code_fences`, `strip_outer_code_fence`), Windows PowerShell / `cmd.exe` / terminal-tab `SHELL` routing + active-shell system prompt hint, added `docs/modes-test-guide.md`, and refreshed `README.md` + `docs/HELP.md` with 2x Retina screenshots (`docs/assets/`). |

Known gaps and unfinished work are tracked in [`docs/OPEN_ITEMS.md`](OPEN_ITEMS.md) (IDs `OI-01` …), not in GitHub issues.

**Earlier slices A through E are complete and live-verified:**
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
| **Windows Runtime Dir** | `C:\Users\apatt\vaak-alpha\` (`vaak.exe`, `vaak-settings.exe`, `vaak-stt-onnx.exe`, `DirectML.dll`) |
| **Windows AppData Dir** | `C:\Users\apatt\AppData\Roaming\vaak\` (`/mnt/c/Users/apatt/AppData/Roaming/vaak/` from WSL) — holds `config.toml`, `dictionary.toml`, `modes/`, `plugins/`, `models/`, `bin/`, `history.json`, `logs/daemon.log`. |
| **WSL2 Bridge Binary** | `~/.local/bin/vaak-bridge` (preferred; no `sudo` needed). |

---

## 3. GitHub Actions CI & Deployment Flow

Every `git push origin main` triggers `.github/workflows/build.yml` (and pushing a `v*` tag triggers `.github/workflows/release.yml`, which also publishes `SHA256SUMS.txt` and GitHub Release assets). On any other branch, start `build.yml` by hand: `gh workflow run build.yml --repo amlan-pattnayak/vaak --ref <branch>`. It runs 5 jobs (4 parallel build/test jobs followed by installer packaging):
1. **Windows daemon (`vaak.exe`)** — runs `cargo test -p vaak-core -p vaak-bridge-proto -p vaak-win32` + builds `vaak-windows-x64/vaak.exe`.
2. **Windows ONNX STT sidecar (`vaak-stt-onnx.exe`)** — runs `cargo test -p vaak-stt-onnx` + builds `vaak-stt-onnx-windows-x64/` (`vaak-stt-onnx.exe` + `DirectML.dll` / runtime DLLs).
3. **Windows settings app (`vaak-settings.exe`)** — runs `pnpm build` (`tsc -b && vite build` for both Settings and Installer UIs) + Tauri v2 release build → `vaak-settings-windows-x64/vaak-settings.exe` and `vaak-installer-ui`.
4. **Linux WSL2 bridge (`vaak-bridge`)** — runs `cargo test -p vaak-core -p vaak-bridge-proto -p vaak-bridge` + builds static musl `vaak-bridge-linux-x64/vaak-bridge`.
5. **Windows installer (`vaak-setup-x64.exe` + `vaak-win-x64.zip`)** — stages all four binaries into `vaak-win-x64.zip` and compiles the custom Tally Tauri v2 installer `vaak-setup-x64.exe` (`vaak-installer-windows-x64`).

There is no `cargo test --workspace` run. Not tested in CI: `vaak-cli` and `vaak-hud-rune` (no tests; only compiled as part of `vaak.exe`), the Settings & Installer Tauri crates (`apps/vaak-settings/src-tauri`, `apps/vaak-installer/src-tauri`, no tests), and the TypeScript/React app (no test suite; `pnpm build` only typechecks).

### Standard Build → Download → Verify Commands (WSL bash)
```bash
# 1. Local frontend typecheck & bundle (whenever apps/vaak-settings/ changes)
pnpm --dir /home/apatt/projects/vaak/apps/vaak-settings build

# 2. Commit on a branch & push, then start CI for that branch
git -C /home/apatt/projects/vaak push -u origin <branch>
gh workflow run build.yml --repo amlan-pattnayak/vaak --ref <branch>

# 3. Watch CI run (read a failed job's log with: gh api repos/amlan-pattnayak/vaak/actions/jobs/<JOB_ID>/logs)
gh run list --repo amlan-pattnayak/vaak --branch <branch> --limit 1 --json databaseId,status,displayTitle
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

A download of `vaak.exe` can take over 2 minutes; give `gh run download` a long timeout or run it in the background.

### Branches & Pull Requests
- Work on a branch, never on `main`. Each fix gets a branch, a CI build, a hands-on check on Windows against `daemon.log`, then a PR.
- PRs may be stacked (each based on the previous branch). The repo deletes a branch when its PR merges (`delete_branch_on_merge = true`), and GitHub then retargets the next PR in the stack to `main`. Merge a stack in order.
- Stage files by explicit path (`git add <file>…`), never a folder, so work in progress stays out of a commit.

### Installing & Launching Updated Binaries

**WSL2 Bridge (bash, only needed when `vaak-bridge` changes):**
```bash
mkdir -p ~/.local/bin
cp /home/apatt/projects/vaak/bin/alpha-alpha/vaak-bridge-linux-x64/vaak-bridge ~/.local/bin/vaak-bridge
chmod +x ~/.local/bin/vaak-bridge
```

**Windows Binaries:** first keep the installed pair, so a bad build can be rolled back by copying the backups over the same names (WSL bash):
```bash
cd /mnt/c/Users/apatt/vaak-alpha && cp -p vaak.exe vaak.exe.bak-<label> && cp -p vaak-settings.exe vaak-settings.exe.bak-<label>
```
Then install (PowerShell — copy from the WSL UNC path):
```powershell
Get-Process vaak, vaak-settings, vaak-stt-onnx, whisper-server, llama-server -ErrorAction SilentlyContinue | Stop-Process -Force
Copy-Item -Force "\\wsl.localhost\Ubuntu\home\apatt\projects\vaak\bin\alpha-alpha\vaak-windows-x64\vaak.exe" "C:\Users\apatt\vaak-alpha\vaak.exe"
Copy-Item -Force "\\wsl.localhost\Ubuntu\home\apatt\projects\vaak\bin\alpha-alpha\vaak-settings-windows-x64\vaak-settings.exe" "C:\Users\apatt\vaak-alpha\vaak-settings.exe"
Copy-Item -Force "\\wsl.localhost\Ubuntu\home\apatt\projects\vaak\bin\alpha-alpha\vaak-stt-onnx-windows-x64\*" "C:\Users\apatt\vaak-alpha\"
Start-Process "C:\Users\apatt\vaak-alpha\vaak-settings.exe"
```
*(For frontend-only `vaak-settings.exe` updates, only stop `vaak-settings` and copy `vaak-settings.exe` — the daemon stays running.)*

---

## 4. Critical Rules & Hard-Won Gotchas

1. **Never execute a Windows `.exe` directly from a `\\wsl.localhost\...` 9p path** — Windows SmartScreen/Defender will hang. Always copy to `C:\Users\apatt\vaak-alpha\` first.
2. **Always verify downloaded binary sizes** with `stat -c "%s bytes %n"` (`vaak.exe` ≈ 31.3 MB, `vaak-settings.exe` ≈ 16.8 MB, `vaak-stt-onnx.exe` ≈ 23.9 MB, `vaak-bridge` ≈ 1.05 MB).
3. **Follow `apps/vaak-settings/DESIGN.md` strictly:** Tally direction, vendored Gesso components only (`src/components/ui/`), `--spring` motion, ink accent + 3 reserved hues ONLY (red `--vaak-live`, green `--vaak-level`, amber `--vaak-cloud` strictly when data leaves this PC). **Keep the existing sidebar layout and theme switcher untouched.** API keys live strictly on the **Providers & API keys** sub-page (never on main pages) and are shown only as a write-only prefix+suffix masked fingerprint.
4. **Never straitjacket to one terminal/multiplexer/OS:** Keep `vaak-core` 100% OS-agnostic and support any terminal/multiplexer (`Rex`, `Ghostty`, `WezTerm`, `Windows Terminal`, `herdr`, `tmux`, `Zellij`, direct PTY).
5. **Respect safety & stability invariants:**
   - `never_auto_execute = true` on `shell-translate` (never auto-press Enter).
   - `llm.apply_to_dictation` defaults to `false` (everyday dictation stays pure Whisper + Tier-0).
   - `llama-server.exe` must run with `-np 1 --cache-reuse 0 --slot-prompt-similarity 0.0 --no-context-shift --flash-attn off` (prevents KV-cache bleed on `Qwen3-1.7B`).
   - IPC read timeouts: 3 s default for status/reload, 20 s for `RecordSample` / `TestDictionary`, 90 s for `Replay` (it may wait for cold models). `RestartSpeech` still uses 3 s although the daemon can take 45 s (`OI-03`).
   - Paste only into the window that was focused at key-down (`TargetContext.hwnd`); otherwise copy and say so.
   - History's Play, the `PasteAgain` IPC request and the tray's Replay copy to the clipboard; they never paste into the window in front (that is usually Settings).
   - Ctrl+C for a selection command is never sent to a terminal or an unidentified window (it interrupts the running program).
6. **Live logs for debugging:** Inspect `/mnt/c/Users/apatt/AppData/Roaming/vaak/logs/daemon.log` to see exact `[REC]` target badges, window titles, STT/LLM latencies, and injection methods. Tags: `[REC]`, `[RAW]`, `[DONE]`, `[LLM]`, `[EDIT]`, `[PLUG]`, `[Plugin]`, `[IPC]`, `[TRAY]`, `[VAD]`, `[WARN]`, `[ERR]`, `[SKIP]`. Find a session's start with the last `Booting vaak sidecars` line. Log lines from builds before Slice E label every WSL window "WSL · tmux"; don't read them as tmux data.
7. **Checking local-LLM behavior without Rust:** while vaak runs with `provider = "local"`, its llama-server answers on `http://127.0.0.1:18172/v1/chat/completions`, reachable from WSL. POST the body `cleanup_text_checked` builds (`crates/vaak-core/src/sidecar.rs`) to see what a mode or guard does. Never start llama-server yourself (over 1 GB of RAM); use it only while vaak is already running, for a handful of requests.
8. **The laptop has 7.6 GB of RAM.** Never run more than one heavy job at a time (a CI-sized build, a browser, a model), and never install Rust locally.

---

## 5. Documentation Index

### Inside This Repo (`/home/apatt/projects/vaak/`)
| File | Purpose |
| :--- | :--- |
| [`README.md`](../README.md) | Repository overview, highlights, workspace layout, CI artifacts |
| [`docs/HANDOFF.md`](HANDOFF.md) | This file — fast agent onboarding, env, CI, deploy paths, gotchas |
| [`docs/TECHNICAL_ARCHITECTURE.md`](TECHNICAL_ARCHITECTURE.md) | Deep engineering & software architecture reference (for architects/engineers) |
| [`docs/PRODUCT_VISION.md`](PRODUCT_VISION.md) | Product thesis, competitive positioning, open-source GTM, roadmap |
| [`docs/HELP.md`](HELP.md) | Complete user manual: install, hotkeys, multi-STT/LLM models, 8 plugin packs, Dictionary, Modes, troubleshooting |
| [`docs/modes-test-guide.md`](modes-test-guide.md) | Spoken prompt playbook & expected outputs for verifying every mode and voice action |
| [`docs/OPEN_ITEMS.md`](OPEN_ITEMS.md) | Open-items tracker: known gaps and unfinished work, each with risk, work size and value |
| [`apps/vaak-settings/DESIGN.md`](../apps/vaak-settings/DESIGN.md) | Locked visual & UX design rules (Tally tokens, Gesso, motion, unhappy states) |
| [`apps/vaak-settings/README.md`](../apps/vaak-settings/README.md) | Frontend dev workflow (`pnpm dev`, mock scenarios, review sheets) |

### Historical Research Archive (Outside Repo)
Original planning specs, ADRs, and competitive research notes remain archived at `/home/apatt/projects/Research_Project/01_projects/vaak/` (`SPEC.md`, `docs/ARCHITECTURE.md`, `docs/01-*` through `docs/06-plugin-seam-adr.md`, `docs/research/`).
