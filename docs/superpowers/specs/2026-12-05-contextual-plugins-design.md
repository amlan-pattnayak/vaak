# Contextual Action Plugins & First Plugin (YouTube Search) — Design Spec

**Date:** 2026-12-05  
**Status:** Approved Design — implemented. As-built corrections (2026-12-07) are marked **As built** below; the code in `crates/vaak-core/src/plugins.rs` and `crates/vaak-win32/src/context.rs` wins where this spec differs.  
**Related:** `docs/06-plugin-seam-adr.md`, `docs/ARCHITECTURE.md`

---

## 1. Goal & Scope

Enable `vaak` to execute local-first, zero-extension **contextual voice actions** when a matched application is in the foreground — starting with **YouTube Search** (saying *"search rust async tutorial"* while browsing/watching YouTube focuses the search bar, replaces any existing query, injects the spoken query via clean clipboard, and submits it).

### In Scope (v1)
- Declarative plugin registry in `vaak-core` loaded from `%APPDATA%\vaak\plugins\*.toml` (hot-reloaded on `ReloadConfig`, seeded from `defaults/plugins/`).
- Windows UI Automation (`IUIAutomation::GetFocusedElement`) focus-safety check on PTT key-down so plugin triggers never hijack normal dictation inside comment boxes or forms.
- Reusable Win32 `ActionExecutor` supporting `send_keys`, `wait_ms`, `paste_payload`, and `press_enter` with foreground-window verification and UIPI fallback. (**As built:** later slices added `paste_template`, `open_url`, `read_selection` and `llm_transform`; see "Step kinds" in §3.)
- First shipped plugin: `defaults/plugins/youtube.toml` (`search` action).
- Pill HUD `Done` preview and `HistoryStore` recording (`method = "plugin:<plugin_id>:<action_id>"`).

### Explicitly Out of Scope (v1)
- Full UIA DOM/accessibility tree walking (`uia_focus` step reserved for future apps lacking keyboard shortcuts).
- Browser extensions or Native Messaging hosts.
- Dedicated Plugins settings page in `vaak-settings.exe` (plugins are configured via `%APPDATA%\vaak\plugins\*.toml` in v1).
- Global wake-word triggers when the target app is not focused.

---

## 2. Architecture & Data Flow

```text
PTT down
  └─► ContextDetector::detect()
        ├─ process_name, window_title, hwnd (existing + hwnd for pre-exec check)
        ├─ wsl: Option<WslContext> (existing)
        └─ focus_editable: bool   (NEW: Win32 UIA GetFocusedElement, < 10 ms)

PTT up → Audio → Whisper STT → Tier 0 (filler strip + dictionary phonetic_map)
  └─► PluginRegistry::match_intent(tier0_text, ctx)
        ├─ Matched
        │     └─► ActionExecutor::execute(plan, ctx)
        │           ├─ Foreground HWND still matches?
        │           │     ├─ Yes → run steps → HudState::Done + HistoryStore
        │           │     └─ No  → abort steps, warn & copy payload to clipboard
        │           └─ UIPI SendInput==0 → abort steps, warn & keep payload on clipboard
        └─ Not matched
              └─► Standard pipeline (optional LLM → WSL bridge / Win32ClipboardInjector)
```

### Module Boundaries
1. **`vaak-core/src/ports.rs`**:
   - Add `#[serde(default)] pub focus_editable: bool` and `#[serde(default)] pub hwnd: isize` to `TargetContext`.
2. **`vaak-core/src/plugins.rs`** *(new, 100% OS-agnostic)*:
   - Defines `PluginSpec`, `PluginMatch`, `PluginAction`, `ActionSafety`, `ActionStep`, `ExecutionPlan`, `PluginRegistry`.
   - Pure matching and plan-building logic; zero Win32 imports, fully unit-tested on Linux and Windows.
3. **`vaak-win32/src/context.rs`**:
   - Captures `hwnd.0 as isize` on `TargetContext`.
   - Calls `is_focus_editable()` using `windows::Win32::UI::Accessibility` (`CoInitializeEx`, `CUIAutomation`, `GetFocusedElement`).
   - **As built:** returns `true` when the focused element's `CurrentControlType` is `UIA_EditControlTypeId`, or when it exposes a `ValuePattern` (`GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)`) whose `CurrentIsReadOnly` is `false`. `UIA_DocumentControlTypeId` does **not** count as editable: Chromium reports ordinary web pages (e.g. a YouTube watch page) as Document, so counting it would block every browser plugin. (The original design also listed Document.)
   - Terminals (Rex, Windows Terminal, WezTerm, …) report not-editable in practice (227 of 230 terminal dictations in `daemon.log`), so `focus_editable` gives terminals no protection; see the terminal rules in §3.
   - Fails open to `false` on any COM/UIA error so dictation is never blocked.
