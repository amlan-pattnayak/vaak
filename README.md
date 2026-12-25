<div align="center">
  <img src="docs/brand/dist/icon-128.png" alt="vaak logo" width="76" height="76" />
  <h1>vaak</h1>
  <p><strong>Private, offline speech-to-text, voice editing, and smart terminal commands for Windows 11 &amp; Linux.</strong></p>

  <p>
    <a href="https://vaak.amlan.io"><img src="https://img.shields.io/badge/Website-vaak.amlan.io-2fb3c4?style=flat-square" alt="vaak.amlan.io" /></a>
    <a href="https://github.com/amlan-pattnayak/vaak/releases"><img src="https://img.shields.io/badge/Windows%2011-x64-16171a?style=flat-square" alt="Windows 11 x64" /></a>
    <a href="https://github.com/amlan-pattnayak/vaak/releases"><img src="https://img.shields.io/badge/Linux-x64%20(X11%20%2B%20Wayland)-16171a?style=flat-square" alt="Linux x64 (X11 + Wayland)" /></a>
    <img src="https://img.shields.io/badge/Local%20First-Offline%20Default-1b9a4e?style=flat-square" alt="Local First" />
    <img src="https://img.shields.io/badge/License-MIT-4d4f57?style=flat-square" alt="MIT License" />
  </p>

  <p>
    <a href="#quick-start">Quick Start</a> ·
    <a href="#how-it-works">How It Works</a> ·
    <a href="#speech--ai-models">Models</a> ·
    <a href="#smart-modes--voice-actions">Modes &amp; Actions</a> ·
    <a href="docs/HELP.md">User Guide</a>
  </p>
</div>

<p align="center">
  <img src="docs/assets/vaak-home.png" alt="vaak Settings Home screen" width="880" />
</p>

---

## Why vaak?

- **Private and free by default:** Your voice stays on your PC. Everyday dictation runs 100% locally with zero subscriptions or accounts. Cloud providers are completely optional, and API keys are stored in Windows Credential Manager or Linux Secret Service (`libsecret`).
- **Fast and faithful:** Everyday dictation uses pure speech-to-text plus your personal Dictionary (~450 ms, zero AI drift). AI rewriting only runs when you explicitly ask for it.
- **Speaks your language:** Download, switch, or remove local speech models in one click, including Whisper, NVIDIA Parakeet v3 (25 European languages), AI4Bharat IndicConformer 600M (all 22 official Indian languages), and SenseVoice Small (Chinese, Japanese, Korean, English).
- **Built for everyday apps and terminals:** Works across browsers, notes, Slack, Gmail, and VS Code, and automatically adapts inside Windows PowerShell, `cmd.exe`, WSL2, and native Linux terminals (`herdr`, `tmux`, `Zellij`, `Neovim`, `Claude Code`).

---

## How It Works

1. **Hold `Right Alt`** in any app or terminal (or double-tap `Right Alt` for hands-free dictation).
2. **Speak naturally.** A lightweight floating pill shows your live mic level, target window, and active mode without stealing focus.
3. **Release `Right Alt`.** Your words paste right where your cursor is, with filler words (`um`, `uh`) removed and your custom vocabulary applied.
4. **Call on AI only when you want it:** Highlight text and say *"make this concise"* or *"explain this"*, hold **`Right Alt + Shift`** to structure a prompt, or speak plain English in a shell to generate a command.

<p align="center">
  <img src="docs/assets/vaak-pills.png" alt="vaak Tally Light Ceramic and Tally Dark Ceramic floating pills" width="880" />
</p>

---

## Quick Start

### 1. Install on Windows 11

