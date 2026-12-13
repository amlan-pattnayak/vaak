# vaak Pre-Release Modes & Voice Actions Test Guide

Use this playbook to verify every built-in mode, custom mode, and voice action on Windows 11 before tagging a release.

---

## Before You Start (Pre-flight Checklist)

1. **Speech engine running:** Open **Settings → Home** and confirm the sidebar status shows **Ready · on this PC** (or your chosen STT provider).
2. **Clean-up LLM enabled (required for `SHELL`, `STRUCTURED`, and Selection Edits):**
   - Open **Settings → Models** and make sure **Clean-up** is set to either **This PC** (local Qwen3 / Ollama) or **Cloud** (OpenRouter / Cloudflare / Groq).
   - **Important distinction:**
     - `SHELL` and `STRUCTURED` **always** call your configured Clean-up LLM (even for short 3-word requests and even when *"Apply clean-up to everyday dictation"* is OFF).
     - `PROSE` and `AGENT` use fast Tier-0 cleanup + Dictionary by default, and call the Clean-up LLM only when **Models → Clean-up tuning → Apply to everyday dictation** is ON (and the utterance is longer than the short-sentence threshold, or has a self-correction).
     - `RAW` **never** calls the LLM, even if Clean-up is ON.
3. **Pill badges visible:** Open **Settings → Appearance** and turn ON **Show the app** and **Show the mode** so you can confirm the exact mode badge on the live pill during every test.
4. **Auto-send safety test (optional):** You can turn ON **Input → Dictate and send (press Enter)** temporarily while testing **SHELL** mode to verify `never_auto_execute = true` blocks Enter on shell commands.

---

## Mode Precedence Reference

When you press **Right Alt**, `vaak` picks the mode in this exact order:

1. **Hold `Shift` + `Right Alt`** → always **STRUCTURED** (`agent-structured`)
2. **Active terminal shell or coding agent** → **SHELL** (`zsh`, `bash`, `fish`, `powershell`, `pwsh`, `cmd`) or **AGENT** (`claude`, `codex`, `herdr`, `agy`, `opencode`, `aider`, `gemini`, `amp`, `goose`)
3. **Foreground app rule** → e.g. Chrome / Edge / Slack / Outlook / Obsidian → **PROSE**; terminal emulator window → **AGENT**
4. **Fallback default mode** (configured on **Settings → Modes**) → **PROSE** by default

---

## 1. SHELL Mode (`shell-translate`) — Highest Priority Check

**Safety invariant:** `SHELL` **never** presses Enter automatically, even if *Dictate and send* is enabled. It only pastes the command for you to review and press Enter yourself.

### 1A. Windows PowerShell (Standalone or Tab in Windows Terminal / WezTerm / Rex)
- **Where to click:** Open **Windows PowerShell** (`powershell.exe` or `pwsh.exe`), or a **PowerShell tab** inside Windows Terminal / Rex / WezTerm.
- **Expected pill badge:** `SHELL` (and `Cloud` if using a cloud LLM).

| # | Say this (hold Right Alt) | What to expect pasted | Pass? |
|---|---|---|---|
| S1 | *"Show the ten largest files in this folder."* | A PowerShell command such as `Get-ChildItem -File \| Sort-Object Length -Descending \| Select-Object -First 10` (no markdown fences, no `PS>` prefix, does NOT press Enter) | [ ] |
| S2 | *"Check which process is using port 8080."* | `Get-NetTCPConnection -LocalPort 8080` (or `netstat -ano \| findstr :8080`) | [ ] |
| S3 | *"Show my git status and last five commits."* | `git status; git log -n 5 --oneline` (or equivalent one-liner) | [ ] |
| S4 | *"Show disk space on all drives."* | `Get-PSDrive -PSProvider FileSystem` (or `Get-Volume`) | [ ] |

### 1B. WSL2 Bash / Zsh / Fish
- **Where to click:** Focus a WSL2 terminal pane sitting at a bare `bash`, `zsh`, or `fish` prompt (make sure **Diagnostics → WSL bridge** is Connected).
- **Expected pill badge:** `WSL · ... · bash` (or `zsh`) + `SHELL`.

