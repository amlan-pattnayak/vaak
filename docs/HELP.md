# vaak User Guide

Welcome to **vaak**, your private, offline-first voice dictation, voice editing, and smart terminal assistant for Windows 11, WSL2, and Linux (X11 + Wayland).

---

## 1. Installing & Updating

### First-Time Setup (Windows 11)
1. Download **`vaak-setup-x64.exe`** from [vaak.amlan.io](https://vaak.amlan.io) or [GitHub Releases](https://github.com/amlan-pattnayak/vaak/releases) and run it.
2. Pick your install folder (or keep the default) and let the installer place `vaak`, add your Start Menu shortcut, and launch the **First-Run Welcome**.
3. Follow the 2-step welcome guide:
   - **Step 1:** Downloads your starter speech model while showing quick tips on hotkeys, modes, and the dictionary.
   - **Step 2:** Lets you pick your microphone and try a live test dictation right inside the window.

### First-Time Setup (Linux x64, X11 + Wayland)
1. Run the per-user installer (no `sudo`, SHA-256 verified):
   ```sh
   curl -fsSL https://raw.githubusercontent.com/amlan-pattnayak/vaak/main/scripts/install.sh | sh
   ```
   Or download **`vaak-linux-x64.tar.gz`** from [vaak.amlan.io](https://vaak.amlan.io) / [GitHub Releases](https://github.com/amlan-pattnayak/vaak/releases) and extract it to `~/.local/share/vaak`.
2. **Wayland / X11 helper tools:** Install `wl-clipboard` + `wtype` (or `ydotool`) on Wayland, or `xclip`/`xsel` + `xdotool` on X11 for clipboard and paste support.
3. **Global `Right Alt` hotkey on Wayland:** Add your user to the `input` group (`sudo usermod -aG input "$USER"`, then log out and back in) so `vaak` can listen to `evdev` input devices across Wayland compositors.
4. Launch `vaak-settings` (or the **vaak** app menu entry) to download your starter speech model (Parakeet v3 INT8 is the Linux default — fast on CPU with no CUDA setup required) and test your microphone.

### Updating vaak
You do not need to manually download installers for future updates:
- Open **Settings → About** and click **Check for updates** (or click the update banner in the bottom-left sidebar whenever a new version is available).
- Click **Download & install** to download and SHA-256 verify the update, then **Restart & update** to apply it (vaak swaps in the new files and restarts on Windows, and updates `~/.local/share/vaak` on Linux) while preserving your settings, dictionary, modes, and history.
- View full release notes for past and current versions under **Settings → About → Release history**.

---

## 2. Quick Start & Core Controls

### Hotkeys

| Action | Shortcut | What It Does |
| :--- | :--- | :--- |
| **Push-to-talk dictation** | Hold **`Right Alt`** | Records while held; release to transcribe and paste into your active app or terminal. |
| **Hands-free dictation** | Double-tap **`Right Alt`** | Starts continuous recording; tap `Right Alt` again to stop and paste. |
| **Structured Prompt** | Hold **`Right Alt + Shift`** | Turns rambling speech into a clean, structured prompt (`STRUCTURED` mode). |
| **Voice command** | Hold **`Ctrl`**, then hold **`Right Alt`** | Runs a voice action (see section 6). Nothing is typed unless a command matches: with no match, the pill says so and nothing is pasted. |
| **See what you can say** | Hold **`Ctrl + Right Alt`** and stay quiet | After about half a second, a list of the commands for the app in front appears above the pill (see section 6). Say one, or let go to close it. |
| **Cancel recording** | Press **`Esc`** | Discards the current recording immediately without pasting. Pausing vaak while listening does the same. |
| **Quick Jump (in Settings)** | **`Ctrl + K`** | Opens the search palette inside Settings to jump to any page or option. |
| **Toggle Sidebar (in Settings)** | **`Ctrl + B`** | Collapses or expands the Settings sidebar into a compact icon rail. |

> **Right Alt and international keyboards (AltGr):** While vaak is active, `Right Alt` is reserved for dictation so it never opens app menus. Use **Pause Dictation** in the system tray menu whenever you need `Right Alt` back for AltGr characters (`@`, `{`, `€`). Idle GPU sleep (which Settings shows as *Paused*) does not give the key back: `Right Alt` still wakes vaak automatically.

### Understanding the Floating Pill
The floating pill never steals focus from the app you are working in. From left to right:
1. **Status lamp:** Grey = warming up · Red = listening · Green check = pasted/done · Triangle = warning. (An amber ring appears around the live dot when a cloud model is active.)
2. **Audio level meter:** Live microphone meter with peak hold (turns into a subtle sweep bar while transcribing or writing).
3. **State label:** `Listening`, `Writing`, the first words of what was pasted, or a short status notice.
4. **Target badge:** Shows where your text will land, such as `Chrome`, `Notepad`, `PowerShell`, `WSL · herdr · agy`, `WSL · tmux · claude`, or `WSL · nvim`.
5. **Mode badge:** Active mode (`PROSE`, `AGENT`, `STRUCTURED`, `SHELL`, `RAW`, or `COMMAND` on the command key), plus an amber **`Cloud`** badge whenever a cloud speech or AI provider is active.

You can switch between the **Light** and **Dark** ceramic pill independently of your Settings window theme under **Settings → Appearance**, and turn the start/stop **Sounds** on or off under **Settings → Input**.

---

## 3. Everyday Dictation vs. On-Demand AI

By default, vaak separates everyday dictation from AI rewriting so dictation stays instant and faithful to your words:

- **Everyday Dictation (`Right Alt`):** Runs pure Speech-to-Text plus your personal Dictionary (~450 ms on GPU, zero AI drift). Filler words (`um`, `uh`, `er`, `hmm`) are removed automatically and your custom spellings are applied without an AI paraphrasing you.
- **On-Demand AI Actions:** Automatically call your configured Clean-up model (local **This PC** or opt-in **Cloud**) only when you explicitly invoke them:
  - **Selection Voice Editing** (*"make this concise"*, *"fix grammar"*, *"make this formal"*, *"explain this"*, etc.)
  - **Structured Prompt** (`Right Alt + Shift`)
  - **Shell Translation** (`SHELL` mode in PowerShell, `cmd.exe`, or bare WSL shells)
- **Opt-in Everyday Cleanup:** If you want your AI model to polish everyday dictation as well, turn on **Also rewrite everyday dictation** under **Settings → Models**.

---

## 4. Speech-to-Text & AI Models

### Speech-to-Text Models
You can **download, switch, and delete** local speech models with one click directly in **Settings → Models**:

| Model | Engine | Best For |
| :--- | :--- | :--- |
| **Whisper large-v3 turbo** | Local GPU (or CPU) | Highest accuracy across 99+ languages (~0.35–0.88 s on NVIDIA GPU) |
| **NVIDIA Parakeet v3** | Local CPU (INT8 ONNX) | Fast dictation on any PC without using VRAM; 25 European languages |
| **AI4Bharat IndicConformer 600M** | Local CPU (INT8 ONNX) | All 22 official Indian languages (Hindi, Bengali, Tamil, Telugu, Marathi, Kannada, Odia, Gujarati, Punjabi, Malayalam, etc.) |
| **FunASR SenseVoice Small** | Local CPU (INT8 ONNX) | Ultra-fast Chinese, English, Japanese, and Korean |

Optional **Cloud Speech-to-Text** providers are also supported (BYOK): **Sarvam AI** (`saaras:v4`), **ElevenLabs** (`scribe_v2`), **Groq**, **OpenAI**, **Hugging Face Router**, **Mistral Voxtral**, **Fireworks**, and **Together**.

### AI Clean-up & Transform Models
- **Off:** Everyday dictation still works at full speed; AI-powered transforms (`SHELL`, `STRUCTURED`, Selection Editing) will remind you to pick a model.
- **This PC:** Use the bundled local `Qwen3-1.7B` model or point to a local **Ollama** server (`http://localhost:11434`).
- **Cloud (BYOK):** Connect **OpenRouter**, **Cloudflare AI Gateway**, **Groq**, **OpenAI**, **Google Gemini**, **Anthropic**, **Ollama Cloud**, or any custom OpenAI-compatible provider.

> **Screen-share safe API keys:** All API keys live on their own sub-page (**Settings → Models → Providers & API keys** or **Settings → Privacy & cloud**). Once saved, keys are stored in **Windows Credential Manager** (Windows) or **Secret Service / `libsecret`** (Linux), never written to `config.toml`, and displayed only in masked format (first/last few characters) so you can verify which key is active without exposing it on screen.

---

## 5. Selection Voice Editing (Any App Except Terminals)

Highlight text in Notepad, Chrome, VS Code, Slack, Word, or any regular app, hold **`Right Alt`**, and speak a command. Capitalization and punctuation do not matter. The two one-word forms, `"proofread"` and `"rewrite <instruction>"`, need the command key (**`Ctrl + Right Alt`**); on plain `Right Alt` they are typed as dictation (see section 6).

| Command | Spoken Triggers | Behavior |
| :--- | :--- | :--- |
| **Fix Grammar** | `"fix grammar"`, `"fix spelling"`, `"proofread this"`, `"proofread"` | Fixes grammar, spelling, and punctuation and **replaces** your selection in place. |
| **Make Concise** | `"make this concise"`, `"shorten this"`, `"make this shorter"` | Tightens the text while keeping every key fact and **replaces** your selection. |
| **Make Formal** | `"make this formal"`, `"make this more formal"`, `"make this professional"` | Rewrites in a clear, polite, professional tone and **replaces** your selection. |
| **Rewrite Selection** | `"rewrite this <instruction>"`, `"rewrite <instruction>"` | Rewrites your selection following your instruction (e.g., *"rewrite this as bullet points"*). |
| **Transform Selection** | `"turn this into <format>"`, `"convert this to <format>"`, `"translate this to <lang>"` | Converts or translates your selection (e.g., *"turn this into a JSON object"*, *"translate this to Hindi"*). |
| **Explain / Summarize** | `"explain this"`, `"what does this mean"`, `"summarize this"` | Copies the explanation to your clipboard and opens a floating **Explain popup** with a one-click **Copy** button (`Esc` to close). |

> **Notes:**
> - Selection Voice Editing requires a Clean-up model (**This PC** or **Cloud**) enabled under **Settings → Models**.
> - If nothing is selected, your words paste as ordinary dictation.
> - Inside terminals (`Rex`, `Windows Terminal`, `WezTerm`, PowerShell), selection editing is intentionally disabled because reading a selection sends `Ctrl+C`, which would interrupt a running terminal process.

---

## 6. Contextual Voice Actions (Plugin Packs)

vaak ships with **9 declarative TOML plugin packs** in `%APPDATA%\vaak\plugins\` (Windows) or `~/.config/vaak/plugins/` (Linux). Toggle any pack live under **Settings → Modes → Voice actions**, or customize the `.toml` files directly. A pack you save by hand takes effect the next time you press a vaak key: there is nothing to restart.

> **The command key (`Ctrl + Right Alt`):** Hold `Ctrl` first, then `Right Alt`, and say the command. This key accepts every form of a command, one word or more, in the app the command belongs to (a YouTube command still needs YouTube in front; the global ones work anywhere). If no command matches, nothing is typed or copied; the words are kept in History (if History is on). A command that matches may still type its own text (a search command types the search words), and if you switch windows before it runs, that text is copied to the clipboard instead, as with dictation. The exception is a command that only opens a web page (*"search google …"*, *"search youtube …"*): it does not depend on the window, so it still opens the page after you switch, and nothing is copied. vaak waits for you to let go of `Ctrl` before it sends any keys, and gives up if it is still held after about a second. If you press `Ctrl` or `Shift` again while a command with several steps is running, it stops before its next keystroke and the pill says *"Ctrl or Shift held — command stopped"*; the earlier steps may already have run. If a step of a command cannot be carried out (the browser cannot be opened, or on Linux no key tool is available), the command stops there, the pill says so and History records it as failed; earlier steps may already have run. To cancel a command, press `Esc` while still holding `Right Alt`; letting go of `Right Alt` ends the recording and runs the command. On Linux, `Ctrl + Right Alt` also reaches the app in front, and `Esc` with both held may trigger a desktop shortcut (`Ctrl + Alt + Esc`), so let go of `Ctrl` first, then press `Esc`.
>
> **Which commands work on plain `Right Alt`:** only those of two or more words, such as *"search google rust async"*, *"pause video"* or *"make this formal"*. One-word commands (*"google …"*, *"pause"*, *"search …"*, *"reply"*) need the command key: on plain `Right Alt` they are typed as ordinary dictation, so a sentence that happens to start with "Google" or "Play" is never mistaken for a command. When a short utterance (four words or fewer) is typed this way but would have run on the command key, the pill says *"Typed — hold Ctrl for a command"* and History notes it. Every built-in command has at least one form of two or more words. Packs installed before this version keep their old files, so there Gmail's *"reply"* and Spotify's *"pause"* / *"play"* / *"resume"* have only one-word forms and work on the command key only, until you add a longer trigger to the pack file or delete it so vaak writes the new one.
>
> **When two commands could match:** the one with the longer name wins, whichever pack it is in. Inside Gmail, *"search google rust async"* opens a Google search, *"search mail invoices"* searches your mail, and (on the command key) plain *"search invoices"* searches your mail too. This is the same on both keys.
>
> **Focus safety:** Single-key shortcuts (like YouTube's `k` or `/`) automatically stand down whenever your cursor is inside a text box (such as a comment or search field), so normal dictation always works safely.
>
> On Linux this relies on the desktop's accessibility service (AT-SPI), and only works when vaak can identify the active window and the app publishes accessibility information. Many apps publish it only when accessibility is switched on for the desktop or for that app (Chrome, other Chromium browsers and Electron apps such as VS Code, Slack and Discord usually need this). Where it is missing, vaak cannot tell that you are in a text box and single-key shortcuts still fire.

### Writing and checking your own commands

**Settings → Modes → Voice actions** is where you check a pack you have written or changed.

- **Try a command.** Type what you would say, choose the app that would be in front, and say whether the cursor would be in a text field and whether the app is a terminal. vaak shows what the command key and the dictation key would each do: the command and its steps in order, with your words and numbers filled in. If nothing would run, it says why: the pack is switched off, a different app needs to be in front, the command stands down in a text field, it is a terminal, or the command needs words after it. Nothing is sent to any app.
- **Mistakes show on the pack.** A pack with a mistake has a count on its row. Open it and the reason is under the command it belongs to. A command that cannot run at all is marked "Does not run"; the others keep working. A file that vaak cannot read as a pack is listed at the end with the reason, such as the line of a missing quote.
- **Each command shows how to say it**, and the other ways after "also:". Only ways that work are shown.
- **Save and try again.** There is nothing to restart: save the file, and within a few seconds both the list and the try box follow.
- **Open file** on an opened pack opens that pack in the app your PC uses for `.toml` files. **Open folder** shows them all.
- **Home tells you too.** While a pack has a mistake, Home lists it under "Needs a look" with the file's name.

### Seeing what you can say

Hold the command key (`Ctrl`, then `Right Alt`) and say nothing. After about half a second a short list appears above the pill, with up to six commands for the app in front and what each one does.

- **To run one,** keep holding, say it, and let go, as with any command.
- **To close the list,** let go without speaking. Nothing is typed and nothing is added to History.
- **To see more of them,** say *"more"* and let go. The larger list stays on screen without the key held: this app's commands first, then the ones that work in every app. If there are more commands than fit, its last line says how many are left out, and all of them are in **Settings → Modes → Voice actions**. Hold the command key and say one. The list closes after that command, after 20 seconds, when you press and release the command key without speaking, or when you start a dictation.

How to read a row: plain words are said as written; a grey word in angle brackets is something you supply. `open file <text>` means *"open file"* followed by any words; `go to line <number>` takes a number.

The list only shows commands that would run right now. A pack you have switched off is not listed, and neither is a command that stands down while your cursor is in a text box (see **Focus safety** above). With the cursor in VS Code's editor, for example, the web searches are not listed, because they do not run there.

**The order of the list.** The commands that work in every app are listed with the launcher first (web searches, media keys, snippets), then meetings, then the selection-editing commands, which only do something with text selected. To move a pack of your own, add `order = <number>` near the top of its file, above `[match]`: lower numbers come first, and a pack with no `order` counts as 50 (the launcher is 10, meetings 20, selection editing 90). The order changes only what the list shows first. It never changes which command your words run.

*"more"* is a command only while the list is showing. At any other time it is an ordinary word.

If the list does not appear, it is one of these:

- **vaak heard something in that first half second.** A noisy room is enough. The daemon log has a line starting `[LIST]` for each hold of the command key that you let go of, with the level it heard. A hold you cancel with `Esc` writes no such line.
- **Nothing can be said in that window.** With every pack switched off, or none that applies there, there is no list to show.
- **You use the older pill.** The list is drawn by the default (Rune) pill only. With `backend = "gdi"` under `[hud]` in `config.toml` (Windows), it never appears.

### Global Launcher, Media & Snippets (`zz-global.toml`)
- `"youtube <query>"` / `"search youtube <query>"`: Opens YouTube search in your browser.
- `"google <query>"` / `"search google <query>"`: Opens Google search.
- `"perplexity <query>"` / `"ask perplexity <query>"`: Asks Perplexity.
- *Tip:* On plain `Right Alt`, use the two-word forms (`"search youtube …"`, `"search google …"`, `"ask perplexity …"`); the one-word forms (`"youtube …"`, `"google …"`, `"perplexity …"`) need the command key.
- `"github search <query>"`: Searches GitHub.
- `"docs rs <crate>"` / `"rust docs <crate>"`: Searches docs.rs.
- `"pause music"` / `"resume music"` / `"play music"`: Media Play/Pause.
- `"next track"` / `"skip track"`: Next media track.
- `"mute audio"` / `"unmute audio"`: Toggles system audio mute.
- `"insert todo <text>"` / `"add todo <text>"`: Pastes `TODO(YYYY-MM-DD): <text>` right inside your editor.

### Meetings, from any app (`zz-meetings.toml`)
Say these while you are in any app. vaak switches to the meeting window, presses the app's own shortcut, and brings you back to where you were.
- `"mute teams"` / `"unmute teams"`: Microsoft Teams mute (`Ctrl+Shift+M`).
- `"teams camera"`: Microsoft Teams camera on or off (`Ctrl+Shift+O`).
- `"mute zoom"` / `"unmute zoom"`: Zoom mute (`Alt+A`).
- `"zoom camera"`: Zoom camera on or off (`Alt+V`).

The app must already be open; vaak never starts it. If it is not open the pill says *"App isn't open — command stopped"*. The shortcuts are the apps' defaults: if you changed them in Teams or Zoom, change them in the pack file to match. Not available on Linux under Wayland, which does not let one program bring another's window forward.

### YouTube (`youtube.toml`)
- `"search <query>"` / `"search for <query>"` / `"find <query>"`: Focuses YouTube search and searches.
- `"pause"` / `"play"` / `"resume"` / `"pause video"` / `"play video"`: Toggles playback (`k`).
- `"mute"` / `"unmute"` / `"mute video"`: Toggles mute (`m`).
- `"fullscreen"` / `"full screen"` / `"exit fullscreen"`: Toggles fullscreen (`f`).
- `"captions"` / `"subtitles"` / `"toggle captions"`: Toggles captions (`c`).
- `"theater"` / `"theater mode"`: Toggles theater mode (`t`).

### GitHub (`github.toml`)
- `"search <query>"` / `"search github <query>"` / `"find <query>"`: Searches GitHub (`/`).
- `"jump to <query>"` / `"go to <query>"` / `"command <query>"`: Opens GitHub Command Palette (`Ctrl+K`).
- `"find file <name>"` / `"open file <name>"`: Opens GitHub file finder (`t`).
- `"new issue <title>"` / `"create issue <title>"`: Opens new issue form (`c`).

### Gmail (`gmail.toml`)
- `"search mail <query>"` / `"search <query>"` / `"find mail <query>"`: Searches mail (`/`).
- `"compose <text>"` / `"new email <text>"`: Starts a new email (`c`).
- `"reply <text>"` / `"reply with <text>"` / `"reply to this <text>"`: Starts a reply (`r`).

### Slack & Discord (`slack-discord.toml`)
- `"jump to <channel/person>"` / `"switch to <name>"` / `"dm <name>"` / `"open channel <name>"`: Opens Quick Switcher (`Ctrl+K`).
- `"search <query>"` / `"find messages <query>"`: Searches messages (`Ctrl+G`).

### VS Code & Cursor (`vscode.toml`)
- `"open file <name>"` / `"go to file <name>"`: Quick Open (`Ctrl+P`).
- `"run command <name>"` / `"command palette <name>"`: Command Palette (`Ctrl+Shift+P`).
- `"search workspace <query>"` / `"grep workspace <query>"`: Workspace Search (`Ctrl+Shift+F`).
- `"go to line <number>"` / `"jump to line <number>"`: Go to Line (`Ctrl+G`). Say the number as you like: *"240"* or *"two hundred and forty"*. New installs only; see below to add it to a pack you already have.

### Spotify (`spotify.toml`)
- `"search <query>"` / `"find song <query>"` / `"play track <query>"`: Opens Spotify Search (`Ctrl+K`).
- `"pause"` / `"play"` / `"resume"` / `"pause song"` / `"resume song"` / `"pause spotify"` / `"resume spotify"` / `"play spotify"`: Toggles playback (`Space`).

### Commands that take a number or a choice (slots)

A trigger in a pack file can take a value from what you say. Write a **slot** as `{name:type}`, on its own between spaces, and use the value in a step as `{{name}}`:

```toml
[[actions]]
id = "goto_line"
label = "Go to Line"
triggers = ["go to line {n:number}"]
safety = "read_only"
allow_in_editable = true
require_payload = false
auto_submit = true
steps = [
  { kind = "send_keys", keys = "Ctrl+G" },
  { kind = "wait_ms", ms = 90 },
  { kind = "paste_template", template = "{{n}}" },
  { kind = "press_enter" },
]
```

| Slot | Takes | Example |
|---|---|---|
| `{n:number}` | A whole number, said as digits or in words, up to 999,999 in words | *"go to line 240"*, *"go to line two hundred and forty"* |
| `{n:number:1-8}` | A whole number within the range | `tab {n:number:1-8}` with `keys = "Ctrl+{{n}}"` |
| `{way:up\|down}` | One word from the list; the value is the word as you wrote it | `scroll page {way:up\|down}` |

- `{{name}}` works in `send_keys`, `paste_template` and `open_url`.
- **The command must be the whole sentence.** *"Go to line 240 of the contract and check it"* is typed as dictation. Words after the slots are allowed only if the action has `require_payload = true`, and they become `{{payload}}`.
- **A slot is not a word.** `tab {n:number}` has one word to say, so like *"pause"* it runs only on the command key (`Ctrl + Right Alt`).
- Not understood as numbers: decimals (*"1.5"*), digit-by-digit readings (*"two four zero"*) and ordinals (*"third"*).
- A mistake in a slot (an unknown type, a name used twice, a step that uses `{{n}}` when the trigger has no `n`) leaves out that one trigger; the rest of the pack still works. The daemon log names the trigger and the reason.
- **Packs you already have are never overwritten**, so the new *"go to line"* command is not added to an existing `vscode.toml`. Copy the block above into it, or delete the file and restart vaak to get the current one.

### Commands for another app (`focus_app`, `wait_for_window`, `restore_focus`)

A command normally acts on the app you are in. Three steps let it act on a different one:

```toml
[[actions]]
id = "teams_mute"
label = "Teams: Mute / Unmute"
triggers = ["mute teams"]
safety = "read_only"
allow_in_editable = true
require_payload = false
steps = [
  { kind = "focus_app", processes = ["ms-teams.exe"] },
  { kind = "wait_ms", ms = 150 },
  { kind = "send_keys", keys = "Ctrl+Shift+M" },
  { kind = "wait_ms", ms = 150 },
  { kind = "restore_focus" },
]
```

| Step | What it does |
|---|---|
| `focus_app` | Brings an open window of the named app to the front. Name the app with `processes`, `window_title_contains`, or both, as in a pack's `[match]`. Of several matching windows it takes the one nearest the front (the daemon log lists all that matched). A window on another virtual desktop does not count as open. It never starts an app. |
| `wait_for_window` | Waits until a window of the named app is in front. `timeout_ms` defaults to 3000 and is capped at 5000. It passes at once if such a window is already in front, so it shows the app is in front, not that a new page has loaded: add `window_title_contains` for the page you expect. |
| `restore_focus` | Brings back the window you were in when the command started. |

- **Keys and pastes after `focus_app` go to that app only.** vaak checks before each one, and stops if a different app is in front.
- **A command with `restore_focus` brings you back even when it stops early**, unless you have moved to another window yourself in the meantime; then it leaves you there.
- **Pastes use the right shortcut for the app they go to** (`Ctrl+Shift+V` in a terminal), not the one for the app you spoke in.
- **These steps cannot be combined with selection editing** (`read_selection`, `llm_transform`), which always works on the app you are in. Such an action is left out.
- **The whole sentence must be the command.** *"Mute teams"* runs it; *"mute teams notifications for me"* is typed as dictation. A command that switches to another app, or waits for one, acts where you are not looking, so it never runs on a sentence that only starts with its trigger.
- **After `open_url`, a command may send keys or paste only once a `wait_for_window` step has named the browser.** Opening a page does not prove the browser came forward. A pack that types straight after `open_url` is left out, and the daemon log says why.
- If the app is not open, or the window does not arrive in time, the pill says *"App isn't open — command stopped"*. If the system will not switch windows, it says *"Couldn't switch windows — command stopped"*.
- Put a command like this in a pack with an empty `[match]`, so it is available from every app.

---

### Pack file reference

A pack is one `.toml` file in the `plugins` folder. The examples above show the common cases; this is everything a file may contain.

**The pack**

| Field | Meaning |
| :--- | :--- |
| `id`, `label` | Required. The `id` names the pack in the log and decides which pack wins when two triggers are equally long. |
| `enabled` | `true` when left out. Settings switches a pack off by setting it to `false`. |
| `order` | Optional. Where the pack sits in the command list (lower is earlier). |
| `[match] processes` | The apps the pack is for. Names ignore capitals and `.exe`, so `chrome.exe` also matches `chrome` on Linux. Left out, the pack is for every app. |
| `[match] window_title_contains` | The window title must contain any one of these pieces, ignoring capitals. Left out, any title will do. |

**Each `[[actions]]` entry**

| Field | When left out | Meaning |
| :--- | :--- | :--- |
| `id`, `label`, `triggers` | required | What to say. A trigger may have slots (see above). |
| `steps` | none | What to do, in order. |
| `require_payload` | `true` | The command needs words after the trigger (*"search google **rust traits**"*). Set it to `false` for a command that is complete on its own (*"pause video"*). |
| `allow_in_editable` | `false` | Whether the command runs while the cursor is in a text box. Leave it `false` for single-key shortcuts that would otherwise be typed into the box. |
| `safety` | `"mutating"` | `"read_only"` for a command that changes nothing (a search, opening a page). |
| `auto_submit` | `false` | Lets a `press_enter` step press Enter. It only takes effect when `safety = "read_only"`, or when `allow_mutating_auto_submit = true` is also set. Otherwise the Enter is left for you. |
| `strip_trailing_punctuation` | `true` | Removes the full stop or comma the speech engine puts after your words before they are used. |

**Steps (`kind = …`)**

| Step | Fields | What it does |
| :--- | :--- | :--- |
| `send_keys` | `keys` | Presses a key or chord, such as `"Ctrl+Shift+P"` or `"MediaPlayPause"`. |
| `wait_ms` | `ms` | Waits. |
| `paste_payload` | | Pastes the words said after the trigger. |
| `paste_template` | `template` | Pastes text you write, with `{{payload}}`, `{{clipboard}}`, `{{date}}` and `{{time}}` filled in. The date and time are in UTC. |
| `open_url` | `template` | Opens a page, with `{{query}}` or `{{payload}}` filled in and made safe for a web address. The address must begin with `http://` or `https://`. |
| `press_enter` | | Presses Enter, if the action submits (see `auto_submit`). |
| `read_selection` | | Copies the selected text for the next step. Never runs in a terminal. |
| `llm_transform` | `system_prompt`, `output` | Rewrites the selected text with the Clean-up model. `output = "replace"` puts the result in its place; `"clipboard"` copies it and shows the Explain popup. An action with this step runs only the copy and the rewrite. |
| `focus_app`, `wait_for_window`, `restore_focus` | see above | Act on another app. |

**Slot names** may use letters, digits and `_`. The names `payload`, `query`, `clipboard`, `date` and `time` are taken, and each option of a choice is a single word.

**When two triggers both match,** the longer one wins across all packs that fit the window. If they are equally long, packs are taken in order of their `id`, which is why the built-in packs for every app begin with `zz-`.

## 7. Voice-Calibrated Dictionary

Teach vaak local place names (such as *Koramangala* or *Bengaluru*), personal names, or technical terms (`herdr`, `tmux`, `WezTerm`, `gRPC`) so they come out right every time with zero AI latency:

1. **Add & Teach:** Type a word in **Add a word** and click **Add & teach** (or **Add** to add without recording).
2. **Record 1–3 Voice Samples:** Say the word normally. vaak automatically detects when you stop speaking and saves whatever the speech engine misheard as an automatic correction right under that word.
3. **Manage Inline:** Click any word under **Your words** to record more samples, delete a mishearing chip, or type a manual mishearing (`+ Add mishearing` and press Enter).
4. **Verify Live:** Click **Test sentence** and speak a normal sentence containing your word. vaak displays **Heard → vaak wrote ✓** immediately.

> Matching is single-pass, longest-match-first, case-insensitive, and treats spaces and hyphens interchangeably (`kora mangala` matches `kora-mangala`).

---

## 8. Modes & Multi-Terminal / WSL2 Awareness

vaak selects a mode automatically in strict priority order:
1. **`Right Alt + Shift` (Override):** `Structured Prompt` (`STRUCTURED`)
2. **Terminal / Multiplexer Tool:** Active program inside `herdr`, `tmux`, `Zellij`, or direct shell:
   - Coding agents (`claude`, `codex`, `herdr`, `agy`, `aider`, `opencode`, `gemini`, `amp`, `goose`) → **`AGENT`**
   - Bare shells (`bash`, `zsh`, `fish`, `pwsh`, `powershell`, `cmd`) → **`SHELL`** (automatically adapts syntax to PowerShell, `cmd.exe`, or Linux `bash`/`zsh`!)
3. **Windows App:** Matches configured `.exe` names (including standalone `powershell.exe`, `pwsh.exe`, and `cmd.exe` → **`SHELL`**)
4. **Fallback:** `Prose` (`PROSE`)

Want step-by-step spoken prompts to try out every mode and voice action? See the [Modes & Voice Actions Test Guide](modes-test-guide.md).

### Supported Terminals, Linux & WSL2 Bridge
- **Windows & Linux Terminals:** `Rex`, `Ghostty`, `WezTerm`, `Windows Terminal` (`wt.exe`), `Alacritty`, `Kitty`, `Foot`, `Konsole`, `GNOME Terminal`, `Rio`, `Warp`, `Tabby`, `Hyper`, `MinTTY`, `ConEmu`, `Cmder`.
- **Native Linux Terminals (built in):** On Linux, `vaak` runs the terminal bridge in-process, scoped strictly to the focused terminal window's process tree, so `herdr`, `tmux`, `Zellij`, and `Neovim` work automatically with zero extra binaries.
- **WSL2 Integration (optional `vaak-bridge`):** Copy the static Linux `vaak-bridge` binary into `~/.local/bin/vaak-bridge` inside your WSL2 distro and run `chmod +x ~/.local/bin/vaak-bridge`. This unlocks:
  - **`herdr`**, **`tmux`**, and **`Zellij`** active pane and running tool detection, plus live git filename priming.
  - **Neovim** direct MessagePack-RPC insertion (`nvim_paste` in Insert mode, single-undo `nvim_put` in Normal mode).
  - **Split-pane awareness** when a Windows terminal has a WSL pane next to a Windows PowerShell pane.

---

## 9. Settings Pages at a Glance

| Page | What You Can Do |
| :--- | :--- |
| **Home** | Live test dictation box with sample prompts, active pipeline controls (Microphone, Speech to text, Clean-up), GPU/RAM meter, **Wake now** when the models are asleep, and **Stop vaak**. |
| **History** | Dictation log with one filter box (text, app, or mode) and All / With audio / Pasted / Clipboard, expandable full text (**Show all N words** / **Show less**), **Copy** (with instant confirmation), and **Play** (re-transcribes saved audio and copies the result). |
| **Modes** | Inspect and edit built-in modes, create custom modes, configure app/terminal rules, and toggle **Voice actions (Plugins)**. |
| **Dictionary** | Unified **Your words** list with 1–3 voice samples, inline mishearing chips, and live **Test sentence** check. |
| **Input** | Select microphone with live level meter, tune the double-tap window, toggle **Sounds**, and toggle **Press Enter after pasting** (`dictate_and_send` in `config.toml`; never auto-sends in `SHELL` mode). |
| **Models** | View active stack and memory usage, download/switch/delete local Speech-to-Text models, pick local or cloud Clean-up models, tune idle GPU sleep, and open the **Providers & API keys** sub-page. |
| **Privacy & cloud** | Manage local-only vs. cloud routing, jump to screen-share-safe API keys, and choose how many dictations and how much of their audio to keep. (**Clear history** is under Diagnostics.) |
| **Appearance** | Preview the live floating pill, choose the **Light** or **Dark** ceramic pill independently of Settings Light/Dark/Auto theme, pick top/bottom placement, and toggle badges. |
| **Diagnostics** | Live health check (daemon, mic, GPU, speech server, clean-up server, WSL bridge, dictionary), a **Restart** button when the speech engine check fails, **Copy a report**, **Log files** and **Settings folder** (each opens in your file manager), **Clear history**, and **Reset settings**. |
| **Help & guide** | Built-in quick reference for shortcuts, modes, selection editing, and troubleshooting. |
| **About** | Current version, **Check for updates** & one-click install, and full **Release history**. |

---

## 10. File Locations & Troubleshooting

### Where vaak Stores Files
- **Config, Models, Plugins & Logs:**
  - **Windows:** `%APPDATA%\vaak\` (`C:\Users\<you>\AppData\Roaming\vaak\`)
  - **Linux:** `~/.config/vaak/` (or `$XDG_CONFIG_HOME/vaak/`)
  - `config.toml`: General, audio, speech-to-text, clean-up, provider, and pill settings
  - `dictionary.toml`: Custom terms (`[whisper_prime]`) and mishearing fixes (`[phonetic_map]`)
  - `modes/*.toml`: Built-in and custom mode profiles
  - `plugins/*.toml`: Declarative voice action packs
  - `logs/daemon.log`: Live daemon log and latency timings
- **Binaries:** `%LOCALAPPDATA%\vaak\` (Windows) or `~/.local/share/vaak/` with symlinks in `~/.local/bin/{vaak,vaak-settings}` (Linux).
- **IPC Socket:** `\\.\pipe\vaak-ipc` (Windows) or `$XDG_RUNTIME_DIR/vaak-ipc.sock` (Linux).
- **API Keys:** Stored securely in **Windows Credential Manager** or **Linux Secret Service (`libsecret`)** (never in plaintext files).
- **Optional WSL2 Bridge (Windows):** `~/.local/bin/vaak-bridge` inside your WSL2 distro.

### Common Troubleshooting
- **First dictation after being idle takes ~1–2 seconds:** vaak unloads GPU models after `idle_unload_minutes` (default 15 min) to free graphics memory for other apps. Your next dictation wakes the engine automatically, and subsequent dictations return to ~450 ms.
- **Selection editing (*"make this concise"*, *"explain this"*) pasted the spoken words instead:** Either nothing was selected, or a terminal window was focused. Select text in a normal app and try again.
- **Selection editing or `SHELL` mode says Clean-up is off:** Enable **This PC** or **Cloud** under **Settings → Models → Clean-up** (everyday dictation remains pure speech-to-text unless you also turn on *Also rewrite everyday dictation*).
- **Pill says *"Window changed — copied to clipboard"*:** You switched to another app while vaak was still transcribing, or while a voice command was part-way through, so it avoided pasting into the wrong place. Return to your window and press `Ctrl+V` (`Ctrl+Shift+V` in a terminal).
- **Pill says *"Window changed — command stopped"*:** A different app came to the front while a voice command was running, so vaak stopped before its next keystroke. It made no copy for you to paste, because the command had no text left to hand over. Steps that had already run stay done (a search box may be left open). Go back to the app and say the command again. vaak checks which app is in front before every keystroke and paste of a command; it cannot tell one window of the same app from another, or which box inside a window has focus.
- **Pill says *"Couldn't transform — pasted your words"*:** The AI model was unavailable or returned an invalid output, so vaak fell back to your raw spoken words. Check History or `logs\daemon.log` for the exact reason.
- **A plugin pack stopped working after editing its `.toml` file:** Open **Settings → Modes → Voice actions**: the mistake is shown on the pack, or the file is listed as *Not a pack yet* with the reason (Home lists it under *Needs a look*). The same reasons are in `logs\daemon.log` (`[Plugin] skipped: ...`) and in `vaak doctor`; all other packs keep running.
- **Pill says *"Couldn't read the selection — nothing edited"* (Linux):** You asked for an edit (*"make this formal"*), and vaak could not tell whether text was selected: the clipboard already held the same text, or could not be read. Nothing was typed or changed. Copy something else, select the text again and retry.
- **Admin / elevated window warning:** Windows blocks standard apps from pasting keystrokes into Administrator windows. When that happens, vaak copies your text to the clipboard so you can press `Ctrl+V` manually.
- **Need to inspect logs quickly:** Open **Settings → Diagnostics** and click **Open** beside **Log files** or **Settings folder**.
