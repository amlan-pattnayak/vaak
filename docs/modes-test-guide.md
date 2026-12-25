# vaak Pre-Release Modes & Voice Actions Test Guide

Use this playbook to verify every built-in mode, custom mode, and voice action on Windows 11 before tagging a release.

---

## Before You Start (Pre-flight Checklist)

1. **Speech engine running:** Open **Settings → Home** and confirm the sidebar status shows **Ready · on this PC**.
2. **Clean-up LLM enabled (required for `SHELL`, `STRUCTURED`, and Selection Edits):**
   - Open **Settings → Home** and set **Clean-up** to either **This PC** (local Qwen3 / Ollama) or **Cloud** (OpenRouter / Cloudflare / Groq). The models themselves are chosen under **Settings → Models → AI model (edits & clean-up)**.
   - **Important distinction:**
     - `SHELL` and `STRUCTURED` **always** call your configured Clean-up LLM (even for short 3-word requests and even when *"Also rewrite everyday dictation"* is OFF).
     - `PROSE` and `AGENT` use fast Tier-0 cleanup + Dictionary by default, and call the Clean-up LLM only when **Models → AI model (edits & clean-up) → Also rewrite everyday dictation** is ON (and the utterance is longer than the short-sentence threshold, or has a self-correction).
     - `RAW` **never** calls the LLM, even if Clean-up is ON.
3. **Pill badges visible:** Open **Settings → Appearance** and turn ON **Show the app** and **Show the mode** so you can confirm the exact mode badge on the live pill during every test.
4. **Auto-send safety test (optional):** You can turn ON **Input → Press Enter after pasting** temporarily while testing **SHELL** mode to verify `never_auto_execute = true` blocks Enter on shell commands.

---

## Mode Precedence Reference

When you press **Right Alt**, `vaak` picks the mode in this exact order:

1. **Hold `Shift` + `Right Alt`** → always **STRUCTURED** (`agent-structured`)
2. **Active terminal shell or coding agent** → **SHELL** (`zsh`, `bash`, `fish`, `powershell`, `pwsh`, `cmd`) or **AGENT** (`claude`, `codex`, `herdr`, `agy`, `opencode`, `aider`, `gemini`, `amp`, `goose`)
3. **Foreground app rule** → e.g. Chrome / Edge / Slack / Outlook / Obsidian → **PROSE**; terminal emulator window → **AGENT**
4. **Fallback default mode** (configured on **Settings → Modes**) → **PROSE** by default

---

## 1. SHELL Mode (`shell-translate`) — Highest Priority Check

**Safety invariant:** `SHELL` **never** presses Enter automatically, even if *Press Enter after pasting* is on. It only pastes the command for you to review and press Enter yourself.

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
- **Where to click:** Focus a WSL2 terminal pane sitting at a bare `bash`, `zsh`, or `fish` prompt (make sure **Diagnostics → WSL2 bridge** is Connected).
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
| P1 | *"Um hey can we move the standup to uh three thirty, actually four pm, and send the notes before five."* | Clean, punctuated sentence with fillers (`um`, `uh`) removed and self-correction resolved: *"Hey, can we move the standup to 4:00 PM and send the notes before 5?"* *(Note: full self-correction rewrite requires *Also rewrite everyday dictation* ON; with it OFF, Tier-0 still strips fillers and fixes dictionary terms.)* | [ ] |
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
| R1 | *"Check vaak status and list all three options verbatim without rewriting anything."* | Verbatim speech-to-text output (with Dictionary replacements only). Verify in `daemon.log` that the `[DONE]` line shows `llm` at `0 ms` (History shows only words, mode and total time). | [ ] |

