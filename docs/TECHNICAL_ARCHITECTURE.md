# `vaak` — Technical Architecture & Engineering Reference

**Audience:** Software Architects, Systems Engineers, and Contributors  
**Repository:** `amlan-pattnayak/vaak`  
**Primary Runtime Stack:** Rust (Workspace of 8 crates + 2 standalone Tauri v2 apps for Settings and the Windows Installer), React 19 + TypeScript + vendored Gesso UI, `whisper.cpp` (CUDA), `vaak-stt-onnx` (CPU INT8 ONNX via `transcribe-rs` / `ort`), `llama.cpp` (Vulkan / CPU), Windows Win32 APIs (`vaak-win32`), Native Linux X11 + Wayland adapters (`vaak-linux`), and `vaak-bridge` (in-process on Linux, static `musl` binary for WSL2).

---

## 1. Architectural Thesis & Design Principles

`vaak` is a **local-first, developer-native voice dictation and contextual voice-action system**. Its architecture is governed by seven core engineering principles:

1. **Strict Process Isolation (Two-Process Desktop + One-Process Linux Bridge):**
   - The always-on dictation daemon (`vaak.exe`) never loads a WebView or browser engine. Its floating pill HUD is rendered natively on CPU via **Rune** (`vaak-hud-rune`), consuming **0 MiB VRAM** and avoiding WebView memory overhead.
   - The configuration UI (`vaak-settings.exe`) is a standalone **Tauri v2** window launched on demand from the system tray (or for the frameless `--answer` popup) and exits cleanly on close.
   - Cross-OS Linux/WSL2 awareness is isolated in a tiny (~1 MB) statically linked `x86_64-unknown-linux-musl` binary (`vaak-bridge`) communicating over newline-delimited JSON-RPC via `stdin`/`stdout`.
2. **Portable Logic with Dual-OS Adapters (`vaak-win32` + `vaak-linux`):**
   - `vaak-core` holds the OS-agnostic logic (config & mode routing, Tier-0, plugin matching and the spoken-command list, pipeline policies, WAV + linear resampler, synthesized sound cues, shared IPC stream handler, history, sidecar/cloud STT & LLM clients, and target-specific `keyring` integration for Windows Credential Manager and Linux Secret Service).
   - `crates/vaak-core/src/ports.rs` defines the five core traits (`AudioCapture`, `HotkeyProvider`, `ContextDetector`, `TextInjector`, `HudOverlay`; the last has an optional `set_command_panel` for the command list, which a pill that cannot draw it leaves at the default `false`) plus shared `SelectionCapture`, `ActionOutcome`, `KeyChord`, `KeyToken`, `parse_chord`, and `.exe`-agnostic `normalize_process_name`.
   - `crates/vaak-cli/src/main.rs` compiles on both `windows` and `linux` via an internal `mod sys` facade selecting `vaak-win32` on Windows and `vaak-linux` on Linux.
   - `crates/vaak-bridge` is both a library crate (`src/lib.rs`, called in-process by `vaak-linux` strictly scoped to the focused terminal PID subtree via `get_context_for_pid`) and a static `x86_64-unknown-linux-musl` binary (`src/main.rs`, spawned over `wsl.exe --stdio` by `vaak-win32`).
3. **Decoupled Everyday Dictation vs. On-Demand AI:**
   - Everyday dictation (`prose`, `agent-light`) runs **pure Whisper + deterministic Tier-0 Dictionary** by default (`llm.apply_to_dictation = false`), delivering ~450 ms latency with zero LLM paraphrasing or word drift.
   - Local/BYOK LLMs are reserved for **explicit on-demand transformations**: selection voice editing (`zz-edit.toml`), `Right Alt + Shift` Structured Prompt (`agent-structured`), and terminal `shell-translate`.
4. **Deterministic, Single-Pass Fast Path (Tier 0):**
   - Filler removal, Whisper silence-hallucination filtering, and phonetic dictionary replacements run in **< 2 ms with 0 VRAM** using a single-pass, longest-match-first regex engine (`vaak-core/src/tier0.rs`).
5. **Defense-in-Depth Safety Invariants:**
   - **Never auto-execute shell commands:** `never_auto_execute = true` on `shell-translate` hard-blocks `Enter` at the pipeline layer (`effective_auto_send`).
   - **Focus-safety for voice actions:** Windows UI Automation (`IUIAutomation::GetFocusedElement`) checks whether keyboard focus is inside an editable control (`focus_editable`) before firing non-editable app shortcuts (like `/` or `k` on YouTube).
   - **Cross-window injection guard:** Captures foreground `HWND` on hotkey-down and verifies it before injecting; refuses cross-window paste if focus shifted and copies the text to the clipboard instead (dictation, selection replace and plugin actions; WSL bridge injections go to the original pane).
   - **Clipboard hygiene:** Marks temporary clipboard writes with Windows' `ExcludeClipboardContentFromMonitorProcessing`, `CanIncludeInClipboardHistory`, and `CanUploadToCloudClipboard` formats (the same standard used by 1Password/Bitwarden) and restores prior text using a clipboard sequence-number guard.