| # | Say this (hold Right Alt) | What to expect pasted | Pass? |
|---|---|---|---|
| S5 | *"Find all Rust files modified in the last two days."* | `find . -name '*.rs' -mtime -2` (exact bash/zsh syntax, NOT PowerShell, no markdown backticks, does NOT press Enter) | [ ] |
| S6 | *"Show disk usage right now."* (short 5-word test) | `df -h` (must NOT be rejected as "too short" or skipped by short-utterance bypass) | [ ] |
| S7 | *"List all files including hidden ones sorted by size."* | `ls -laS` (or `ls -lhSa`) | [ ] |
| S8 | *"Search recursively for the word clipboard in the crates folder."* | `grep -rn "clipboard" crates/` (or `rg "clipboard" crates/`) | [ ] |

### 1C. Windows Command Prompt (`cmd.exe`)
- **Where to click:** Open **Command Prompt** (`cmd.exe` or a Command Prompt tab in Windows Terminal).
- **Expected pill badge:** `SHELL`.

| # | Say this (hold Right Alt) | What to expect pasted | Pass? |
|---|---|---|---|
| S9 | *"List all folders in the current directory."* | `dir /ad` (cmd.exe syntax, not `ls` or `Get-ChildItem`) | [ ] |

### 1D. Negative / Edge Check (Clean-up LLM Off)
- Turn **Clean-up** to **Off** in **Settings → Models**, then say *"Show disk usage"* in PowerShell.
- **Expected:** Pill warns **"Couldn't transform — pasted your words"** and History records the note explaining Clean-up LLM is off (rather than silently pretending it succeeded). Turn Clean-up back ON afterward.

---

## 2. STRUCTURED Mode (`agent-structured`)

- **How to trigger:** Click in **any** app (Notepad, VS Code, Chrome, or a terminal). **Hold `Shift` first, then hold `Right Alt`**, speak, and release.
- **Expected pill badge:** `STRUCTURED`.

| # | Say this (hold Shift + Right Alt) | What to expect pasted | Pass? |
|---|---|---|---|
| ST1 | *"We need to add a retry loop to the pipe connect in ipc dot rs, keep the backoff under two seconds, and don't touch the bridge code, and add a unit test."* | A concise 1-sentence goal followed by crisp bulleted constraints/files (e.g. `ipc.rs`, backoff `< 2s`, leave bridge untouched, add unit test). Must NOT be rejected as "too long" or "unspoken words". | [ ] |
| ST2 | *"Build a settings toggle for dark mode, actually make it three options auto light and dark, save it to local storage, and don't break keyboard navigation."* | Resolves the mid-sentence correction (*"actually make it three options"*), outputs a clean goal + bullets without mentioning the abandoned "toggle". | [ ] |

---

## 3. PROSE Mode (`prose`)

- **Where to click:** Open **Notepad**, **Chrome** (e.g. Gmail compose or any text box), **Slack**, or **Obsidian**.
- **Expected pill badge:** `PROSE`.

| # | Say this (hold Right Alt) | What to expect pasted | Pass? |
|---|---|---|---|
| P1 | *"Um hey can we move the standup to uh three thirty, actually four pm, and send the notes before five."* | Clean, punctuated sentence with fillers (`um`, `uh`) removed and self-correction resolved: *"Hey, can we move the standup to 4:00 PM and send the notes before 5?"* *(Note: full self-correction rewrite requires Clean-up → Apply to everyday dictation ON; with it OFF, Tier-0 still strips fillers and fixes dictionary terms.)* | [ ] |
| P2 | *"Thanks, looks good to me."* (short 5-word test) | Fast paste with minimal latency (skips LLM via short-utterance bypass when there is no self-correction). | [ ] |
| P3 | Say a word you added to **Settings → Dictionary** (e.g. *"vaak"* or a custom name). | Exact Dictionary spelling is applied automatically. | [ ] |

---

## 4. AGENT Mode (`agent-light`)

- **Where to click:** Focus a terminal running a coding agent (`claude`, `codex`, `agy`, `opencode`, `herdr`, etc.) — or an empty terminal tab whose title is NOT a Windows PowerShell/cmd prompt.
- **Expected pill badge:** `AGENT` (and e.g. `WSL · herdr · claude` or `Win · WindowsTerminal`).

| # | Say this (hold Right Alt) | What to expect pasted | Pass? |
|---|---|---|---|
| A1 | *"Um refactor audio dot rs to uh reopen the stream on error and keep the cargo test flags dash dash nocapture."* | Clean instruction preserving technical terms, filenames (`audio.rs`), and CLI flags (`--nocapture`) verbatim — without turning it into a shell command or adding extra bullet fluff. | [ ] |
| A2 | *"Check why vaak bridge isn't detecting neovim inside tmux."* | Technical nouns (`vaak-bridge`, `neovim`, `tmux`) stay intact in natural conversational phrasing. | [ ] |

---

