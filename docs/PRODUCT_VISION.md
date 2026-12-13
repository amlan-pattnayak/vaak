# `vaak` — Product Vision, Positioning & Market Strategy

**Tagline:** *The local-first voice layer for developers who live in terminals, coding agents, and desktop apps.*  
**Status:** Alpha-ready on Windows 11 + WSL2 (`vaak-setup-x64.exe` installer, `vaak.exe`, `vaak-settings.exe`, `vaak-stt-onnx.exe`, `vaak-bridge`). Core logic is OS-agnostic; the daemon is Windows-only today.  
**Model:** Free & Open-Source · $0/month local-first default · Optional BYOK cloud for LLM (OpenRouter, Cloudflare AI Gateway, Ollama Cloud, Groq, OpenAI, Gemini, Anthropic) and STT (Sarvam AI, ElevenLabs, Groq, OpenAI, Hugging Face, Mistral Voxtral, Fireworks, Together).

---

## 1. The Shift: Voice Is Becoming the Primary Input for AI-Native Engineering

Software engineering is undergoing a fundamental input shift. With CLI coding agents (`Claude Code`, `Codex`, `Antigravity CLI`, `Aider`, `OpenCode`) and multi-pane agent workspaces (`herdr`, `tmux`, `Zellij`), engineers spend less time typing syntax character-by-character and far more time **writing high-context natural-language specifications, architectural reviews, and iterative prompts**.

Humans speak at **130–160 words per minute** versus **40–70 WPM** typing — a **2.5–3× throughput advantage** — yet developers still overwhelmingly reject voice dictation. Why?

### The Four Failure Modes of Existing Dictation Tools

| Category | Examples | Why Developers Abandon Them |
| :--- | :--- | :--- |
| **Cloud Consumer Dictation** | Wispr Flow, Aqua Voice, Willow | $10–$15/mo subscriptions; audio and proprietary code context leave the machine; blind to WSL2, `tmux`, `herdr`, and Neovim modes; aggressive LLM rewriting silently alters technical phrasing. |
| **macOS-Only Indie Tools** | Superwhisper, MacWhisper | Zero Windows or Linux support — locking out the majority of enterprise, gaming-GPU, and WSL2/Linux developers. |
| **OS Built-in Dictation** | Windows `Win+H`, macOS Dictation | Clumsy focus-stealing UI, poor technical/Indian/global accent & proper-noun accuracy, zero terminal awareness, pollutes clipboard history (`Win+V`). |
| **Raw Open-Source Wrappers** | Basic Whisper scripts | No floating HUD, broken terminal paste (`Ctrl+V` fails in Linux terminals), no voice actions, no selection editing, no per-app mode routing. |

---

## 2. The `vaak` Thesis

**Developers don't want a cloud "AI ghostwriter" that hijacks their words and bills them monthly. They want a sub-second, local-first voice instrument that understands their exact engineering environment.**

`vaak` wins on five clear pillars:

### 1. Sub-Second Fidelity First, On-Demand AI Second
Most voice AI startups force every spoken sentence through an LLM, adding 1–3 seconds of latency and silently hallucinating or paraphrasing words. `vaak` **decouples everyday dictation from AI transforms**:
- **Everyday dictation (`Right Alt`):** Pure local speech-to-text (Whisper `large-v3-turbo` on GPU, or CPU INT8 ONNX via Parakeet v3, AI4Bharat IndicConformer 600M across all 22 Indian languages, or SenseVoice Small) + deterministic Tier-0 Dictionary in **~450 ms** — zero paraphrasing, zero word drift.
- **On-demand AI:** Local LLM (`Qwen3-1.7B` or local Ollama) or optional BYOK cloud providers fire *only* when you explicitly ask for them — highlighting text and saying *"make this concise"*, *"fix grammar"*, *"explain this"*, holding `Right Alt + Shift` for a Structured Agent Prompt, or speaking a plain-English shell command.