6. **Zero-Config Reliability & Self-Healing:**
   - Kernel-level single-instance mutex (`Local\vaak-daemon-singleton`) prevents duplicate daemons.
   - Self-healing warm WASAPI capture with rate-limited reopen cooldowns (2 s) and a `BusyGuard` prevents hotkey/audio storms after idle GPU unloads or sleep/wake.
   - Named-pipe IPC (`\\.\pipe\vaak-ipc`) handles Windows `ERROR_PIPE_BUSY` (231) with bounded retries (up to 15, 35 ms apart) and operation-scoped read timeouts (3 s by default, 60 s for Restart speech, 75 s for a voice sample or test sentence, 90 s for Replay).
7. **Single Seam for UI State (`Bridge`):**
   - Every Settings page reads and writes through a single TypeScript interface (`src/data/bridge.ts`), implemented by `createTauriBridge` (`src/data/tauri.ts`) in production and `createMockBridge` (`src/data/mock.ts`) in browser development.

---

## 2. System Topology

```mermaid
flowchart LR
    subgraph Win["Windows 11 Host"]
        subgraph Daemon["vaak.exe (Always-On Daemon)"]
            HK["WH_KEYBOARD_LL\nHotkey Hook"]
            AUD["Warm WASAPI\n48k -> 16k PCM"]
            CTX["Win32 + UIA\nContext Detector"]
            CORE["vaak-core Pipeline\nTier-0 · Plugins · Modes"]
            HUD["Rune Tally Pill\n(CPU, 0 VRAM) + Tray"]
            INJ["Win32 Injector\nClipboard / ActionExec"]
            IPC["Named Pipe Server\n\\\\.\\pipe\\vaak-ipc"]
        end

        subgraph Sidecars["Managed Local Sidecars (Lazy Idle Unload)"]
            WH["whisper-server.exe\nCUDA · Whisper Large-v3-Turbo"]
            ONNX["vaak-stt-onnx.exe\nCPU INT8 · Parakeet / IndicConformer / SenseVoice"]
            LL["llama-server.exe\nVulkan · Qwen3-1.7B Q4"]
        end

        UI["vaak-settings.exe\n(On-Demand Tauri v2 + React + Gesso)"]
        CRED["Windows Credential Manager\n(Opt-in Cloud LLM & STT Keys)"]
    end

    subgraph Linux["WSL2 / Linux"]
        BR["vaak-bridge\n(Static musl, stdio JSON-RPC)"]
        MUX["herdr · tmux · zellij · Direct PTY\nNeovim RPC · Git Repo Terms"]
    end

    HK --> CORE
    AUD --> CORE
    CTX --> CORE
    CORE <--> WH
    CORE <--> ONNX
    CORE <--> LL
    CORE --> HUD
    CORE --> INJ
    CORE <-->|"wsl.exe --stdio"| BR
    BR <--> MUX
    UI <-->|"Named Pipe + TOML"| IPC
    UI <--> CRED
    CORE <--> CRED
```

---

## 3. Workspace & Crate Map

The root Cargo workspace (`vaak/Cargo.toml`) contains 8 crates. `apps/vaak-settings/src-tauri` and `apps/vaak-installer/src-tauri` are intentionally excluded from the root workspace so Tauri's WebView dependencies and Rune's overlay loop never share a dependency graph.