4. **`vaak-win32/src/action.rs`** *(new, `#[cfg(windows)]`)*:
   - `Win32ActionExecutor::execute(plan: &ExecutionPlan, ctx: &TargetContext) -> Result<InjectOutcome>`.
   - Verifies `GetForegroundWindow().0 as isize == ctx.hwnd` before sending any keys.
   - Executes `ActionStep` variants in order using staged `SendInput` (15 ms transitions) and `Win32ClipboardInjector` for `paste_payload`.
5. **`vaak-cli/src/main.rs`**:
   - Loads `PluginRegistry` from `root.join("plugins")` on startup and refreshes it on `IpcRequest::ReloadConfig`.
   - Checks `plugins.match_intent(&tier0_text, &active_ctx)` immediately after Tier 0 and before LLM/standard injection.

---

## 3. Declarative TOML Schema (`%APPDATA%\vaak\plugins\*.toml`)

```toml
id = "youtube"
label = "YouTube"
enabled = true

[match]
processes = ["chrome.exe", "msedge.exe", "brave.exe", "firefox.exe"]
window_title_contains = ["YouTube"]

[[actions]]
id = "search"
label = "Search"
triggers = ["search", "search for", "find"]
safety = "read_only"                   # "read_only" | "mutating"
allow_in_editable = false              # default false
require_payload = true                 # default true
strip_trailing_punctuation = true      # default true
auto_submit = true                     # default false
allow_mutating_auto_submit = false     # explicit opt-in required if safety == "mutating"

steps = [
  { kind = "send_keys", keys = "/" },
  { kind = "wait_ms", ms = 80 },
  { kind = "send_keys", keys = "Ctrl+A" },
  { kind = "paste_payload" },
  { kind = "press_enter" },
]
```

### Step kinds (**As built**, `ActionStep` in `plugins.rs`)
The original v1 design had four steps (`send_keys`, `wait_ms`, `paste_payload`, `press_enter`). The engine now has eight, all tagged by `kind`:

| `kind` | Fields | What it does |
| :--- | :--- | :--- |
| `send_keys` | `keys` | Sends a chord (grammar in §4, plus media keys). |
| `wait_ms` | `ms` | Sleeps, clamped to `0..=1000` ms. |
| `paste_payload` | — | Pastes the spoken payload via the clean clipboard. |
| `paste_template` | `template` | Pastes a snippet with `{{payload}}`, `{{clipboard}}`, `{{date}}`, `{{time}}` expanded. |
| `open_url` | `template` | Opens a URL with `{{query}}` / `{{payload}}` percent-encoded; only `http(s)://` is allowed. Plans made only of `open_url` / `wait_ms` skip the foreground-window check. |
| `read_selection` | — | Marks the action as acting on the current selection; the daemon copies it (`Ctrl+C`, clipboard restored) before running. |
| `llm_transform` | `system_prompt`, `output` (`replace` \| `clipboard`, default `replace`) | Runs the selection through the clean-up LLM and replaces it, or copies the answer and opens the Explain popup. Handled by the daemon, not `ActionExecutor`. |
| `press_enter` | — | Presses Enter only when `effective_auto_submit` is true. |

### Matching & Safety Rules
- **Context match:** `plugin.enabled == true`, `ctx.process_name` matches `plugin.match.processes` (case-insensitive, or matches all processes if empty), AND at least one entry in `window_title_contains` appears in `ctx.window_title` (case-insensitive, or matches all titles if empty).
- **Focus-safety gate:** If `ctx.focus_editable == true` and `action.allow_in_editable == false`, the action is skipped and normal dictation proceeds.
- **Terminal rules (As built, commit `1c633a5`):** because terminals report `focus_editable == false`, `allow_in_editable` does not protect them. Instead, whenever the focused window may be a terminal (`ctx.kind != WindowsNative`, which also covers unidentified windows such as an elevated terminal that hides its process name), `match_intent`:
  - skips every action with a `read_selection` step (its `Ctrl+C` would interrupt the program running in the terminal), and
  - ignores one-word triggers in **global** packs (no `processes` and no `window_title_contains`, e.g. `zz-global`, `zz-edit`), so *"google …"* or *"youtube …"* at the start of a sentence is dictated, while *"search google …"* still fires. App-specific packs keep their one-word triggers.