1. Download **`vaak-setup-x64.exe`** from [GitHub Releases](https://github.com/amlan-pattnayak/vaak/releases).
2. Run the installer. It installs `vaak`, adds a Start Menu shortcut, and launches a 2-step **First-Run Welcome**.
3. Let the welcome guide download your starter speech model, pick your microphone, and try your first test dictation.

Once installed, `vaak` checks for updates inside **Settings → About**, so you can upgrade in one click without hunting for downloads.

> **Using WSL2 terminals?** Install the optional static `vaak-bridge` binary in your WSL distro (`~/.local/bin/vaak-bridge`) for live `herdr`, `tmux`, `Zellij`, and `Neovim` awareness. See the [User Guide](docs/HELP.md#8-modes--multi-terminal--wsl2-awareness) for setup details.

### 2. Install on Linux (x64, X11 + Wayland)

Install directly into your home directory (no `sudo` required, SHA-256 verified):

```sh
curl -fsSL https://raw.githubusercontent.com/amlan-pattnayak/vaak/main/scripts/install.sh | sh
```

Or download **`vaak-linux-x64.tar.gz`** from [GitHub Releases](https://github.com/amlan-pattnayak/vaak/releases) (or [vaak.amlan.io](https://vaak.amlan.io)) and extract it into `~/.local/share/vaak`.

- **Recommended desktop tools:** `wl-clipboard` + `wtype` (or `ydotool`) on Wayland; `xclip` (or `xsel`) + `xdotool` on X11.
- **Global `Right Alt` hotkey on Wayland:** Add your user to the `input` group (`sudo usermod -aG input "$USER"` and log back in) so `vaak` can read `evdev` key events across compositors.
- **Default offline STT on Linux:** Starts with **NVIDIA Parakeet v3 INT8** on CPU out of the box (no CUDA toolkit required), with IndicConformer 600M, SenseVoice Small, Whisper, and cloud STT available in **Settings → Models**.

### 3. Core Controls

| Shortcut | What It Does |
| :--- | :--- |
| Hold **`Right Alt`** | Push-to-talk dictation |
| Double-tap **`Right Alt`** | Hands-free dictation (tap `Right Alt` again to stop) |
| Hold **`Right Alt + Shift`** | Structured prompt mode (turns spoken thoughts into a clean AI prompt) |
| Hold **`Ctrl`**, then **`Right Alt`** | Voice command (runs a voice action; nothing is typed unless a command matches) |
| Press **`Esc`** | Cancel the current recording without pasting |
| **`Ctrl + K`** (in Settings) | Quick Jump to any page or setting |

---

## Speech & AI Models

<p align="center">
  <img src="docs/assets/vaak-models.png" alt="vaak Models page showing memory usage and one-click speech models" width="880" />
</p>

### Local Speech-to-Text (Offline, One-Click Download & Delete)

| Model | Runs On | Best For |
| :--- | :--- | :--- |
| **Whisper large-v3 turbo** | NVIDIA GPU (or CPU) | Highest overall accuracy across 99+ languages (~0.35–0.88 s on GPU) |
| **NVIDIA Parakeet v3** | CPU (INT8 ONNX) | Very fast on any PC without using VRAM; 25 European languages |
| **AI4Bharat IndicConformer 600M** | CPU (INT8 ONNX) | All 22 official Indian languages (Hindi, Bengali, Tamil, Telugu, Marathi, Kannada, Odia, Gujarati, and more) |
| **FunASR SenseVoice Small** | CPU (INT8 ONNX) | Ultra-fast Chinese, English, Japanese, and Korean |

Prefer cloud transcription? Add your own API key for **Sarvam AI**, **ElevenLabs**, **Groq**, **OpenAI**, **Hugging Face Router**, **Mistral Voxtral**, **Fireworks**, or **Together**.

### Optional AI Clean-up & Transforms

- **Off (default for everyday dictation):** Zero AI rewriting, instant local paste.
- **This PC:** Bundled local `Qwen3-1.7B` or your own **Ollama** server (`http://localhost:11434`).
- **Cloud (BYOK):** **OpenRouter**, **Cloudflare AI Gateway**, **Groq**, **OpenAI**, **Google Gemini**, **Anthropic**, **Ollama Cloud**, or any OpenAI-compatible endpoint.

---

## Smart Modes & Voice Actions

<p align="center">
  <img src="docs/assets/vaak-modes.png" alt="vaak Modes page showing routing rules and voice actions" width="880" />
</p>

`vaak` automatically picks the right mode based on the app or terminal pane you are typing in:

| Mode | When It Activates | What It Does |
| :--- | :--- | :--- |
| **`PROSE`** | Browsers, notes, email, chat (default) | Clean punctuation and natural text with filler words removed |
| **`AGENT`** | Coding agents (`claude`, `codex`, `herdr`, `agy`, `aider`, `opencode`, `gemini`) | Keeps technical identifiers, file paths, and code terms intact |
| **`STRUCTURED`** | Hold **`Right Alt + Shift`** anywhere | Turns rambling speech into a clear, structured prompt |
| **`SHELL`** | PowerShell, `cmd.exe`, or bare WSL shells (`bash`, `zsh`, `fish`) | Translates plain English into a ready-to-review shell command (never auto-executes) |
| **`RAW`** | Custom assignment | Verbatim speech-to-text with zero modification |

### Selection Voice Editing

Highlight text in any regular app (browser, Notepad, Slack, VS Code), hold **`Right Alt`**, and say:

- *"Fix grammar"* or *"Proofread this"*
- *"Make this concise"* or *"Make this formal"*
- *"Rewrite this as bullet points"* or *"Translate this to Hindi"*
- *"Explain this"* or *"Summarize this"* (opens a floating Explain popup with one-click Copy)

### Contextual Voice Actions

9 customizable plugin packs are built in for **YouTube**, **GitHub**, **Gmail**, **Slack & Discord**, **VS Code**, **Spotify**, **meetings** (Teams and Zoom mute and camera, from any app), **selection editing**, and **global launchers/media** (e.g., *"pause video"*, *"search github …"*, *"insert todo …"*). Hold the command key without speaking to see what you can say in the app in front, and check a pack you are writing in **Settings → Modes → Voice actions**. Focus-safety checks keep shortcuts from firing when your cursor is inside a text box.

---

## Thoughtful Details

<p align="center">
  <img src="docs/assets/vaak-appearance.png" alt="vaak Appearance page with live Tally Dark Ceramic pill preview" width="880" />
</p>

- **Independent Light & Dark Themes:** Run Light or Dark Settings paired with either the **Tally Light Ceramic** or **Tally Dark Ceramic** floating pill.
- **Voice-Calibrated Dictionary:** Teach `vaak` local names, jargon, or product terms using 1–3 quick voice samples and verify them live with **Test sentence**.
- **Searchable History:** Filter past dictations by app or mode, copy with instant confirmation, or replay audio clips.
- **Screen-Share Safe API Keys:** Keys are hidden on their own sub-page, masked after saving, and stored in Windows Credential Manager or Linux Secret Service (never written to plaintext config files).
- **Subtle Sound Cues & Idle Sleep:** Optional start/stop chime cues, plus automatic GPU memory unloading when idle so your VRAM stays free for other apps.

---

## Documentation

| Guide | Who It's For |
| :--- | :--- |
| [**User Guide & Shortcuts (`docs/HELP.md`)**](docs/HELP.md) | Everyday usage, voice commands, dictionary tips, and troubleshooting |
| [**Modes & Voice Actions Test Guide (`docs/modes-test-guide.md`)**](docs/modes-test-guide.md) | Spoken prompts and expected results for testing every mode |
| [**Technical Architecture (`docs/TECHNICAL_ARCHITECTURE.md`)**](docs/TECHNICAL_ARCHITECTURE.md) | System architecture, IPC, sidecars, and crate boundaries |
| [**UI Design Rules (`apps/vaak-settings/DESIGN.md`)**](apps/vaak-settings/DESIGN.md) | Tally / Gesso visual system and component standards |
| [**Contributing (`CONTRIBUTING.md`)**](CONTRIBUTING.md) | Development workflow, PR expectations, and plugin authoring |
| [**Security (`SECURITY.md`)**](SECURITY.md) | Local-first privacy model, credential storage, and reporting issues |
| [**Changelog (`CHANGELOG.md`)**](CHANGELOG.md) | Release notes and version history |

<details>
<summary><strong>Building from source &amp; workspace layout (for developers)</strong></summary>

`vaak` is a Rust + Tauri v2 workspace targeting both Windows 11 and Linux (x64):

- **`crates/vaak-core/`:** OS-agnostic pipeline, config/mode router, declarative plugin engine, Tier-0 dictionary, persistent history, shared sound/IPC/WAV utilities, and local/cloud model clients.
- **`crates/vaak-win32/`:** Windows adapters (WASAPI audio, global keyboard hook, UI Automation focus safety, `Win+V`-clean clipboard, named-pipe IPC, Windows Credential Manager).
- **`crates/vaak-linux/`:** Native Linux adapters (`cpal` warm capture, `evdev` + X11 global hotkeys, Hyprland/Sway/i3/X11 window detection, Wayland/X11 clipboard & keystroke injection, Unix-socket IPC, in-process terminal bridge).
- **`crates/vaak-hud-rune/`:** CPU-only Rune floating pill overlay (0 VRAM) and system tray (Windows + Linux).
- **`crates/vaak-cli/`:** Always-on `vaak` daemon (`vaak run`, `vaak doctor`, `vaak test-record`).
- **`crates/vaak-stt-onnx/`:** Local ONNX INT8 STT sidecar (`vaak-stt-onnx` for Parakeet v3, IndicConformer 600M, SenseVoice Small on Windows + Linux).
- **`crates/vaak-bridge/`** & **`crates/vaak-bridge-proto/`:** Shared `herdr` / `tmux` / `Zellij` / `Neovim` library (called in-process on Linux, and built as a static `musl` binary for WSL2).
- **`apps/vaak-settings/`:** Tauri v2 + React 19 settings app (`vaak-settings`) and guided First-Run Welcome (Windows + Linux).
- **`apps/vaak-installer/`:** Custom Tally Windows installer (`vaak-setup-x64.exe`).
- **`scripts/install.sh`:** SHA-256 verified per-user Linux installer (`~/.local/share/vaak`, `~/.local/bin/{vaak,vaak-settings}`, `vaak.desktop`).

A pull request into `main`, or a push to `main`, runs [`.github/workflows/build.yml`](.github/workflows/build.yml) across 9 Linux and Windows jobs, running unit tests, typechecking the React frontend, and packaging `vaak-setup-x64.exe`, `vaak-win-x64.zip`, and `vaak-linux-x64.tar.gz`.

</details>

---

<p align="center">
  Made with ❤️ in Bengaluru, Karnataka, India · <a href="LICENSE">MIT License</a>
</p>