| Crate / App | Target | Responsibility |
| :--- | :--- | :--- |
| `crates/vaak-core` | OS-agnostic | Hexagonal traits & shared key/selection types (`ports.rs`), atomic TOML config & mode router (`config.rs`), single-pass Tier-0 engine (`tier0.rs`), declarative TOML plugin engine, with the pack report and dry run Settings shows (`plugins.rs`), the "what can I say" list and the silent-hold rule that opens it (`command_list.rs`), pipeline policies, shell-hint & badge formatting (`pipeline.rs`), WAV encoding + linear resampler + silence trimmer + `active_ms` (`wav.rs`), synthesized PCM/WAV chimes (`sound.rs`), persisted history + WAV ring buffer (`history.rs`), shared IPC protocol & stream handler (`ipc.rs`), local sidecar & multi-provider cloud STT/LLM supervisor (`sidecar.rs`). |
| `crates/vaak-bridge-proto` | OS-agnostic | Shared JSON-RPC wire structs (`BridgeRequest`, `BridgeResponse`, `WslContext`, `InjectParams`, `NvimNormalPolicy`) shared across `vaak-win32`, `vaak-linux`, and `vaak-bridge`. |
| `crates/vaak-bridge` | Linux (library + static `musl` binary) | Terminal context & injection bridge (`src/lib.rs` called in-process on Linux with focused-PID subtree scoping & per-client `tmux` targeting; `src/main.rs` static musl wrapper for WSL2): `herdr`, `tmux`, `zellij`, direct `/proc` PTY scanner, git branch & modified-file term harvester, and MessagePack-RPC Neovim integration. |
| `crates/vaak-win32` | Windows | Win32 adapters: `SingleInstanceGuard` kernel mutex, `WH_KEYBOARD_LL` hotkey hook + key-capture tap, self-healing warm WASAPI capture with anti-aliased 48 kHz→16 kHz resampler, `PlaySoundW` sound cues, foreground + UIA `focus_editable` detector, `Win+V`-clean staged clipboard + `capture_selection_text`, `Win32ActionExecutor`, named-pipe IPC server, distro-agnostic `WslBridgeClient`, and GDI fallback pill. |
| `crates/vaak-linux` | Linux (X11 + Wayland) | Native Linux adapters: `flock` `SingleInstanceGuard`, warm `cpal` 0.15 audio capture, `evdev` (Wayland + X11) + `x11rb` keymap fallback hotkeys, Hyprland/Sway/i3/X11 active-window + PID detector, Wayland (`wl-copy`/`wtype`/`ydotool`) & X11 (`xclip`/`xsel`/XTest/`xdotool`) clipboard & action executor with write/exit verification, `UnixListener` IPC server (`$XDG_RUNTIME_DIR/vaak-ipc.sock`), `/proc` + `nvidia-smi` memory telemetry, non-blocking `cpal` sound cues, and PID-scoped in-process `WslBridgeClient`. |
| `crates/vaak-hud-rune` | Windows + Linux | CPU-only Tally Light Ceramic & Dark Ceramic floating pill overlay (sRGB→linear color space, exact Phosphor bold icons, broadcast-ballistics 12 ms rise / 300 ms fall peak meter), the command list in a second window of its own beside the pill, and system tray menu. |
| `crates/vaak-cli` | Windows + Linux | Always-on `vaak` daemon (`vaak run`, `vaak doctor`, `vaak test-record`), using `mod sys` to pair `vaak-core` + `vaak-hud-rune` with `vaak-win32` or `vaak-linux`. |
| `crates/vaak-stt-onnx` | Windows + Linux | Standalone local CPU INT8 ONNX STT HTTP sidecar (`vaak-stt-onnx`, `transcribe-rs` + `ort`, with `-Wl,-rpath,$ORIGIN` on Linux for bundled `libonnxruntime.so`) running NVIDIA Parakeet v3, AI4Bharat IndicConformer 600M, and FunASR SenseVoice-Small over `/health` + `/inference`. |
| `apps/vaak-settings` | Windows + Linux (Tauri v2) | Standalone React 19 + TypeScript + vendored Gesso settings window, 2-step First-Run Welcome, one-click model downloader/deleter, SHA-256 verified GitHub Releases updater (`updater.rs`, Windows `.exe`/`.zip` + Linux `.tar.gz` rollback), screen-share-safe Providers & API keys sub-page, and frameless always-on-top Explain popup (`vaak-settings --answer`). |
| `apps/vaak-installer` | Windows (Tauri v2) | Custom Tally Windows installer (`vaak-setup-x64.exe`) embedding `vaak-win-x64.zip`, Start Menu shortcuts, Add/Remove Programs uninstall registration, and optional WSL2 `vaak-bridge` installation. (Linux installs via `scripts/install.sh` + `vaak-linux-x64.tar.gz`.) |

---

## 4. End-to-End Dictation & On-Demand AI Pipeline