## 5. RAW Mode (`raw`)

- **How to trigger:** Temporarily assign **Notepad** (`notepad.exe`) to **RAW** in **Settings → Modes → Apps and terminals** (or set **Fallback mode** to **RAW**), then click inside Notepad.
- **Expected pill badge:** `RAW` (never shows `Cloud` badge, even if a cloud LLM is active).

| # | Say this (hold Right Alt) | What to expect pasted | Pass? |
|---|---|---|---|
| R1 | *"Check vaak status and list all three options verbatim without rewriting anything."* | Verbatim speech-to-text output (with Dictionary replacements only). Verify in **History** that LLM time is `0 ms` / no LLM rewrite occurred. | [ ] |

*(Remember to remove the temporary Notepad → RAW rule afterward if you don't want to keep it.)*

---

## 6. Custom Mode Check

- **Setup:** Go to **Settings → Modes → Your modes → Create a custom mode**:
  - Name: `Bullets`
  - Instructions: *"Turn the speaker's words into a short Markdown bulleted list. Output ONLY the bullets."*
  - Assign `notepad.exe` to `Bullets` under **Apps and terminals**.
- **Test in Notepad:** Hold **Right Alt** and say: *"First buy coffee beans, second update the installer readme, third test shell mode on PowerShell."*
- **Expected:** Pill badge shows `BULLETS`; output pastes as clean Markdown bullets. *(Delete the temporary custom mode afterward.)*

---

## 7. Selection Voice Editing (`zz-edit` Plugin)

- **Where to click:** Open **Notepad** (or any non-terminal editor). Paste a messy paragraph:
  > `we was thinking maybe we can push the launch to friday next week because there is still few bugs in the installer that needs fixing before friends try it`
- **Highlight the text**, then hold **Right Alt** and test each trigger:

| # | Highlight text & say | Expected result | Pass? |
|---|---|---|---|
| E1 | *"Fix grammar"* | Replaces selection in-place with grammatically corrected sentence; pill shows `EDIT` then `Fix Grammar`. | [ ] |
| E2 | *"Make this concise"* | Replaces selection with a tighter 1-sentence version. | [ ] |
| E3 | *"Make this formal"* | Replaces selection in polite, professional tone. | [ ] |
| E4 | *"Turn this into bullet points"* | Replaces selection with bullet points (`convert` trigger). | [ ] |
| E5 | *"Explain this"* (highlight any code snippet or paragraph) | **Does NOT overwrite selection** — opens the **vaak Answer Popup** with a 2–4 sentence explanation and copies it to clipboard. | [ ] |

*(Safety check: try saying *"Fix grammar"* with **nothing** selected — it should paste `"Fix grammar"` as normal dictation instead of failing or deleting anything.)*

---

## 8. Global & App Voice Actions (`zz-global`, YouTube, GitHub, VS Code)

*(Requires focus NOT inside an editable text box for browser launchers, except `insert todo` and VS Code triggers which allow editable focus.)*

| # | Where to focus | Say this | Expected result | Pass? |
|---|---|---|---|---|
| V1 | Notepad (cursor in doc) | *"Insert todo test alpha installer on clean VM"* | Pastes `TODO(YYYY-MM-DD): test alpha installer on clean VM` | [ ] |
| V2 | Desktop / non-text area of Chrome | *"Search Google Rust tokio timeout"* | Opens Google Search for `Rust tokio timeout` in your browser | [ ] |
| V3 | YouTube tab (click empty margin, not comment box) | *"Search for lo-fi coding beats"* | Focuses YouTube search bar, pastes query, submits | [ ] |
| V4 | VS Code (`Code.exe`) | *"Open file config.rs"* | Presses `Ctrl+P`, pastes `config.rs` | [ ] |

---

## Quick Verification Signals (History & Logs)

If any test behaves unexpectedly:
1. Check **Settings → History** and expand the dictation row:
   - Confirm the **mode chip** matches what you expected (`SHELL`, `STRUCTURED`, `PROSE`, `AGENT`, `RAW`).
   - Check if any **fallback note** appears (e.g., *"SHELL couldn't transform this (…)"*).
2. Open **Settings → Diagnostics → Log files → Open** and inspect `daemon.log`:
   - `[REC]` line shows exact detected target, `editable=`, `title=`, and resolved mode label.
   - `[RAW]` line shows exact Whisper/ONNX transcript before Tier-0/LLM.
   - `[LLM]` line logs if any sanity guard rejected output.
   - `[DONE]` line shows total latency (`stt` + `llm` ms), injection method, and final text.
