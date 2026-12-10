# Contextual Action Plugins & YouTube Search — Implementation Plan

**Date:** 2026-12-05  
**Spec:** [2026-12-05-contextual-plugins-design.md](../specs/2026-12-05-contextual-plugins-design.md)  
**Target:** Ship declarative `%APPDATA%\vaak\plugins\*.toml` engine + Win32 UIA focus safety + `Win32ActionExecutor` + `youtube.toml` in `vaak.exe`.

---

## Task 1 — Extend `TargetContext` & Build `vaak-core/src/plugins.rs`

**Files:**
- Modify `crates/vaak-core/src/ports.rs`
- Create `crates/vaak-core/src/plugins.rs`
- Modify `crates/vaak-core/src/lib.rs`
- Create `defaults/plugins/youtube.toml`

**Steps:**
1. Add `#[serde(default)] pub focus_editable: bool` and `#[serde(default)] pub hwnd: isize` to `TargetContext` in `ports.rs` (defaulting to `false` / `0` so all existing callers and tests stay green).
2. Create `crates/vaak-core/src/plugins.rs` with:
   - `PluginSpec`, `PluginMatch`, `PluginAction`, `ActionSafety` (`ReadOnly` | `Mutating`), `ActionStep` (`SendKeys`, `WaitMs`, `PastePayload`, `PressEnter`), `ExecutionPlan`, and `PluginRegistry`. *(As built: `ActionStep` later gained `PasteTemplate`, `OpenUrl`, `ReadSelection` and `LlmTransform`; see the spec's "Step kinds".)*
   - `PluginRegistry::load_dir(dir: &Path) -> Result<Self>` (treats missing directory as empty registry; sorts plugins deterministically by `id`).
   - `PluginRegistry::match_intent(&self, tier0_text: &str, ctx: &TargetContext) -> Option<ExecutionPlan>` implementing:
     - `enabled` check + case-insensitive process & window-title substring matching.
     - `focus_editable` suppression unless `allow_in_editable == true`.
     - Longest-prefix case-insensitive trigger matching on a word boundary, stripping leading whitespace/comma/colon after the trigger.
     - Optional trailing punctuation stripping (`.`, `,`, `?`, `!`) and `require_payload` guard.
     - Hard safety invariant: `effective_auto_submit = action.auto_submit && (action.safety == ActionSafety::ReadOnly || action.allow_mutating_auto_submit)`.
3. Export `pub mod plugins;` in `crates/vaak-core/src/lib.rs`.
4. Add unit tests in `plugins.rs` covering all matching, punctuation, focus-safety, empty-payload, mutating-safety, and `defaults/plugins/youtube.toml` parsing cases.

**Verification:** `cargo test -p vaak-core` (runs on both Linux and Windows in CI).

---

## Task 2 — Win32 UIA Focus-Safety Check in `vaak-win32/src/context.rs`

**Files:**
- Modify `crates/vaak-win32/Cargo.toml`
- Modify `crates/vaak-win32/src/context.rs`

**Steps:**
1. Add `Win32_System_Com`, `Win32_System_Variant`, and `Win32_UI_Accessibility` features to `windows = "0.58"` in `crates/vaak-win32/Cargo.toml`.
2. In `crates/vaak-win32/src/context.rs`:
   - Set `hwnd: hwnd.0 as isize` on `TargetContext`.
   - Implement `is_focus_editable() -> bool`:
     - Calls `CoInitializeEx(None, COINIT_APARTMENTTHREADED)` (ignoring `RPC_E_CHANGED_MODE`).
     - Creates `IUIAutomation` via `CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)`.
     - Calls `GetFocusedElement()`.
     - Checks `CurrentControlType()` against `UIA_EditControlTypeId` and `UIA_DocumentControlTypeId`, or checks `UIA_IsValuePatternAvailablePropertyId` (true) + `UIA_ValueIsReadOnlyPropertyId` (false). *(As built: Document does not count, because Chromium reports ordinary web pages as Document; the check is Edit control type, or a `ValuePattern` whose `CurrentIsReadOnly` is false. Terminals report not-editable; see the spec's terminal rules.)*
     - Fails open to `false` on any error.

---

## Task 3 — Win32 `ActionExecutor` (`vaak-win32/src/action.rs`)

**Files:**
- Create `crates/vaak-win32/src/action.rs`
- Modify `crates/vaak-win32/src/clipboard.rs` (expose clean clipboard-only write helper for foreground-mismatch fallback)
- Modify `crates/vaak-win32/src/lib.rs`

**Steps:**
1. Export `pub mod action;` in `crates/vaak-win32/src/lib.rs`.
2. Implement `Win32ActionExecutor::execute(plan: &ExecutionPlan, ctx: &TargetContext) -> Result<ActionOutcome>`:
   - Foreground guard: if `ctx.hwnd != 0 && GetForegroundWindow().0 as isize != ctx.hwnd`, write `plan.payload` to the clipboard (with `Win+V` exclusions) and return `ActionOutcome::ForegroundChangedFallbackClipboard`.
   - Iterate `plan.steps`:
     - `ActionStep::SendKeys { keys }`: parse chord (`Ctrl`/`Alt`/`Shift`/`Win` + named key or ASCII char via `VkKeyScanW`), send staged `SendInput` (15 ms settle). If `SendInput == 0`, copy payload to clipboard and return `ActionOutcome::BlockedByUipiFallbackClipboard`.
     - `ActionStep::WaitMs { ms }`: sleep `ms.min(1000)` ms.
     - `ActionStep::PastePayload`: call `Win32ClipboardInjector.inject(&plan.payload, ctx, false)`.
     - `ActionStep::PressEnter`: if `plan.effective_auto_submit`, send staged `VK_RETURN`.
3. Add unit tests for the chord parser (`"/"`, `"Ctrl+A"`, `"Ctrl+Shift+P"`, `"Enter"`, `"Escape"`).

---

## Task 4 — Wire Plugins into `vaak-cli` Daemon & Bootstrap Seeding

**Files:**
- Modify `crates/vaak-cli/src/main.rs`
- Modify `scripts/fetch-models.ps1`

**Steps:**
1. In `run_daemon`:
   - Load `let mut plugins = PluginRegistry::load_dir(&root.join("plugins")).unwrap_or_default();` at startup (and auto-seed `defaults/plugins/youtube.toml` if `%APPDATA%\vaak\plugins\` doesn't exist yet? Or seed via `fetch-models.ps1` + auto-create `plugins/youtube.toml` on first run if `plugins/` dir is absent so existing alpha installs get YouTube immediately!).
   - Reload `plugins` inside `IpcRequest::ReloadConfig`.
   - Right after Tier 0 (`prepare_cleanup_stage`) and before LLM/standard injection:
     - Call `plugins.match_intent(&tier0_text, &active_ctx)`.
     - On `Some(plan)`: execute via `Win32ActionExecutor::execute(&plan, &active_ctx)`, update `hud` with `HudState::Done { preview: format!("{} · {} — {}", plan.plugin_label, plan.action_label, plan.payload) }` (or `HudState::Warning` on foreground-changed/UIPI fallback), and push `DictationRecord` to `HistoryStore` with `detail = Some(format!("{} · {}", plan.plugin_label, plan.action_label))` and `method = format!("plugin:{}:{}", plan.plugin_id, plan.action_id)`.
2. In `vaak doctor`: print `[Plugins] PASS  N loaded (...)` alongside `[Modes]`.
3. In `scripts/fetch-models.ps1`: seed `defaults/plugins/*.toml` into `%APPDATA%\vaak\plugins\`.

---

## Task 5 — CI Build, Download & Live Windows Verification

1. Push to `main` on `amlan-pattnayak/vaak` — verify `vaak-core` + `vaak-win32` unit tests pass and `vaak.exe` builds green on GitHub Actions.
2. Download updated `vaak.exe` to `vaak/bin/alpha-alpha/vaak-windows-x64/vaak.exe` and copy to `C:\Users\apatt\vaak-alpha\`.
3. Run live acceptance checks:
   - YouTube in Chrome (browsing/watching) → Right Alt → *"search rust async tutorial"* → focuses search bar, clears old text, pastes `rust async tutorial`, presses Enter, `Win+V` clean.
   - YouTube comment box focused → Right Alt → *"search for the timestamp at 4:20"* → UIA detects editable focus, skips plugin, pastes verbatim into comment box.
   - Check `vaak-settings.exe` History → shows `YouTube · Search` row with the query.