### 4.1 Hotkey Capture & Context Resolution (< 10 ms)
1. `WH_KEYBOARD_LL` intercepts the primary hotkey (`Right Alt`, hard-coded). While vaak is active it is swallowed so Windows menu accelerators and keytips never fire; while paused it passes through untouched (AltGr layouts, Alt menus). The swallow/pass decision is fixed per press, so a pause toggled mid-press never leaves Alt stuck. Pausing cancels a recording in progress (hold or hands-free), and a Right Alt still held after unpause is ignored until it is released. Idle sleep is not pause.
   - **Hold-to-talk:** Press to start, release to transcribe.
   - **Double-tap:** Hands-free toggle mode (window from `hotkeys.double_tap_ms`, default `300 ms`, applied live on config reload).
   - **`Right Alt + Shift`:** Structured Prompt override (`agent-structured`).
   - **`Ctrl + Right Alt`:** Voice command (`RecordIntent::Command`). The intent is fixed by the modifiers held when Right Alt goes down (Ctrl wins over Shift). A command is hold-to-run only and never becomes hands-free. The daemon matches the words with `PluginRegistry::match_command` and never pastes them as dictation (a matched action may still paste its own payload): with no match, no selection, Clean-up off for an edit, or Ctrl/Shift still held 1.2 s after the daemon starts waiting for their release (which is after transcription and matching, not when the recording ends), it shows a warning, records the words in History and stops. On Linux (evdev) held modifiers are tracked per device and per side under one lock, and devices that have Ctrl or Shift but no Right Alt are listened to for their modifiers only. On Windows the hook reads the physical Ctrl and Shift state as Right Alt enters it and sends that snapshot with the key, so the intent cannot change if a modifier is released before the state-machine thread runs. The Left Ctrl that AltGr layouts generate with Right Alt (scan-code bit `0x200`) is not counted: the real Left Ctrl state is the one read just before that generated key. The `Esc` suppression is owned by the hook alone (`EscGate`): it is armed when a command chord goes down and ended on Right Alt up, the state-machine thread never writes it, and a new `Esc` press is swallowed only while Ctrl is still held and Settings is not recording a key. `Esc` is swallowed for the whole press (auto-repeats and key-up included) during a command recording, so the cancel is not seen as `Ctrl+Esc`. On Linux nothing is grabbed, so the chord also reaches the focused app.
   - **`Esc`:** Cancels recording immediately without injecting.
   - **Keys are not configurable yet:** `Right Alt`, `Shift` and `Ctrl` (left or right) and `Esc` are hard-coded in `vaak-win32/src/hotkey.rs` and `vaak-linux/src/hotkey.rs`. `hotkeys.primary`, `hotkeys.structured_modifier` and `hotkeys.cancel_key` exist in `config.toml`, but nothing reads them (Settings → Input shows the fixed keys read-only); only `hotkeys.double_tap_ms` is honored.
2. On key-down, `Win32ContextDetector` captures `process_name`, `window_title`, `hwnd`, and UIA `focus_editable`.
   - **Linux:** `LinuxContextDetector` has no synchronous focus query, so `vaak-linux/src/focus.rs` runs a listener thread on the AT-SPI accessibility bus (`object:state-changed:focused`). When an object gains focus it reads the object's role and state set once and stores `editable` (the `EDITABLE` state, never for a terminal role) with the owning pid; key-down only reads that stored value, and uses it only when both pids are known and equal to the active window's. `GetState` is decoded as two bitmask words (state `n` = bit `n & 31` of word `n >> 5`). It fails to `false` when there is no accessibility bus, the window is unidentified, or the app exposes no tree (many toolkits and Chromium/Electron publish one only when accessibility is enabled), and it never enables accessibility itself. Not yet verified on a real desktop.
3. If `process_name` is in `TERMINAL_PROCESSES` (`rex.exe`, `wezterm-gui.exe`, `windowsterminal.exe`, `wt.exe`, `ghostty.exe`, `alacritty.exe`, `kitty.exe`, `rio.exe`, `warp.exe`, `tabby.exe`, etc.) **and** `!is_windows_shell_title(&window_title)`:
   - `vaak` queries `WslBridgeClient::get_context()` over the persistent `wsl.exe --stdio` pipe.
   - The `is_windows_shell_title` guard ensures split-pane terminals (e.g., Rex hosting WSL `herdr` on the left and Windows PowerShell on the right) do not falsely attribute a Windows PowerShell pane to a background WSL session.
4. `resolve_mode()` picks the active mode in strict precedence order:
   `Structured override (Right Alt + Shift)` → `Terminal / Multiplexer command match (e.g. claude, agy, herdr, zsh)` → `Windows shell (standalone powershell.exe / pwsh.exe / cmd.exe, or a Windows shell tab in a terminal)` → `Windows process match` → `Default mode (prose)`.

### 4.2 Audio Capture & Speech-to-Text
- Warm WASAPI captures system microphone input and resamples to **16 kHz mono f32 PCM**.
- On stop, `trim_silence()` strips leading/trailing silence and `encode_wav_16khz()` builds an in-memory WAV buffer.
- `DictionaryConfig::build_whisper_prompt(dynamic_terms)` constructs a concise priming prompt combining user dictionary terms and up to 15 live modified filenames from the active git repository (`repo_terms`).
- Audio is sent to local `whisper-server.exe` (CUDA `ggml-large-v3-turbo-q5_0.bin`, ~350–650 ms), local `vaak-stt-onnx.exe` (CPU INT8 Parakeet v3, IndicConformer 600M, or SenseVoice Small), or opt-in cloud STT providers (Sarvam AI, ElevenLabs, Groq, OpenAI, Hugging Face Router, Mistral Voxtral, Fireworks, Together, or Custom).

