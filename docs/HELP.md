# `vaak` — User Help & Feature Reference

Welcome to **`vaak`** — your local-first voice dictation, voice-editing, and contextual command assistant for Windows 11, WSL2, and developer terminals.

---

## 1. Quick Start & Core Controls

### Hotkeys (fixed for now — only the double-tap window can be changed)

| Action | Default Hotkey | What It Does |
| :--- | :--- | :--- |
| **Push-to-talk dictation** | Hold **`Right Alt`** | Records while held; releases to transcribe and paste into your focused app or terminal. |
| **Hands-free dictation** | Double-tap **`Right Alt`** | Starts continuous recording; tap `Right Alt` again to stop and paste. |
| **Structured Agent Prompt** | Hold **`Right Alt + Shift`** | Runs the LLM in **Structured Prompt** mode (`agent-structured`) to turn rambling thoughts into a crisp, structured prompt for coding agents. |
| **Cancel recording** | Press **`Esc`** | Immediately discards the current recording without pasting anything. Pausing vaak while it is listening does the same. |
| **Quick Jump (in Settings)** | **`Ctrl + K`** | Opens the command palette inside `vaak-settings` to jump to any page or setting. |
| **Toggle Sidebar (in Settings)** | **`Ctrl + B`** | Collapses or expands the Settings sidebar into a compact icon rail. |

> **Right Alt and pausing:** while vaak is running, Right Alt is reserved for dictation, so it never opens app menus. **Pause vaak** (tray or Settings → Home) to give Right Alt back to Windows — needed for AltGr characters (`@`, `{`, `€`) on German, Polish and similar keyboard layouts. Idle sleep is not a pause: Right Alt still wakes vaak.

### Understanding the Floating Pill
The floating pill never steals focus from your active window. From left to right:
1. **Status lamp:** Grey = warming up · Red = listening · Green check = pasted/done · Triangle = warning.
2. **Audio level meter:** Live microphone level with peak hold.
3. **State text:** `Listening`, `Writing`, `Pasted`, or warning message.
4. **Target badge:** Shows where your text will land — e.g., `WSL · herdr · agy`, `WSL · tmux · claude`, `WSL · zellij · nvim`, `Win · rex`, `Win · chrome`, or an active plugin label like `YouTube`.
5. **Mode badge:** Active mode (`PROSE`, `AGENT`, `STRUCTURED`, `SHELL`, `RAW`). Turns **amber** only when a cloud provider (Groq) is active.

---

## 2. Everyday Dictation vs. On-Demand AI

By default, `vaak` **decouples everyday dictation from AI rewriting** for maximum speed and faithfulness:

- **Everyday Dictation (`Right Alt`):** Uses **pure Whisper + your Tier-0 Dictionary** (~450 ms). It strips filler words (`um`, `uh`, `er`, `hmm`) and applies your exact dictionary spellings without an LLM paraphrasing or dropping words.
- **On-Demand AI Actions:** Automatically use your configured Clean-up model (local `Qwen3-1.7B` or optional Groq BYOK) only when you explicitly ask for them:
  - **Selection Voice Editing** (*"make this concise"*, *"fix grammar"*, *"make this formal"*, *"explain this"*, etc.)
  - **Structured Prompt** (`Right Alt + Shift`)
  - **Shell Translation** (`shell-translate` mode in bare shells)
- **Opt-in Everyday Cleanup:** If you *want* the LLM to rewrite everyday dictation too, enable **Also rewrite everyday dictation** in **Settings → Models**.

---

## 3. Selection Voice Editing (Any App Except Terminals)

Highlight any text in Notepad, Chrome, VS Code, Slack, Word, or your editor, hold **`Right Alt`**, and speak one of these commands. Capitals and the punctuation Whisper adds don't matter. When said on its own, a command still works if Whisper writes *made* for *make* ("Made this concise."), *fixed* for *fix* or *summarise* for *summarize*.

| Command | Spoken Triggers | Behavior |
| :--- | :--- | :--- |
| **Fix Grammar** | `"fix grammar"`, `"fix spelling"`, `"proofread this"`, `"proofread"` | Fixes grammar, spelling, and punctuation and **replaces** your selection in place. |
| **Make Concise** | `"make this concise"`, `"shorten this"`, `"make this shorter"` | Tightens the selected text while keeping every key fact and **replaces** it in place. |
| **Make Formal** | `"make this formal"`, `"make this more formal"`, `"make this professional"` | Rewrites in a clear, polite, professional tone and **replaces** it in place. |
| **Rewrite Selection** | `"rewrite this <instruction>"`, `"rewrite <instruction>"` | Rewrites your selection following your spoken instruction (e.g., *"rewrite this as bullet points"*). |
| **Transform Selection** | `"turn this into <format>"`, `"convert this to <format>"`, `"translate this to <lang>"` | Transforms or translates your selection (e.g., *"turn this into a JSON object"*, *"translate this to Hindi"*). |
| **Explain / Summarize** | `"explain this"`, `"what does this mean"`, `"summarize this"` | Copies the explanation to your clipboard **and** opens a frameless, draggable always-on-top **Explain popup** with a one-click **Copy** button (`Esc` to close). |

