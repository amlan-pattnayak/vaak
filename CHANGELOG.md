# Changelog

All notable changes to **vaak** are documented here.

## [Unreleased]

### Added
- **Check a pack you are writing, in Settings.** Modes → Voice actions now has a "Try a command" box: type what you would say, choose the app in front, and see what each key would do, step by step, or why nothing would run. Nothing is sent to any app. Mistakes in a pack file are shown on the pack, under the command they belong to, and a file that cannot be read is listed with the reason. Home lists them under "Needs a look", and a pack's file opens from its row. Each command also lists every way of saying it that works.
- **See what you can say.** Hold the command key (`Ctrl + Right Alt`) without speaking and, after about half a second, a short list of the commands for the app in front appears beside the pill, each with what it does. Say one, or let go to close it. Say *"more"* and let go for the larger list (the rest are in Settings if they do not all fit), including the ones that work in any app; that list stays up until your next command. Every row is a command that would run at that moment: packs you have switched off and commands that stand down in a text box are left out. Commands for every app are listed with web searches first and selection editing last; a pack can set `order` to choose its place. The list needs the default (Rune) pill.
- **Commands that act on another app.** Three new steps for packs: `focus_app` brings an open window of a named app to the front, `wait_for_window` waits for one, and `restore_focus` returns you to where you were. A new built-in pack, `zz-meetings.toml`, uses them: say *"mute teams"*, *"teams camera"*, *"mute zoom"* or *"zoom camera"* from any app. The app must already be open. Not available on Linux under Wayland.
- **Commands that take a number or a choice.** A trigger in a pack can now have a slot, such as `"go to line {n:number}"` or `"scroll page {way:up|down}"`, and its steps use the value as `{{n}}`. Numbers can be said as digits or in words. The VS Code pack gains *"go to line <number>"* (new installs; packs you already have are not overwritten). See "Commands that take a number or a choice" in the Help.
- **Voice command key (`Ctrl + Right Alt`):** Hold `Ctrl`, then `Right Alt`, to speak a voice action. Nothing is typed unless a command matches (a matched command may type its own text, such as a search query); with no match the pill says so and History (if on) keeps them. One-word global commands (`google …`, `youtube …`) also match in terminals on this key.

### Changed
- **A pack file saved by hand takes effect on the next key press.** Before, vaak read the packs again only when Settings changed something, so an edit made in a text editor needed a restart.
- **A pack may no longer send keys or paste straight after `open_url`.** Opening a page does not prove the browser came forward, so the input could land in another app. Add a `wait_for_window` step naming the browser before it. A pack that does not is left out, and the daemon log says why. No built-in pack is affected.
- **Plain `Right Alt` now runs only voice commands of two or more words** (*"search google …"*, *"pause video"*, *"make this formal"*). One-word commands (*"google …"*, *"pause"*, *"search …"*, *"reply"*) are typed as ordinary dictation there and need the command key (`Ctrl + Right Alt`). This stops sentences that begin with a trigger word from being taken as commands. Before, one-word commands ran on plain `Right Alt` everywhere except global ones in terminals.

- **The longest matching voice command now wins across all packs**, not only inside one pack. Inside Gmail, GitHub, Slack or YouTube, *"search google …"* on the command key now opens a Google search, as it already did on plain `Right Alt`; before, the app's own one-word *"search"* took it and searched for "google …" inside the app. The app's own commands (*"search mail …"*, plain *"search …"*) are unchanged.

- **Every built-in voice command now has a form of two or more words**, so all of them can run on plain `Right Alt`: Gmail gains *"reply with …"* and *"reply to this …"*, Spotify gains *"pause song"*, *"resume song"*, *"pause spotify"*, *"resume spotify"* and *"play spotify"*. Packs already installed keep their files and do not get these.
- **A hint when a one-word command is typed.** If a short utterance (four words or fewer) is typed by plain `Right Alt` but would have run on the command key, the pill says "Typed — hold Ctrl for a command" and History notes it.

### Fixed
- **A voice command no longer types into another app if you switch part-way through.** On Windows the window was checked only when a command started, so the pasted text or the Enter of a longer command could land elsewhere. vaak now checks which app is in front before each keystroke and paste, on Windows and Linux, and stops if it is a different one. Limits: a switch between two windows of the same app is not noticed; steps that follow an `open_url` step are not checked, since the browser is meant to come forward; and on Linux desktops where vaak cannot read which window is in front, commands run as before.
- **"Copied to clipboard" is only said when something was copied.** A command with no text to hand over (such as *"pause"* or *"go to line 240"*) that was stopped by a window change or an administrator window used to claim a copy, and on Windows could empty the clipboard. It now says *"Window changed — command stopped"* or *"Couldn't send the keys"*.
- **Linux:** a command whose final Enter was held back because the window changed, or could not be sent, is no longer reported as done.
- **The update check now looks at every release, not only the most recently published one.** It offers the newest version you can install, so a stable release is still offered when a beta was published after it.
- **A voice command that could not run is no longer reported as done.** If the browser launcher does not start, or (on Linux) no key tool can send the keys, the pill says so and History records the command as failed, noting that earlier steps of the command may have run. Before, the pill said Done and History said "pasted".
- **Linux:** a selection command ("make this formal", "explain this") with nothing selected no longer changes the clipboard. Before, it could leave the text `__vaak_sel_probe__` on an empty clipboard, or replace a copied image or file with it. When something is selected, text that was on the clipboard is put back; an empty clipboard, or a copied image, ends up holding the selected text, because there is nothing vaak can put back. If vaak cannot tell whether text is selected (the clipboard already holds the same text along with other formats, or it cannot be read), it now says *"Couldn't read the selection — nothing edited"* and does nothing, instead of guessing.
- **Linux:** a command that only opens a web page ("search google …") now opens it even if you switched windows while speaking, as on Windows. Before, it was dropped and the search words were copied to the clipboard.
- **Linux:** History now labels a voice command `plugin:pack:action`, the same as on Windows (it was `plugin:pack.action`).
- **A voice command stops if `Ctrl` or `Shift` is held when its next keystroke is due**, instead of sending a different shortcut. vaak waits about a third of a second for the key to be released first. The command may have partly run; the pill and History say so.
- **Linux:** plugin templates are now expanded. `open_url` expands `{{query}}` and `{{payload}}`; `paste_template` expands `{{payload}}`, `{{date}}`, `{{time}}` and `{{clipboard}}`. Any other placeholder is left as written.
- **Linux:** `focus_editable` is detected through AT-SPI where the app publishes accessibility data, instead of always being false.