### 4.3 Declarative Plugin Matching vs. Dictation
Before pasting text, `PluginRegistry::match_intent()` evaluates enabled TOML packs in `%APPDATA%\vaak\plugins\`:
- Matches by process name + window title substrings (app-specific packs run before global `zz-*.toml` packs).
- Uses **longest-prefix trigger matching** across every pack that matches the window: all eligible triggers are ranked together, longest first (most words, then most letters), and equal triggers keep pack order (app packs before the `zz-` global ones). So "search google …" is the global launcher even inside Gmail, on both keys, while Gmail's own "search mail …" and plain "search …" still go to Gmail. Matching is on whole words, ignoring case and the punctuation Whisper scatters between them (`, . : ; ! ? - – — …`; hyphens count as spaces, apostrophes don't), with the payload taken from the original text so its capitals are kept. Only if nothing matches, a second pass accepts a short, explicit list of first-word mishearings (`FIRST_WORD_ALIASES`: made/maid → make, fixed → fix, summarise → summarize) for triggers of two or more words, and only when the utterance is the whole trigger; an action with `require_payload = true` is the exception and may have its payload after the misheard trigger (`match_trigger` reports `via_alias`, `match_pass` decides). It enforces `allow_in_editable` against UIA `focus_editable` (true only for a UIA Edit control or a writable `ValuePattern`; Chromium's Document pages don't count).
- Terminals report `focus_editable = false`, so `allow_in_editable` doesn't protect them. While a terminal or unidentified window is focused (`kind != WindowsNative`), both matchers skip actions with a `read_selection` step; such utterances are pasted as dictation (or refused on the command key).
- The dictation key (`match_intent`) matches only triggers of two or more words, in every app and every pack; one-word triggers ("google …", "pause") match only on the command key (`match_command`). The rule lives in the matcher, not in the pack files, so it also applies to packs already installed and to packs users write.
- An executor returns `ActionOutcome`: `Executed`, one of the two clipboard fallbacks (window changed, elevated window), or `Failed(ActionFailure)` when a step could not be carried out. `Failed` stops the action there and is shown as a warning and recorded as failed. Earlier steps stay done (pasted text stays pasted, and anything an earlier paste left on the clipboard stays), and no fallback copy of the payload is made. The reasons: `Launch` (the browser launcher did not start, or the URL template is not a web address; a launcher that starts is all that can be known), `Keys` (Linux: no key tool could send the chord, and no copy is attempted; Windows: the window refused the keys and no copy was made), `WindowChanged` (another app was in front and no copy was made, because there was no text or the copy failed), `ModifierHeld` (Ctrl or Shift was still physically held `STEP_MODIFIER_WAIT_MS` after a keystroke step was due). The modifier check runs before every keystroke step; it is a check just before the keys go out, not a lock.
- Linux selection capture (`capture_selection_text`) reads PRIMARY first and falls back to a `Ctrl+C` probe through the clipboard. The probe writes its sentinel only when the clipboard is known to hold plain text and nothing else (type list from `wl-paste --list-types` / `xclip -t TARGETS`), because `wl-copy`, `xclip` and `xsel` can each offer one type at a time, so nothing else could be put back. Otherwise it writes nothing and compares the text before and after. Text counts as the selection only with evidence the app just copied it (the sentinel is gone, the text differs, or the clipboard is known to have held no text); otherwise the result is `SelectionCapture::Unclear`, which the daemon refuses with a warning on both keys, so unrelated clipboard text is never sent to the Clean-up model and the spoken words are never typed over a possible selection. "Nothing selected" needs evidence too: a failed read after `Ctrl+C` is `Unclear` unless the clipboard verifiably offers no text. A type-list query that fails or is refused is "unknown", not "empty". Empty is accepted only from `wl-paste`'s "Nothing is copied", or from `xclip`'s "TARGETS not available" together with the X server reporting no CLIPBOARD owner (`xclip` prints the same message when an owner refuses the query). A successful read of empty text (`Some("")`) is kept distinct from a failed read (`None`). With nothing selected the clipboard is untouched. After a copy, text that was read before is restored, but only if the clipboard still holds what the probe read. Nothing is ever cleared: an empty clipboard, or non-text content such as an image, ends up holding the copied selection. The paste path (`inject`) still restores text only.
- Turning on key capture (Settings recording a key) cancels a recording in progress on Windows and on Linux evdev, because during capture every key, the Right Alt release included, goes to Settings. On Linux the flag, the cancel and each listener's state change and event send all happen under the state-machine lock, so the daemon receives events in the order the state changed. The Linux X11 keymap fallback has no key capture and is left alone.
- Triggers may contain typed slots (`{name:number}`, `{name:number:1-9}`, `{name:a|b}`), parsed once per trigger into words and slots (`parse_trigger`). The matcher resolves slot values into `send_keys`, `paste_template` and `open_url` (`resolve_slots`), so executors still receive a fully resolved plan and no spoken free text ever reaches a keystroke: a number slot yields digits, a choice slot a word from the pack's own list. A slotted trigger must account for the whole utterance unless the action requires a payload; a slot does not count as a word for the dictation key's two-word rule; a chord built from a slot that `parse_chord` rejects makes the trigger not match. `load_dir` reports slot mistakes per trigger and leaves out only that trigger.
- Both executors ask, just before every step that sends input (`send_keys`, a paste, `press_enter`) and after that step's modifier wait, whether the app the command was aimed at is still in front. The plan says which steps send input (`step_sends_input`) and which app each is meant for (`step_target`): the start app, the app named by the latest `focus_app` / `wait_for_window`, the origin window after `restore_focus`, or unknown after `open_url`. With an unknown target nothing is sent, and `step_problem` leaves such an action out at load. The entry guard applies only if some input step targets the start app (`needs_start_app_at_entry`), so a command that first switches to an app it names runs from anywhere. Executors only list open windows front to back (`EnumWindows` minus invisible, cloaked, untitled and vaak's own; `_NET_CLIENT_LIST_STACKING` on X11); `ports::pick_window` chooses. A focus request is never trusted: Windows (`SetForegroundWindow`, retried once after a no-op key event so that vaak is the process that received the last input) and X11 (`_NET_ACTIVE_WINDOW`) are both followed by re-reading the window in front, and a mismatch is `Failed(FocusRefused)`. Wayland cannot do this and fails the same way. "The app" is the start window or another window of the same process (`ports::same_target_app`), because a command's own keys may open a dialog; the first check, before any step, is still against the exact window. When a step is refused, a clipboard fallback is reported only if text was really copied: `ExecutionPlan::text_to_recover` gives the payload while a paste step is still to come, a paste step copies what it had rendered, and otherwise the outcome is `Failed`. This is a check, not a lock, and it does not know which window of an app, or which control in it, has focus.
- Supported `ActionStep` primitives:
  - `send_keys` (arbitrary chords, arrows, media keys `MediaPlayPause` / `MediaNext` / `MediaPrev` / `VolumeMute`)
  - `wait_ms`
  - `paste_payload` / `press_enter`
  - `open_url` (RFC 3986 percent-encoding, strict `http(s)://` allowlist, launched via `rundll32 url.dll,FileProtocolHandler`)
  - `paste_template` (`{{payload}}`, `{{clipboard}}`, `{{date}}`, `{{time}}`)
  - `focus_app { processes, window_title_contains }` (brings an open window of another app forward; never launches), `wait_for_window { processes, window_title_contains, timeout_ms }` (waits for one to be in front, capped at `WAIT_FOR_WINDOW_MAX_MS`), `restore_focus` (back to the window in front when the executor started, also attempted on any early stop of a plan that contains it)
  - `read_selection` (safely captures selected text via `Ctrl+C` with clipboard backup/restore)
  - `llm_transform { system_prompt, output: Replace | Clipboard }` — replaces selection in place, or writes `last_answer.json` + clipboard and launches the frameless Tally popup (`vaak-settings.exe --answer` with `CREATE_NO_WINDOW`).