### 2. Native Developer & Multi-Terminal Awareness
`vaak` is the first voice tool engineered from day one for **split-pane terminals, WSL2, multiplexers, and Neovim**:
- Understands **`herdr`**, **`tmux`**, **`Zellij`**, and **direct PTY shells** across `Rex`, `Ghostty`, `WezTerm`, `Windows Terminal`, `Alacritty`, `Kitty`, `Rio`, and `Warp`.
- Automatically distinguishes a WSL2 coding-agent pane (`WSL · herdr · agy`) from a native Windows PowerShell pane (`Win · rex`) side-by-side inside the same terminal window.
- Harvests live **git modified filenames** to prime Whisper on the exact files you are editing right now.
- Injects surgically into **Neovim** via MessagePack-RPC (respecting Normal vs. Insert mode with atomic single-`u` undo) and enforces a hard `never_auto_execute` safety invariant on shell commands.

### 3. Voice-Calibrated Personal Dictionary (Solved for Global Accents & Proper Nouns)
Speech models routinely butcher local place names (*Koramangala*), personal names, and niche dev tools (*herdr*, *tmux*, *WezTerm*). Instead of forcing users to guess phonetic spellings, `vaak` lets you **say any tricky word 1–3 times**, listens with your real speech model, learns the exact mishearings Whisper produces for *your* voice, and compiles them into a deterministic single-pass Tier-0 rule — verified live with a one-click **Test sentence** check.

### 4. Declarative Contextual Voice Actions (Not Just Text-to-Cursor)
Voice shouldn't stop at typing. With lightweight, user-editable TOML plugin packs, `vaak` turns voice into a safe, focus-aware desktop command layer:
- **App-aware controls:** *"search rust async"* on YouTube/GitHub/Gmail, *"open file pipeline"* in VS Code/Cursor, *"pause music"* globally.
- **Selection voice editing anywhere:** Highlight any paragraph in any app and say *"make this concise"*, *"fix grammar"*, *"make this formal"*, or *"explain this"* (which opens a clean, draggable, always-on-top Tally popup with one-click copy).
- **Focus-safe by design:** Uses Windows UI Automation so voice shortcuts never accidentally fire when your cursor is inside a comment box or editor.

### 5. Private by Architecture, Lightweight by Engineering
- Runs 100% offline on a mainstream laptop GPU (verified on an RTX 4050 6 GB laptop; ~2.0 GB total disk).
- **Zero-VRAM floating HUD:** Native CPU-rendered Tally pill (no background Electron/WebView eating 500 MB RAM).
- **Clipboard hygiene:** Never leaks dictated prompts or secrets into `Win+V` Clipboard History or Windows Cloud Clipboard.
- **Zero lock-in:** Plain TOML configs, local JSON/WAV history ring buffer, optional BYOK API keys stored exclusively in Windows Credential Manager (never in `config.toml`) and isolated on a screen-share-safe sub-page.

---

## 3. Target Audience & Ideal Customer Profile (ICP)

1. **Primary ICP — AI-Native Software Engineers (Windows/WSL2 & Linux):**
   - Daily users of `Claude Code`, `Codex`, `Antigravity CLI`, `Cursor`, `VS Code`, `Neovim`, `herdr`, `tmux`, `WezTerm`, `Rex`, or `Ghostty`.
   - High privacy sensitivity (proprietary repos, enterprise laptops where cloud voice SaaS is blocked).
   - Own laptops/workstations with modern GPUs (RTX 3050/4050+, Apple Silicon, or Linux workstations).
2. **Secondary ICP — Technical Founders, Product Engineers & Researchers:**
   - Write heavy specs, PRDs, Slack/Linear updates, and emails daily; value instant selection editing (*"make this concise"*, *"explain this"*) and global proper-noun accuracy.

---

## 4. Positioning & Competitive Differentiation

```text
                    High Developer / Terminal Depth
                                  ▲
                                  │
                                  │          ★ vaak
                                  │   (Local-first, WSL2/herdr/tmux/Nvim,
                                  │    Voice-calibrated Dict, TOML Plugins)
                                  │
   Cloud SaaS ◄───────────────────┼───────────────────► 100% Local-First
   ($10–$15/mo)                   │                     ($0/mo, Private)
                                  │
       Wispr Flow                 │     Superwhisper (macOS only)
       Aqua Voice                 │     Handy
                                  │
                                  ▼
                    General Consumer Dictation
```