- **AI actions with nothing to act on (As built, daemon side):** a matched selection action with nothing selected (or an `llm_transform` action without `read_selection` while clean-up is off) is pasted as ordinary dictation rather than dropped.
- **Trigger match:** Triggers are sorted longest-first before matching. Match is case-insensitive at the start of `tier0_text` on a word boundary (followed by whitespace, punctuation like `,` / `:`, or end of string). Any leading whitespace/comma/colon after the trigger is trimmed to form `payload`.
- **Payload normalization:** If `strip_trailing_punctuation == true`, strip trailing `.`, `,`, `?`, `!` from `payload`. If `require_payload == true` and `payload.is_empty()`, do not match.
- **Safety invariant:**
  ```rust
  effective_auto_submit = action.auto_submit
      && (action.safety == ActionSafety::ReadOnly || action.allow_mutating_auto_submit);
  ```
  `ActionStep::PressEnter` is silently skipped when `effective_auto_submit == false`.
- **Step bounds:** `ActionStep::WaitMs { ms }` is clamped to `0..=1000` ms.

---

## 4. `send_keys` Chord Grammar

Supported tokens in `keys = "..."` (split on `+`, case-insensitive):
- **Modifiers:** `Ctrl` (`VK_CONTROL`), `Alt` (`VK_MENU`), `Shift` (`VK_SHIFT`), `Win` (`VK_LWIN`).
- **Named keys:** `Enter` (`VK_RETURN`), `Tab` (`VK_TAB`), `Escape`/`Esc` (`VK_ESCAPE`), `Space` (`VK_SPACE`), `Backspace` (`VK_BACK`), `Delete` (`VK_DELETE`).
- **Single ASCII characters:** `A`–`Z`, `0`–`9`, and common punctuation (`/`, `.`, `,`, `-`, `=`) resolved via `VkKeyScanW` on Windows so keyboard layouts are respected.

Key transitions use staged `SendInput` (15 ms between key-down and key-up). Injected events carry `LLKHF_INJECTED` and are ignored by `vaak`'s `WH_KEYBOARD_LL` hook.

---

## 5. HUD, History & Error Handling

- **Pill `Done`:** Displays `"{plugin.label} · {action.label} — {payload}"` (truncated cleanly by `RunePillHud`).
- **History (`DictationRecord`):**
  - `detail`: `Some(format!("{} · {}", plugin.label, action.label))`
  - `text`: `payload`
  - `method`: `format!("plugin:{}:{}", plugin.id, action.id)`
  - `outcome`: `"pasted"` (or `"clipboard"` on foreground mismatch / UIPI fallback)
- **Foreground changed mid-transcription:** If `GetForegroundWindow()` no longer matches `ctx.hwnd` when execution begins, `ActionExecutor` aborts keystrokes, writes `payload` to the clipboard (with `Win+V` exclusion), and returns a clipboard-fallback outcome with a pill warning (`"Window changed — copied to clipboard"`).
- **Missing `plugins/` directory:** Treated cleanly as an empty registry (zero errors on existing installations).

---

## 6. Testing Strategy

1. **Unit tests (`vaak-core/src/plugins.rs`):**
   - Loads and validates `defaults/plugins/youtube.toml`.
   - Longest-prefix matching (`"search for rust async"` → `"rust async"`).
   - Trailing punctuation stripping (`"Search, rust async tutorial."` → `"rust async tutorial"`).
   - `focus_editable = true` suppresses action when `allow_in_editable = false`.
   - Empty payload rejected when `require_payload = true`.
   - `safety = "mutating"` blocks `effective_auto_submit` unless `allow_mutating_auto_submit = true`.
   - Disabled plugin or non-matching window title/process returns `None`.
2. **Live Windows acceptance tests:**
   - YouTube browsing/watching in Chrome → Right Alt → *"search rust async tutorial"* → focuses search bar via `/`, clears old query, pastes `rust async tutorial`, presses Enter, `Win+V` remains clean.
   - YouTube comment box focused in Chrome → Right Alt → *"search for the timestamp at 4:20"* → UIA detects `focus_editable = true`, plugin skipped, normal dictation lands in comment box.
   - Alt-tab away during Whisper processing → plugin aborts keystrokes safely and copies payload to clipboard.