**When packs are read.** The daemon reads the packs folder at startup, on `ReloadConfig`, and at a key press when the folder has changed: `packs_fingerprint` (each `.toml` file's name, size and modified time) is taken before every read and compared at `StartRecording`, so a pack saved in a text editor is in force at the next press. A read that fails is not recorded as seen and is tried again. Only regular files are opened; a file that cannot be parsed, and an action or trigger that cannot run, is left out and kept as a `PackProblem` (`problems()`), while the rest of the folder still loads.

**Whole-utterance rule.** A trigger with slots, and an action whose steps switch to or wait for another app, must account for the whole utterance unless the action has `require_payload = true`: "go to line 240 of the contract" and "Teams video call moved to Friday" stay sentences.

**The "what can I say" list (`command_list.rs`).** `PluginRegistry::commands_for` lists, for the window in front, each eligible action with the first of its triggers that the real matcher (`match_command`) would run there, so every row is a command that works at that moment. The daemon shows the short list (`SHORT_ROWS` = 6) through `HudOverlay::set_command_panel` when the command key has been held for `SilentHold::OPEN_AFTER_MS` (600 ms) with nothing above `SPEECH_RMS` after the first `IGNORE_MS` (the start sound). On release, a recording with the list up and under `SPOKEN_MS` of sound (`wav::active_ms`) closes the list and is not sent to speech-to-text. Saying `MORE_WORD` ("more") shows the full list, which stays until the next command or for `PINNED_LIST_MS` (20 s). Only the Rune pill draws the list; the GDI fallback keeps the trait's default.

**Pack authoring (Settings → Modes → Voice actions).** Settings loads the same folder with the same code and never asks the daemon: `get_pack_report` returns `PluginRegistry::report()` (each pack's file, each action's ways of saying it that run, and its problems, plus the files that are not packs) with a `revision` made from `packs_fingerprint`; `try_voice_command` returns `try_words()`, a dry run of typed words against a described window for both keys, as the steps that would run or the reason nothing would; `open_pack_file` opens a pack by bare file name from that folder only. Nothing in a dry run reaches an executor.

### 4.4 Tier-0 Single-Pass Dictionary Engine (`vaak-core/src/tier0.rs`)
1. Drops known Whisper silence hallucinations (`"thank you."`, `"thanks for watching."`, `"you"`).
2. Strips unambiguous spoken fillers (`um`, `uh`, `er`, `hmm`).
3. Applies `phonetic_map` in a **single-pass, longest-match-first** combined regex:
   - Treats spaces and hyphens interchangeably (`kora mangala` matches `kora-mangala`).
   - Uses smart word boundaries (only adds `\b` on alphanumeric edges so `C++`, `.env`, and `$1` match safely).
   - Single-pass replacement guarantees zero cascading overwrites.

### 4.5 Local & Cloud LLM Guardrails (`vaak-core/src/sidecar.rs`)
When an on-demand AI transform (or opt-in dictation cleanup) invokes local `llama-server.exe` (`Qwen3-1.7B-Q4_K_M`, Vulkan), local Ollama, or an external provider (OpenRouter, Cloudflare AI Gateway, Groq, OpenAI, Google Gemini, Anthropic, Ollama Cloud, LM Studio, or Custom):
- Local `llama-server.exe` launches with `-np 1 --cache-reuse 0 --slot-prompt-similarity 0.0 --no-context-shift --flash-attn off` to eliminate KV-cache bleed across independent requests on small models.
- Cleanup outputs (`judge_cleanup`) reject `<think>` / prompt-template leaks, severe truncation (< 65% word retention), repetition loops, unexpected non-Latin script glitches, and excessive novel-word hallucination (> 35% novel tokens), falling back to Tier-0 text.
- Transform outputs (`SHELL`, `STRUCTURED`) run through `judge_transform` (unwrapping code fences + shell prompt prefixes for `SHELL`, preserving embedded fenced code blocks for `STRUCTURED`, skipping length/novel-word ratio checks while keeping empty/echo/loop/script guards), and `shell-translate` appends an `Active shell: <hint>.` instruction matching PowerShell, `cmd.exe`, or WSL `bash`/`zsh`/`fish`.

### 4.6 Surgical Text Injection
1. **Neovim RPC (via `vaak-bridge`):** Connects to `$XDG_RUNTIME_DIR/nvim.<pid>.0` over MessagePack-RPC; calls `nvim_paste` in Insert/Replace/Terminal mode, or atomic `nvim_put` (single `u` undo block) in Normal mode.
2. **tmux / Zellij (via `vaak-bridge`):** Injects via `tmux load-buffer -b vaak` + `paste-buffer -p -d` (bracketed paste) or `zellij action write-chars`.
3. **Windows / Terminal Fallback (`vaak-win32/src/clipboard.rs`):** Stages text to the Win32 clipboard with `Win+V` & Cloud Clipboard exclusion flags, verifies `HWND` hasn't changed, sends `Ctrl+Shift+V` for terminals or `Ctrl+V` for native apps — then, if Dictate and send is on and the mode allows it (`effective_auto_send`), `Enter` after a 60 ms (native) / 120 ms (terminal) settle, only if the same window is still in front — and restores the user's prior clipboard text if the clipboard sequence number hasn't changed.

---

## 5. Multi-Multiplexer Cross-OS Bridge (`vaak-bridge`)

`vaak-bridge` is a zero-dependency static Linux binary (`x86_64-unknown-linux-musl`) spawned lazily by `WslBridgeClient` on the user's default WSL distro (resolving `~/.local/bin/vaak-bridge` first, then `/usr/local/bin/vaak-bridge`, then `$PATH`).

Context discovery runs in 4 tiers:
1. **`herdr`:** Invokes `herdr pane current`, parsing `pane_id`, active `agent` (`agy`, `claude`, `codex`, etc.), and `foreground_cwd`.
2. **`tmux`:** Invokes `tmux display-message -p`, walking `/proc/<pid>/task/<pid>/children` to find the deepest foreground process (unwrapping `node`/`bun`/`python` launchers to recognize `claude`, `codex`, `herdr`, `aider`, `opencode`, `gemini`, `agy`, `amp`, `goose`).
3. **`zellij`:** Invokes `zellij list-sessions --no-formatting` and enriches with PTY leaf process + git context.
4. **Direct PTY:** Scans `/proc` for active `/dev/pts/*` interactive shells or CLI agents (filtering out `vaak-bridge` itself), harvesting git branch, modified filenames, and Neovim sockets.

---

## 6. IPC, Configuration & UI Seam

- **Config Persistence:** Atomic write-via-temp-rename (`*.toml.tmp` → `*.toml`) in `%APPDATA%\vaak\` (Windows) or `~/.config/vaak/` (Linux): `config.toml`, `dictionary.toml`, `modes/*.toml`, `plugins/*.toml`, `history/history.json`, `history/audio/<id>.wav`.
- **IPC (`\\.\pipe\vaak-ipc` on Windows, `$XDG_RUNTIME_DIR/vaak-ipc.sock` on Linux, or `vaak-ipc-<user>.sock` in the temp folder when that variable is unset):** Newline-delimited JSON (`GetStatus`, `ReloadConfig`, `Replay`, `PasteAgain`, `RestartSpeech`, `StopSpeech`, `StopLlm`, `SetPaused`, `Quit`, `RecordSample`, `TestDictionary`, `SubscribeLevels`, `SubscribeKeys`), handled by shared `vaak_core::ipc::handle_ipc_stream`.
- **Voice-Calibrated Dictionary Flow:** `RecordSample` uses smart VAD endpointing (auto-stopping `audio.vad_min_silence_ms` after speech ends; default 550 ms) and unprimed Whisper inference to discover raw mishearings; `TestDictionary` runs primed Whisper + Tier-0 on a spoken sentence to verify rules live (auto-stopping 150 ms later than a voice sample).
  - "Speech" here means a capture block whose linear RMS level (mono `f32` at the device rate, before resampling; 0.0–1.0) reaches `audio.vad_threshold`, which `vaak-cli` clamps to `0.008`–`0.03` (default `0.03`). `audio.vad_min_silence_ms` (kept within 250–3000 ms, with a `[VAD]` log note when outside) is read at the start of each recording, so a config reload applies to the next one. Ordinary hotkey dictation uses neither setting.
- **UI Design System:** Documented in [`apps/vaak-settings/DESIGN.md`](../apps/vaak-settings/DESIGN.md) (Tally direction, vendored Gesso primitives, ink accent + 3 reserved semantic hues: red `--vaak-live`, green `--vaak-level`, amber `--vaak-cloud`, critically damped `--spring` motion).

---

## 7. Build, Verification & CI

GitHub Actions (`.github/workflows/build.yml`) runs 9 jobs on a push to `main`, a pull request into `main`, or a manual `workflow_dispatch` (a push to any other branch runs nothing) across `windows-latest` and `ubuntu-24.04` (required for glibc 2.39 compatibility with `ort-sys 2.0.0-rc.12`; the WSL bridge job alone uses `ubuntu-latest`), and `.github/workflows/release.yml` publishes tagged GitHub Releases with `SHA256SUMS.txt`:
- **Windows Daemon (`vaak.exe`):** Runs `cargo test -p vaak-core -p vaak-bridge-proto -p vaak-win32` and builds `vaak.exe`.
- **Windows ONNX STT Sidecar (`vaak-stt-onnx.exe`):** Runs `cargo test -p vaak-stt-onnx` and stages `vaak-stt-onnx.exe` + `DirectML.dll` / runtime DLLs.
- **Windows Settings (`vaak-settings.exe`):** Runs `tsc -b && vite build` (Settings + Installer UIs) and compiles Tauri v2 `vaak-settings.exe`.
- **Windows Installer (`vaak-setup-x64.exe` + `vaak-win-x64.zip`):** Packages binaries into the portable zip and embeds it into `apps/vaak-installer`.
- **Linux WSL2 Bridge (`vaak-bridge`):** Runs `cargo test -p vaak-core -p vaak-bridge-proto -p vaak-bridge` and builds static `x86_64-unknown-linux-musl` `vaak-bridge`.
- **Linux Daemon (`vaak`):** Runs `cargo test -p vaak-core -p vaak-bridge-proto -p vaak-bridge -p vaak-linux` and builds native Linux `vaak`.
- **Linux ONNX STT Sidecar (`vaak-stt-onnx`):** Runs `cargo test -p vaak-stt-onnx` and stages `vaak-stt-onnx` + `libonnxruntime.so`.
- **Linux Settings (`vaak-settings`):** Builds the frontend, compiles Tauri v2 Linux `vaak-settings`, and runs its Rust tests (`cargo test --release --bin vaak-settings`).
- **Linux Archive (`vaak-linux-x64.tar.gz`):** Validates `scripts/install.sh` syntax (`sh -n`) and packages `vaak`, `vaak-settings`, `vaak-stt-onnx`, `libonnxruntime.so`, and `vaak.svg`.
- **Not covered by tests:** CI does not run `cargo test --workspace`; `vaak-cli`, `vaak-hud-rune`, `apps/vaak-installer/src-tauri`, and the React frontend currently have no dedicated unit test suites (frontend is typechecked via `tsc -b`). `apps/vaak-settings/src-tauri` has a few, run by the Linux Settings job only.