*(Remember to remove the temporary Notepad → RAW rule afterward if you don't want to keep it.)*

---

## 6. Custom Mode Check

- **Setup:** Go to **Settings → Modes → Your modes → Create a custom mode**:
  - Name: `Bullets`
  - Instructions: *"Turn the speaker's words into a short Markdown bulleted list. Output ONLY the bullets."*
  - Assign `notepad.exe` to `Bullets` under **Apps and terminals**.
  - Turn ON **Models → AI model (edits & clean-up) → Also rewrite everyday dictation**: a custom mode at the default *Standard clean-up* level only reaches the LLM with that switch on. With it off, your words are pasted as spoken.
- **Test in Notepad:** Hold **Right Alt** and say: *"First buy coffee beans, second update the installer readme, third test shell mode on PowerShell."*
- **Expected:** Pill badge shows your mode's name; output pastes as clean Markdown bullets. *(Delete the temporary custom mode afterward.)*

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

*(Requires focus NOT inside an editable text box for browser launchers. `insert todo`, the VS Code triggers, selection editing and the meetings commands allow editable focus.)*

*(Every phrase in this table has two or more words, so it runs on plain **Right Alt**. One-word commands are section 9.)*

| # | Where to focus | Say this | Expected result | Pass? |
|---|---|---|---|---|
| V1 | Notepad (cursor in doc) | *"Insert todo test alpha installer on clean VM"* | Pastes `TODO(YYYY-MM-DD): test alpha installer on clean VM` | [ ] |
| V2 | Desktop / non-text area of Chrome | *"Search Google Rust tokio timeout"* | Opens Google Search for `Rust tokio timeout` in your browser | [ ] |
| V3 | YouTube tab (click empty margin, not comment box) | *"Search for lo-fi coding beats"* | Focuses YouTube search bar, pastes query, submits | [ ] |
| V4 | VS Code (`Code.exe`) | *"Open file config.rs"* | Presses `Ctrl+P`, pastes `config.rs` | [ ] |

---

## 9. The Command Key (`Ctrl + Right Alt`) and the One-Word Rule

Hold **Ctrl**, then **Right Alt**. The pill badge reads `COMMAND`, and nothing is typed unless a command matches. No mode applies on this key.

| # | Where to focus | Key | Say this | Expected result | Pass? |
|---|---|---|---|---|---|
| C1 | YouTube tab (empty margin) | Ctrl + Right Alt | *"Pause"* | The video pauses | [ ] |
| C2 | YouTube tab (empty margin) | Right Alt | *"Pause"* | The word is typed or pasted as dictation; pill says *"Typed — hold Ctrl for a command"* | [ ] |
| C3 | Desktop / non-text area of Chrome | Ctrl + Right Alt | *"Google rust tokio timeout"* | Opens a Google search (with the cursor in a text box it stands down: *"No command matched"*) | [ ] |
| C4 | Notepad | Ctrl + Right Alt | *"The weather is nice today"* | Nothing is typed; pill says *"No command matched"* | [ ] |
| C5 | Gmail tab | either key | *"Search Google rust traits"* | The global Google search runs, not Gmail's own search: the longer trigger wins on both keys | [ ] |
| C6 | Notepad, text selected | Ctrl + Right Alt | *"Proofread"* | The selection is corrected in place | [ ] |

---

## 10. Commands with a Number, and Commands for Another App

**Before you start:** vaak adds built-in packs that are missing but never overwrites one you already have. On an install from before these commands existed, `vscode.toml` has no *"go to line"*. Rename or delete `vscode.toml` in the packs folder (**Settings → Modes → Voice actions → Open folder**) and restart vaak to get the current one. `zz-meetings.toml` is added by itself.

| # | Where to focus | Say this (either key) | Expected result | Pass? |
|---|---|---|---|---|
| N1 | VS Code | *"Go to line 240"* | `Ctrl+G`, `240`, Enter: the cursor moves to line 240 | [ ] |
| N2 | VS Code | *"Go to line two hundred and forty"* | Same as N1 | [ ] |
| N3 | VS Code | *"Go to line 240 of the contract and check it"* | Typed as dictation on Right Alt; *"No command matched"* on the command key | [ ] |
| M1 | Any app, Teams open in a meeting | *"Mute Teams"* | Teams mutes or unmutes, and you are returned to the app you were in | [ ] |
| M2 | Any app, Teams not running | *"Mute Teams"* | Pill says *"App isn't open — command stopped"*; nothing is sent | [ ] |
| M3 | Any app | *"Teams video call moved to Friday"* | Typed as dictation on Right Alt, *"No command matched"* on the command key: a command for another app must be the whole sentence | [ ] |

Zoom has the same commands (*"mute zoom"*, *"zoom camera"*) and needs a meeting window open. On Linux under Wayland these commands are refused.

---

## 11. Seeing What You Can Say

| # | Do this | Expected result | Pass? |
|---|---|---|---|
| L1 | In a YouTube tab, hold **Ctrl + Right Alt** and say nothing | After about half a second a list of up to six commands appears above the pill | [ ] |
| L2 | Let go without speaking | The list closes; nothing is typed and no "No command matched" appears | [ ] |
| L3 | Hold again and say one of the listed commands | It runs | [ ] |
| L4 | Hold, say *"more"*, let go | The full list appears and stays without the key held; it closes at your next command or after 20 seconds | [ ] |
| L5 | Hold the key with the cursor in a text box | Commands that stand down in a text box are not listed | [ ] |

The list needs the default (Rune) pill.

---

## 12. Checking a Pack in Settings (Modes → Voice actions)

| # | Do this | Expected result | Pass? |
|---|---|---|---|
| A1 | In **Try a command**, type `pause`, choose YouTube | The command key column shows the steps; the dictation key column says why it does not run (one word) | [ ] |
| A2 | Type `the weather is nice` | Both columns say *"Runs nothing"* with the reason | [ ] |
| A3 | Click **Open file** on a pack, break a trigger (remove a `}` from a slot), save | Within a few seconds the pack shows a mistake count and the reason under that command; Home lists it under *Needs a look* | [ ] |
| A4 | Save a file `notes.toml` containing plain text into the packs folder (**Open folder**) | It is listed as *Not a pack yet* with the reason; the other packs still work | [ ] |
| A5 | Fix both files, then use the fixed command with the daemon running | It works at the next key press, with no restart | [ ] |
| A6 | Switch a pack off, then hold the command key silently in its app | Its commands are not in the list and do not run | [ ] |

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