## [0.2.0-alpha.1] - 2026-12-14

### Added
- **Native Linux Desktop Support (x64, X11 + Wayland — `crates/vaak-linux`):**
  - Full Linux port of the `vaak` daemon, CPU-only Tally floating pill & tray (`vaak-hud-rune`), ONNX INT8 STT sidecar (`vaak-stt-onnx` with bundled `libonnxruntime.so`), and Tauri v2 Settings app (`vaak-settings`).
  - `cpal` warm audio capture, `evdev` (Wayland + X11) and X11 keymap fallback hotkeys, Hyprland/Sway/i3/X11 active-window detection, Wayland (`wl-copy`/`wtype`/`ydotool`) and X11 (`xclip`/`xsel`/XTest/`xdotool`) clipboard & action execution with strict write/exit verification, Unix-socket IPC (`$XDG_RUNTIME_DIR/vaak.sock`), Linux Secret Service (`libsecret`) API key storage, and synthesized `cpal` listening chimes.
  - In-process `vaak-bridge` integration strictly scoped to the focused terminal window's PID subtree (including per-client `tmux` targeting so plain terminals or side-by-side multiplexers never cross-inject).
  - One-line SHA-256 verified Linux installer (`scripts/install.sh`), `vaak-linux-x64.tar.gz` release archive, `.desktop` / autostart support, and Linux `.tar.gz` in-app updater with rollback.
- **Public Product Website (`https://vaak.amlan.io`):** Deployed to Cloudflare Workers with direct download redirects for Windows and Linux releases.

## [0.1.0-alpha.1] - 2026-12-14

### Highlights
- **Windows 11 + WSL2 Voice Dictation Daemon (`vaak.exe`):** Push-to-talk (`Right Alt`), hands-free double-tap, `Right Alt + Shift` Structured Prompt override, `Esc` cancel, warm WASAPI capture, synthesized listening sound cues, and `Win+V`-clean clipboard injection with cross-window focus guards.
- **Tally Light Ceramic & Dark Ceramic Floating Pill (`vaak-hud-rune`):** CPU-only 0-VRAM floating overlay and live status system tray, configurable independently of the Settings window theme.
- **Multi-Language Offline & Cloud Speech-to-Text (`vaak-stt-onnx.exe` + `whisper-server`):** One-click download, switch, and delete for Whisper large-v3 turbo (GPU/CPU), NVIDIA Parakeet v3 (25 European languages), AI4Bharat IndicConformer 600M (all 22 official Indian languages), and FunASR SenseVoice Small (Chinese, English, Japanese, Korean), plus opt-in BYOK cloud STT (Sarvam AI, ElevenLabs, Groq, OpenAI, Hugging Face Router, Mistral Voxtral, Fireworks, Together).
- **On-Demand AI Clean-up & Transforms:** Everyday dictation stays pure local STT + Tier-0 Dictionary by default; opt-in local (`Qwen3-1.7B`, local Ollama) or cloud providers (OpenRouter, Cloudflare AI Gateway, Ollama Cloud, Groq, OpenAI, Google Gemini, Anthropic, Custom) power Selection Voice Editing (*"fix grammar"*, *"make this concise"*, *"explain this"* popup), `STRUCTURED` prompts, and shell-aware `SHELL` mode (PowerShell, `cmd.exe`, WSL `bash`/`zsh`/`fish`, never auto-executes).
- **Voice-Calibrated Personal Dictionary:** Teach names, accents, and technical terms with 1–3 voice samples and verify live with **Test sentence**.
- **8 Declarative Voice Action Plugin Packs:** YouTube, GitHub, Gmail, Slack/Discord, VS Code/Cursor, Spotify, Selection Editing, and Global launcher/media/snippets with UI Automation focus safety.
- **Multi-Terminal & WSL2 Bridge (`vaak-bridge`):** Native `herdr`, `tmux`, `Zellij`, direct PTY, git filename priming, and Neovim MessagePack-RPC injection.
- **Custom Windows Installer & In-App Updater (`vaak-setup-x64.exe`):** Per-user Tally installer with Start Menu & Uninstall registration, 2-step First-Run Welcome, and SHA-256 verified in-app updates with rollback under **Settings → About**.