> **Requirement:** Selection Voice Editing uses your Clean-up model. Make sure **Clean-up** is enabled (Local or Groq) under **Settings → Models**.
>
> **Only with a selection:** if nothing is selected, the words are pasted as ordinary dictation, so a sentence like *"Explain this function to me"* still lands where you're typing.
>
> **Not in terminals:** copying a selection means pressing `Ctrl+C`, which interrupts the program running in a terminal. While a terminal (Rex, Windows Terminal, WezTerm, …) is focused, these commands are pasted as ordinary dictation instead.

---

## 4. Contextual Voice Actions (Plugin Packs)

`vaak` ships with **8 declarative TOML plugin packs** stored in `%APPDATA%\vaak\plugins\`. You can enable/disable any pack live in **Settings → Modes → Voice actions (Plugins)**, or edit/add your own `.toml` files.

> **Focus safety:** App shortcuts (like YouTube's `k` or `/`) automatically **stay out of your way** whenever your cursor is inside a text box (like a YouTube comment or search field), so normal dictation always works safely.

### Global Launcher, Media & Snippets (`zz-global.toml` — works anywhere; in terminals, use the two-word forms)
- `"youtube <query>"` / `"search youtube <query>"` — Opens YouTube search in your browser.
- `"google <query>"` / `"search google <query>"` — Opens Google search.
- `"perplexity <query>"` / `"ask perplexity <query>"` — Asks Perplexity.
- *In terminals*, the one-word starts (`"youtube …"`, `"google …"`, `"perplexity …"`) are pasted as ordinary dictation, because they begin normal sentences far more often than commands. Say `"search youtube …"`, `"search google …"` or `"ask perplexity …"` instead.
- `"github search <query>"` — Searches GitHub.
- `"docs rs <crate>"` / `"rust docs <crate>"` — Searches docs.rs.
- `"pause music"` / `"resume music"` / `"play music"` — Media Play/Pause.
- `"next track"` / `"skip track"` — Next media track.
- `"mute audio"` / `"unmute audio"` — Toggles system audio mute.
- `"insert todo <text>"` / `"add todo <text>"` — Pastes `TODO(YYYY-MM-DD): <text>` (works inside editors!). "to-do", "to do" and commas are fine: *"Insert, to do, test the card."*

### YouTube (`youtube.toml` — active when a browser tab title contains `YouTube`)
- `"search <query>"` / `"search for <query>"` / `"find <query>"` — Focuses YouTube search, pastes query, and presses Enter.
- `"pause"` / `"play"` / `"resume"` / `"pause video"` / `"play video"` — Toggles playback (`k`).
- `"mute"` / `"unmute"` / `"mute video"` — Toggles mute (`m`).
- `"fullscreen"` / `"full screen"` / `"exit fullscreen"` — Toggles fullscreen (`f`).
- `"captions"` / `"subtitles"` / `"toggle captions"` — Toggles captions (`c`).
- `"theater"` / `"theater mode"` — Toggles theater mode (`t`).

### GitHub (`github.toml` — browser tab title contains `GitHub`)
- `"search <query>"` / `"search github <query>"` / `"find <query>"` — Searches GitHub (`/`).
- `"jump to <query>"` / `"go to <query>"` / `"command <query>"` — Opens GitHub Command Palette (`Ctrl+K`).
- `"find file <name>"` / `"open file <name>"` — Opens GitHub file finder (`t`).
- `"new issue <title>"` / `"create issue <title>"` — Opens new issue form (`c`).

### Gmail (`gmail.toml` — browser tab title contains `Gmail` or `Mail`)
- `"search mail <query>"` / `"search <query>"` / `"find mail <query>"` — Searches mail (`/`).
- `"compose <text>"` / `"new email <text>"` — Opens compose window (`c`).
- `"reply <text>"` — Starts a reply (`r`).

### Slack & Discord (`slack-discord.toml`)
- `"jump to <channel/person>"` / `"switch to <name>"` / `"dm <name>"` / `"open channel <name>"` — Opens Quick Switcher (`Ctrl+K`) and jumps.
- `"search <query>"` / `"find messages <query>"` — Searches messages (`Ctrl+G`).

### VS Code & Cursor (`vscode.toml` — works even while editing code)
- `"open file <name>"` / `"go to file <name>"` — Quick Open (`Ctrl+P`).
- `"run command <name>"` / `"command palette <name>"` — Command Palette (`Ctrl+Shift+P`).
- `"search workspace <query>"` / `"grep workspace <query>"` — Workspace Search (`Ctrl+Shift+F`).

### Spotify (`spotify.toml`)
- `"search <query>"` / `"find song <query>"` / `"play track <query>"` — Opens Spotify Search (`Ctrl+K`).
- `"pause"` / `"play"` / `"resume"` — Toggles playback (`Space`).

---

## 5. Voice-Calibrated Dictionary (**Settings → Dictionary**)

Teach `vaak` local place names (e.g. *Koramangala*), personal names, or technical tools (*herdr*, *tmux*, *WezTerm*, *gRPC*) so Whisper and Tier-0 get them right every time with **zero LLM latency**:

1. **Add & Teach:** Type a word in the top **Add a word** bar and click **Add & teach** (or click **Add** to add it without recording).
2. **Record 1–3 Voice Samples:** Say the word at your normal pace — `vaak` automatically detects when you stop speaking, listens unprimed, and saves whatever Whisper misheard (e.g. `kora mangla`, `koro mangla`) as an automatic fix right under that word's row.
3. **Manage Everything in One Row:** Click any word under **Your words** to expand it, record additional samples, remove a mishearing chip, or type a manual mishearing (`+ Add mishearing and press Enter`).
4. **Verify Live:** Click **Test sentence** in the top bar and speak a normal sentence using your word — `vaak` immediately displays **Whisper heard → vaak wrote ✓** so you know your rules work before leaving the page.

> Matching is **single-pass, longest-match-first**, case-insensitive, and treats spaces and hyphens interchangeably (`kora mangala` matches `kora-mangala`).

---

## 6. Modes & Multi-Terminal / WSL2 Awareness (**Settings → Modes**)

`vaak` automatically picks a mode based on what is focused, in strict priority order:
1. **`Right Alt + Shift` (Override):** `Structured Prompt` (`agent-structured`)
2. **Terminal / Multiplexer Tool:** Active tool inside `herdr`, `tmux`, `zellij`, or direct WSL2 shell (`claude`, `codex`, `herdr`, `agy`, `aider`, `opencode`, `gemini`, `amp`, `goose` → `AGENT`; `zsh`/`bash`/`fish` → `SHELL`)
3. **Windows App:** Matches configured `.exe` names
4. **Default:** `Prose` (`prose`)

### Supported Terminals & Multiplexers
- **Windows Terminals:** `Rex`, `Ghostty`, `WezTerm`, `Windows Terminal` (`wt.exe`), `Alacritty`, `Kitty`, `Rio`, `Warp`, `Tabby`, `Hyper`, `MinTTY`, `ConEmu`, `Cmder`.
- **WSL2 / Linux Multiplexers (via `vaak-bridge`):**
  - **`herdr`:** Native `herdr pane current` detection (`WSL · herdr · agy`, `WSL · herdr · claude`) + live git filename priming.
  - **`tmux`:** Active pane + leaf process + git filename priming + bracketed `tmux paste-buffer -p`.
  - **`zellij`:** Active session detection + `zellij action write-chars`.
  - **Neovim:** Direct MessagePack-RPC injection (`nvim_paste` in Insert mode, atomic single-`u` `nvim_put` in Normal mode).
  - **Split-Pane Awareness:** If a terminal like Rex has a WSL pane on one side and a Windows PowerShell pane on the other, `vaak` detects the Windows shell title and cleanly switches between `WSL · herdr · agy` and `Win · rex`.

---

## 7. Settings Pages Overview

| Page | What You Can Do |
| :--- | :--- |
| **Home** | Live dictation test box with sample prompts, active pipeline strip (`Speech · Clean-up · Dictionary`), quick start/pause, and any setup issues. |
| **History** | Searchable log of recent dictations with app/mode filters, expandable full text, **Copy**, and **Play** (transcribes the saved clip again in its original mode and copies the result, without pasting into Settings itself; the pill says *"Copied — press Ctrl+V where you want it"*). |
| **Modes** | Inspect and edit built-in modes, create custom modes, configure app/terminal routing, and toggle **Voice actions (Plugins)**. |
| **Dictionary** | Unified **Your words** list with 1–3 sample voice calibration, inline mishearing chips, and live **Test sentence** verification. |
| **Input** | Choose microphone with live level meter, adjust the double-tap window, toggle **Dictate and send** — presses Enter after every successful paste, in any app or terminal (never in `SHELL` mode). The hotkeys are shown but can't be changed yet: vaak always uses Right Alt, Shift and Esc. |
| **Models** | View active stack & GPU memory usage, switch Speech/Clean-up providers, toggle **Also rewrite everyday dictation**, and tune idle GPU unload timeout. |
| **Privacy & cloud** | Switch between 100% local and opt-in Groq BYOK (API key stored securely in **Windows Credential Manager**, never in `config.toml`), configure history & audio ring-buffer retention, or clear history. |
| **Appearance** | Preview the live Tally pill, choose top/bottom edge placement, toggle app/mode badges, and switch Light / Dark / Auto theme. |
| **Diagnostics** | Step-by-step live health sweep (daemon, mic, GPU, speech server, clean-up server, WSL bridge, dictionary), restart speech engine, and open config/log folders. |

---

## 8. File Locations & Troubleshooting

### Where `vaak` Stores Files
- **Windows Config, Models, Plugins & Logs:** `%APPDATA%\vaak\` (`C:\Users\<you>\AppData\Roaming\vaak\`)
  - `config.toml` — General, hotkey, audio, STT, LLM, and HUD settings (of the `[hotkeys]` keys, only `double_tap_ms` takes effect today; `Right Alt`, `Shift` and `Esc` are fixed and `primary`, `structured_modifier` and `cancel_key` are ignored)
  - `dictionary.toml` — `[whisper_prime]` terms and `[phonetic_map]` rules
  - `modes/*.toml` — Mode profiles
  - `plugins/*.toml` — Declarative voice action packs
  - `logs\daemon.log` — Live daemon output & latency timings
- **WSL2 Bridge Binary:** `~/.local/bin/vaak-bridge` (preferred) or `/usr/local/bin/vaak-bridge`

### Common Troubleshooting
- **Pill shows `Not ready` or takes a moment on first dictation after being idle:** `vaak` automatically unloads GPU sidecars after `idle_unload_minutes` (default 15 min) to free VRAM; your next dictation wakes `whisper-server` automatically (~1–2 s), then subsequent dictations return to ~450 ms.
- **Selection editing (*"make this concise"*, *"explain this"*) pasted the words instead of editing:** Nothing was selected, or a terminal was focused; select the text in a normal app and try again.
- **A plugin pack stopped working after you edited its file:** the file probably has a TOML error. vaak skips that one file and keeps the other packs; `vaak doctor` and `daemon.log` name it (`[Plugin] skipped: …`).
- **Pill says *"Window changed — copied to clipboard"*:** You switched to another window while vaak was still listening or transcribing, so it didn't paste into the wrong app. Go back where you meant to type and press `Ctrl+V` (`Ctrl+Shift+V` in a terminal). The text is also in History.
- **Pill says *"Window changed — nothing edited"*:** You switched windows before vaak read your selection for an edit command such as "make this concise", so it edited nothing and pasted nothing. Go back, select the text and say the command again. The attempt is in History as *Not pasted*.
- **Pill says *"Couldn't transform — pasted your words"*:** Structured Prompt or Shell Translation output failed vaak's sanity check (e.g. it dropped most of what you said or added things you didn't say), or the model was unavailable, so your words were pasted as spoken. The reason is in History and `daemon.log` (`[LLM] … output rejected (…)`). Shell Translation is marked as needing a strong model (`model_tier = "strong"`); with the bundled local model, check each command before you run it.
- **Selection editing says clean-up is off:** Enable **Local** or **Groq** under **Settings → Models → Clean-up** (everyday dictation still stays pure Whisper unless you also enable *Also rewrite everyday dictation*).
- **WSL bridge shows `Not set up`:** Copy the `vaak-bridge` Linux binary to `~/.local/bin/vaak-bridge` inside your default WSL distro and `chmod +x ~/.local/bin/vaak-bridge`, then restart `vaak`.
- **Voice action didn't fire on YouTube/GitHub:** Check whether your cursor was inside a text box (UI Automation blocks non-editable shortcuts when `focus_editable = true` so you can dictate normally).
- **UIPI / Elevated Window Warning:** Windows blocks unprivileged apps from sending keystrokes into Administrator windows; when that happens, `vaak` keeps your text safely on the clipboard so you can press `Ctrl+V` manually.