**One-line positioning statement:**
> *For developers who work in terminals, coding agents, and desktop apps, **`vaak`** is the free, local-first voice layer that delivers ~450 ms private dictation, voice-calibrated accuracy for your own vocabulary, and safe contextual voice actions — without subscriptions or cloud lock-in.*

---

## 5. Marketing, Distribution & Community Growth Strategy (Open-Source Playbook)

Even as a **free, open-source project**, `vaak` has strong organic distribution hooks built directly into the product:

1. **High-Signal Demo Clips ("Show, Don't Tell"):**
   - **Demo 1 (30 s):** Dictating a multi-step spec into `herdr` + `Claude Code`/`Antigravity CLI` inside `Rex` at 450 ms, switching to a split PowerShell pane and watching the pill badge flip cleanly from `WSL · herdr · agy` to `Win · rex`.
   - **Demo 2 (20 s):** Teaching a local place name (*Koramangala*) with 3 voice samples and testing it live in a sentence — instant resonance with Indian and global developers whose names/cities dictation tools always mangle.
   - **Demo 3 (20 s):** Highlighting dense text in any app and saying *"explain this"* → frameless Tally popup appears, *"make this concise"* → replaces text in place.
2. **Developer Community Launch Channels:**
   - **Hacker News (`Show HN`):** Lead with the engineering story — *"Why we built a two-process Rust dictation daemon with a zero-VRAM native pill, WSL2/herdr/Neovim bridge, and decoupled dictation vs. on-demand AI."*
   - **Targeted Communities:** r/LocalLLaMA, r/neovim, r/wsl2, r/rust, r/commandline, X/Twitter developer & AI-coding circles.
3. **Ecosystem Pull via Declarative TOML Plugins:**
   - Because plugins are plain, readable `.toml` files (`youtube.toml`, `github.toml`, `vscode.toml`, `zz-edit.toml`), power users can author and share packs for `Linear`, `Notion`, `Obsidian`, `Figma`, `Jira`, or custom internal tools via simple PRs — turning the community into a distribution flywheel.
4. **Frictionless Installation (Next Milestone):**
   - `winget install vaak` + single portable release zip with automatic `vaak-bridge` WSL setup so time-to-first-dictation drops under 2 minutes.

---

## 6. Product Roadmap & Expansion Path

| Phase | Focus | Status |
| :--- | :--- | :--- |
| **Alpha (Slices A–E + PRs #1–#15)** | Windows 11 + WSL2 daemon (`vaak.exe`), Tally Light/Dark Ceramic Rune pill, Tauri v2 Settings (`vaak-settings.exe`), custom Tally Windows installer (`vaak-setup-x64.exe`) + First-Run Welcome, one-click local ONNX & Whisper model downloader/deleter (`vaak-stt-onnx.exe`), multi-provider BYOK LLM & STT, in-app GitHub Releases updater, 8 declarative plugin packs, selection editing + Explain popup, Voice-Calibrated Dictionary, multi-terminal & `herdr`/`tmux`/`zellij` bridge. | **Shipped & Live-Verified** |
| **Public Beta** | `winget` distribution, configurable hotkeys, multi-monitor pill placement, microphone device selection & lazy open, community plugin gallery. | **Next** |
| **Cross-OS Expansion** | Native bare-Linux adapter (Wayland/X11) and macOS adapter (CoreAudio + CGEvent + Metal Whisper), reusing `vaak-core` logic. Needs the Windows-only daemon loop (`run_daemon`) made portable first. | **Planned** |

---

## 7. Key North-Star Metrics (Open-Source Product Health)

- **Speed:** Median end-to-end dictation latency **< 500 ms** on consumer laptop GPUs.
- **Accuracy:** Zero-edit acceptance rate on everyday technical dictation + > 95% accuracy on voice-calibrated proper nouns.
- **Retention:** Daily active dictations per developer and ratio of users who calibrate ≥ 3 custom words in their first week.
- **Ecosystem:** Community-contributed TOML plugin packs and terminal/multiplexer integrations.
