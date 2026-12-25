# Open items

The list of known problems and unfinished work in vaak. It stands in for an issue tracker. Two later items were opened as GitHub issues and are not repeated here: #32 (the command list's numeric probes and spelled-out numbers) and #34 (Tier 0 clean-up in "Try a command").
Each item has an ID that does not change. When an item is done, set its **Status** to `Done (PR #n)`
rather than deleting it.

File and line references were originally recorded against commit `fea825d` and have drifted since PRs #9–#15 (statuses re-checked against `main` after PR #19, 2026-12-26). Search for the named symbol or function rather than relying on older line numbers.

## How items are rated

- **Risk:** how likely the change is to break vaak, and how far the damage could spread.
  - **Low:** stays inside one component, is easy to revert, and can be covered by tests in CI.
  - **Medium:** touches a shared path (audio capture, the keyboard hook, pasting, the WSL bridge)
    or changes behavior users already rely on.
  - **High:** changes how the daemon owns state or runs work at the same time, across many
    components, in code that CI does not test.
- **Work:** the rough number of lines added, moved or removed, tests included. Each item lists
  the files it touches.
  - **XS:** under 20 lines.
  - **S:** 20–100 lines.
  - **M:** 100–300 lines.
  - **L:** more than 300 lines.
- **Value:** who gains, and what they gain:
  - **Users:** everyone who dictates with vaak.
  - **Developers:** people who dictate into WSL terminals and coding agents.
  - **Maintainers:** people who work on vaak's code.

CI runs unit tests for `vaak-core`, `vaak-bridge-proto`, `vaak-win32`, and `vaak-stt-onnx` on Windows, and for
`vaak-core`, `vaak-bridge-proto`, `vaak-bridge`, `vaak-linux`, `vaak-stt-onnx` and the Settings binary on Linux (9 CI jobs including Settings and Installer packaging). Nothing in `vaak-cli` (the daemon's
`main.rs`) is tested. Every item that changes `main.rs` must be checked on Windows by hand.

## Summary

| ID | Item | Area | Risk | Work | Status |
|---|---|---|---|---|---|
| [OI-01](#oi-01-slow-settings-requests-block-the-daemon) | Slow Settings requests block the daemon | Daemon | High | L | Open |
| [OI-02](#oi-02-a-voice-sample-can-overwrite-a-dictation-in-progress) | A voice sample can overwrite a dictation in progress | Daemon | Low | XS | Done (PR #19) |
| [OI-03](#oi-03-settings-gives-restart-speech-3-s) | Settings gives Restart speech 3 s | Settings | Low | XS | Done (PR #19) |
| [OI-04](#oi-04-esc-cannot-cancel-a-dictation-being-processed) | Esc cannot cancel a dictation being processed | Daemon, hotkey | High | M–L | Open |
| [OI-05](#oi-05-tray-replay-fails-when-the-models-are-unloaded) | Tray Replay fails when the models are unloaded | Daemon | Low | XS | Done (PR #19) |
| [OI-06](#oi-06-configurable-hotkeys) | Configurable hotkeys | Hotkey, Settings | Medium–High | L | Open |
| [OI-07](#oi-07-hotkey-state-machine-has-no-tests) | Hotkey state machine has no tests | Hotkey | Medium | L | Open |
| [OI-08](#oi-08-esc-during-a-hold-leaves-stale-press-state) | Esc during a hold leaves stale press state | Hotkey | Low | XS | Done (PR #19) |
| [OI-09](#oi-09-leftover-key-capture-plumbing) | Leftover key-capture plumbing | Hotkey, IPC, Settings | Low | M | Open |
| [OI-10](#oi-10-tmux-and-plain-terminal-panes-report-the-wrong-program) | tmux and plain-terminal panes report the wrong program | WSL bridge | Low | S–M | Open |
| [OI-11](#oi-11-tmux-inside-herdr-gets-no-mode) | tmux inside herdr gets no mode | WSL bridge | Medium | S–M | Open |
| [OI-12](#oi-12-the-microphone-picker-does-nothing) | The microphone picker does nothing | Audio, Settings | Medium | S | Open |
| [OI-13](#oi-13-open-the-microphone-only-while-dictating-does-nothing) | "Open the microphone only while dictating" does nothing | Audio, Settings | Medium | S | Open |
| [OI-14](#oi-14-the-sounds-switch-does-nothing) | The Sounds switch does nothing | Daemon, Settings | Low | S | Done (PR #14) |
| [OI-15](#oi-15-the-pills-screen-choice-does-nothing) | The pill's screen choice does nothing | HUD, Settings | Low–Medium | S | Open |
| [OI-16](#oi-16-a-language-change-waits-for-a-speech-restart) | A language change waits for a speech restart | Daemon | Low | XS | Done (PR #11/#12) |
| [OI-17](#oi-17-the-models-page-always-says-ready) | The Models page always says Ready | Settings | Low | S | Done (PR #12/#13) |
| [OI-18](#oi-18-a-window-switch-just-after-ctrlc-reads-as-nothing-selected) | A window switch just after Ctrl+C reads as "nothing selected" | Paste | Low | XS | Open |
| [OI-19](#oi-19-the-vad-range-note-repeats-on-every-recording) | The `[VAD]` range note repeats on every recording | Daemon | Low | XS | Open |
| [OI-20](#oi-20-the-gdi-fallback-pill-ignores-the-pill-settings) | The GDI fallback pill ignores the pill settings | HUD | Low | S | Open |
| [OI-21](#oi-21-design-docs-describe-the-old-trigger-rule) | Design docs describe the old trigger rule | Docs | Low | XS | Closed (the docs were removed) |
| [OI-22](#oi-22-settings-gives-voice-samples-20-s) | Settings gives voice samples 20 s | Settings | Low | XS | Done (PR #19) |
| [OI-23](#oi-23-a-misheard-command-word-only-works-on-its-own) | A misheard command word only works on its own | Plugins | Low | XS | Partly done (PR #19) |

---

## Daemon

### OI-01 Slow Settings requests block the daemon

**Status:** Open · **Risk:** High · **Work:** L

`run_daemon` (`crates/vaak-cli/src/main.rs`, about 2,100 of the file's 2,970 lines) handles
everything in one `tokio::select!` loop: hotkeys, tray clicks, idle unload and requests from
Settings. Each handler is awaited inline, so a slow one stalls all the others.

| Request | Worst case | What it waits for |
|---|---|---|
| Replay (Settings' Play) | about 90 s; 135 s in theory | the speech engine starting (30 s), transcription (30 s), llama-server (45 s), the LLM (30 s) |
| RestartSpeech | 45 s | the speech engine starting |
| RecordSample / TestDictionary | about 65 s | the mic (4.5–6 s), the speech engine starting (30 s), transcription (30 s) |

While the loop is blocked:

- **Hotkey presses queue up.** When the loop frees, they replay back to back. The recording is
  then too short and is dropped; a hold of 250 ms or more now says "No audio (held …)" on the pill. If the key is still held,
  recording starts late and the first words are lost.
- **Abandoned requests still run.** The IPC server never notices that Settings stopped waiting
  (`handle_ipc_stream` in `crates/vaak-core/src/ipc.rs`). Repeated Play clicks stack up, and a queued voice
  sample opens the mic later.
- **Settings no longer shows vaak as offline.** The IPC server answers a status request itself after 600 ms with the last status it had. Other requests still wait.
- **Tray actions wait.** Pause and Quit are delayed until the handler finishes.

A normal dictation also blocks the loop while it transcribes. That part is deliberate: the hook
ignores Right Alt while the daemon is busy (`set_busy`).

**Ways to fix it:**

- **A. Busy flag and refusals** (S, `main.rs` and one Settings timeout):
  - set the hotkey busy flag during slow requests from Settings;
  - refuse microphone and Replay requests while recording.

  This stops the lost presses. Settings would still show vaak as offline, and the tray would still
  wait.
- **B. Run slow requests as tasks** (300–500 lines in `main.rs`, `sidecar.rs` and possibly
  `ipc_server.rs`):
  - config, dictionary and modes become shared snapshots;
  - `SidecarManager` splits into a cloneable HTTP handle and a part that owns the processes.

  New hazards:
  - idle unload, RestartSpeech or ReloadConfig can stop a model during a request;
  - Replay's clipboard copy can be undone by a dictation restoring the clipboard;
  - pills can overwrite each other;
  - whether whisper-server serves two requests at once is not recorded anywhere in the repo.
- **C. A model-lifecycle owner and a background dictation pipeline** (600–900 lines, mostly
  moved code). This also makes OI-04 possible.

**Risk:** today the loop is the only code that changes recording state, sidecars, history, config
and the pill, and that is what keeps them consistent. Options B and C bring in real concurrency
across model processes, the shared mic buffer, clipboard save/restore and HUD state, none of which
has tests. `SidecarManager` is a concrete type, so tests would first need a port trait and fakes.

**Value:**
- **Users:** dictations are no longer lost after a Settings action; Settings stops showing vaak as
  offline during long work; Pause and Quit respond at once.
- **Maintainers:** splitting the handlers out of `run_daemon` makes them readable and testable.

**Related:** OI-02 and OI-03 are cheap, independent parts of option A. OI-04 depends on option C.

### OI-02 A voice sample can overwrite a dictation in progress

**Status:** Done (PR #19) · **Risk:** Low · **Work:** XS

RecordSample and TestDictionary call `audio.start_recording` without checking `is_recording`
(`crates/vaak-cli/src/main.rs:896`, `:980`). Hotkey dictation uses the same capture buffer, so a
voice sample or dictionary test that starts while someone is dictating replaces that dictation's
audio.

**Fix:** refuse both requests while `is_recording` is true, and show a short message in Settings.

**Risk:** affects only the two Dictionary requests.

**Value:**
- **Users:** a dictation is never lost to a Settings action.
- **Maintainers:** removes a shared-buffer hazard that OI-01 would otherwise have to work around.

### OI-03 Settings gives Restart speech 3 s

**Status:** Done (PR #19) · **Risk:** Low · **Work:** XS

Settings' `restart_speech` (`apps/vaak-settings/src-tauri/src/main.rs:455`) uses the default 3 s
`ipc_call`, but the daemon waits up to 45 s for the speech engine to start. Settings reports a
failure even when the restart works.

**Fix:** use `ipc_call_with_timeout` with a limit above 45 s, as `replay_dictation` does.

**Risk:** Settings only.

**Value:**
- **Users:** Restart speech reports what actually happened.

### OI-04 Esc cannot cancel a dictation being processed

**Status:** Open · **Risk:** High · **Work:** M–L

Once recording stops, the daemon sets the hook's busy flag. The hook checks that flag before it
checks Esc (`crates/vaak-win32/src/hotkey.rs:301` comes before `:315`), so nothing can stop a
transcription or LLM step once it has started. With cold models that can take over a minute.

**Fix:** let Esc through while busy, and make transcription, the LLM call and the paste
cancellable, with an abort point before the paste. This needs the dictation pipeline to run as a
task the loop can cancel (OI-01, option C).

**Risk:**
- a cancel between the clipboard write and its restore must still restore the clipboard;
- a cancel must not leave a sidecar request half-read.

**Value:**
- **Users:** a dictation that is wrong or slow can be dropped before it pastes.
- **Maintainers:** the pipeline gets one clear start, finish and cancel.

**Related:** OI-01.

### OI-05 Tray Replay fails when the models are unloaded

**Status:** Done (PR #19) · **Risk:** Low · **Work:** XS

The tray's "Replay Last Dictation (Copy)" (around `crates/vaak-cli/src/main.rs:530`) transcribes
without calling `ensure_started`. Settings' Play does call it. After an idle unload, the tray
action fails.

**Fix:** start the speech engine first, as the IPC Replay handler does.

**Risk:** the tray action can now take as long as Settings' Play, so it blocks the loop for the
same time (OI-01).

**Done in PR #19:** the tray action also uses the configured cloud STT provider; before, it always
called the local engine.

**Value:**
- **Users:** the tray action works at any time.

---

## Hotkeys

### OI-06 Configurable hotkeys

**Status:** Open · **Risk:** Medium–High · **Work:** L (about 600 lines)

The keys are fixed in `crates/vaak-win32/src/hotkey.rs`:

- hold Right Alt to dictate;
- double-tap it for hands-free;
- hold either Shift as Right Alt goes down for structured mode;
- Esc cancels.

`hotkeys.primary`, `structured_modifier` and `cancel_key` exist in `crates/vaak-core/src/config.rs`
(`:77-82`), but nothing reads them. Settings → Input shows the keys read-only.

**What it needs:**

- **Config (about 100 lines and tests):**
  - a key type with lenient parsing, so an unknown key logs a warning and falls back to the
    default. Today one bad value makes `VaakConfig::load` reject the whole file.
  - both spellings accepted: `RightAlt` from the defaults, and DOM codes like `AltRight` that the
    old Settings recorder wrote.
  - conflict rules between the three bindings.
- **Allowed keys:** Right Alt, Right Ctrl, F13–F24, Scroll Lock, Pause and the Menu key. Letters,
  digits, Win and Left Alt are refused.
- **Hook and state machine (about 150 lines):**
  - the bindings live in atomics that both threads read;
  - the per-press swallow latch (`RALT_PRESS`) is keyed by the key actually pressed, so a key held
    across a rebind still gets a balanced key-up;
  - a "bindings changed" latch, like `PAUSE_PENDING`;
  - the stuck-key self-heal polls the bound key.
- **Swallowing rules:**
  - a non-modifier key must be swallowed, or it types;
  - an Alt key must be swallowed, or menus and keytips fire;
  - a cancel key other than Esc is swallowed only while recording.
- **AltGr:** some layouts send a synthetic Left Ctrl with Right Alt (scan code `0x21D`). That needs
  testing on such a layout.
- **Live reload:** one line next to `set_double_tap_ms` (`crates/vaak-cli/src/main.rs:661`).
- **Settings (about 150 lines):**
  - bring back the in-place recorder from commit `e9942df^`;
  - extend `vk_to_captured` to the allowed keys;
  - fix the CaptureGuard reset (OI-09);
  - update `apps/vaak-settings/DESIGN.md` §6.
- **Docs:**
  - `docs/HELP.md`;
  - `docs/TECHNICAL_ARCHITECTURE.md` §4.1;
  - `docs/HANDOFF.md`;
  - the comments in `defaults/config.toml`.

**Risk:**

- modifiers stuck or unbalanced across a rebind or a pause;
- swallowing a key other apps need, such as F-keys in games or IDEs;
- elevated windows, which the hook cannot see unless vaak is elevated too;
- a bad config disabling dictation, which is why the parsing must be lenient.

**Value:**

- **Users:**
  - people on AltGr layouts can keep AltGr while vaak is active;
  - laptops without a Right Alt get a usable key;
  - one-handed and foot-pedal setups can use F13–F24.
- **Maintainers:** the work goes with OI-07, which makes the hook testable.

**Related:** OI-07, OI-08, OI-09.

### OI-07 Hotkey state machine has no tests

**Status:** Open · **Risk:** Medium · **Work:** L (about 150 lines moved, about 200 lines of tests; `hotkey.rs` and a new `vaak-core` module)

The hook's state machine (hold, double-tap, structured, cancel, busy, pause, stuck-key self-heal)
lives inside a thread loop in `hotkey.rs` and has no unit tests. Its behavior was only ever
checked by hand on Windows.

**Fix:**

- move the logic into a pure function, `step(state, input, now, busy, paused, bindings) -> Option<HotkeyEvent>`,
  where the input is a key, a timeout or a pause;
- add a pure function for the hook's swallow-or-pass decision;
- put both in `vaak-core`, so CI tests them on Windows and Linux.

**Risk:**
- the extraction must keep today's behavior exactly, and checking that needs Windows by hand;
- the threading and channels stay as they are.

**Value:**
- **Maintainers:** pause, busy, double-tap and cancel become regression tests. This is a
  prerequisite for doing OI-06 safely, and covers OI-08.
- **Users:** fewer hotkey regressions.

### OI-08 Esc during a hold leaves stale press state

**Status:** Done (PR #19) · **Risk:** Low · **Work:** XS

When Esc is pressed during a Right Alt hold (`hotkey.rs:315-320`), the hook clears `right_alt_down`
but leaves `press_started` and `last_quick_tap` set. If another Right Alt key-down arrives while the
key is still held, it starts a new recording, and the release then pastes it.

On standard keyboards the key's auto-repeat stops once Esc is pressed, so this may be rare. Some
keyboard drivers and remapping tools may behave differently.

Even on the clean path, a stale `press_started` makes the next pause send an extra Cancel. That
Cancel is harmless.

**Fix (about 3 lines):** in the Esc branch, keep `right_alt_down`, since it tracks the physical
key, as the pause path does. Clear `press_started` and `last_quick_tap`.

**Risk:** the hook only. Hands-free is unchanged.

**Value:**
- **Users:** a cancelled dictation cannot come back by itself.

**Related:** OI-07 would let a test cover this.

### OI-09 Leftover key-capture plumbing

**Status:** Open · **Risk:** Low · **Work:** M (about 140 lines across 6 files)

The Settings hotkey recorder was removed, but the code that streamed keys to it remains:

- `CapturedKey`, in `crates/vaak-core/src/ports.rs:52-57`;
- `SubscribeKeys` / `IpcMessage::Key`, in `crates/vaak-core/src/ipc.rs`;
- `capture_mode`, `vk_to_captured`, `set_capture_mode` and `subscribe_keys`, in
  `crates/vaak-win32/src/hotkey.rs`;
- `CaptureGuard`, in `crates/vaak-win32/src/ipc_server.rs`;
- the wiring in `crates/vaak-cli/src/main.rs` (`:462-468`, `:1055`);
- `start_key_stream` / `stop_key_stream`, in `apps/vaak-settings/src-tauri/src/main.rs`.

**Cost of keeping it:**

- Any program running as the same user can send `SubscribeKeys` over the pipe. That turns off
  dictation and the hook watchdog, and streams letter, digit and F-key events to that program.
  This is low severity, because a same-user program can install its own hook anyway.
- `CaptureGuard` only resets when a write fails, so the first key pressed after Settings
  disconnects is swallowed.

**Fix:** remove it, or keep it for OI-06 and fix the CaptureGuard reset. If it is removed, git keeps
it at `e9942df^`.

**Risk:** removal is checked by the compiler. Settings and the daemon ship together.

**Value:**
- **Maintainers:** about 140 fewer lines, and one less way into the pipe.
- **Users:** no stray swallowed key.

**Related:** OI-06.

---

## WSL and terminals

### OI-10 tmux and plain-terminal panes report the wrong program

**Status:** Open · **Risk:** Low · **Work:** S–M (40–60 lines and about 40 lines of tests, in `crates/vaak-bridge/src/main.rs`)

The WSL bridge (`crates/vaak-bridge/src/main.rs`) names the program in the focused pane, and that
name picks the mode: Agent for `claude`, `codex` and `agy`; Shell for `zsh`, `bash` and `fish`.
herdr panes are named correctly. The tmux path and the plain-terminal path are not. These defects
were found by reading the code and `/proc`; there was no tmux session to observe.

- **It stops too deep.** `find_leaf_process` (`:432`) follows the last child to the deepest
  process. For a `claude` pane it walks past claude into its helper processes, so Agent mode never
  matches. The plain-terminal path (`:365`) does the same.
- **Login shells don't match.** tmux starts shells as login shells, so the name read is `-zsh`.
  `read_proc_command` (`:475`) doesn't strip the dash, and `-zsh` doesn't match Shell mode.
  `normalize_command_name` (`:154`) already does this, but only for herdr.
- **It may read the wrong pane.** The bridge runs without `$TMUX`, so `tmux display-message -p`
  describes tmux's most recent session. With several sessions or clients open, that may not be the
  pane in front.

**Fix:**
- read the pane's foreground process group: field 8 of `/proc/<pane_pid>/stat`, parsed after the
  last `)`;
- name it with `normalize_command_name`, and do the same for the plain-terminal path;
- the parsers are pure, so Linux CI can test them;
- choosing the right pane (via `list-clients` and `client_activity`) is optional and larger.

To confirm, in a tmux pane running `claude`, send `{"id":1,"method":"get_context"}` to
`vaak-bridge --stdio` and check the leaf it reports.

**Risk:**
- herdr is untouched if the change stays inside the tmux and plain-terminal branches;
- no protocol change, so an old bridge and a new daemon work together, and the reverse;
- one extra `/proc` read per dictation.

**Value:**
- **Developers:** in tmux and plain WSL terminals, coding agents get Agent mode and shell prompts
  get Shell mode.
- **Maintainers:** one way of finding the foreground program, shared by herdr, tmux and plain
  terminals, with tests.

### OI-11 tmux inside herdr gets no mode

**Status:** Open · **Risk:** Medium · **Work:** S–M

The bridge checks herdr first (`crates/vaak-bridge/src/main.rs:79-84`). A tmux session running
inside a herdr pane is reported as leaf `tmux`, which matches no mode.

**Fix:** when herdr's foreground program is `tmux`, ask tmux for its pane.

**Risk:** marking the context as tmux also changes how text is pasted:
- `can_bridge_inject` in `crates/vaak-bridge-proto/src/lib.rs` decides whether the bridge pastes;
- the tmux paste-buffer route would be used.

This must be a deliberate change, tested in both layouts.

**Value:**
- **Developers:** a tmux session inside herdr gets the right modes.

**Related:** OI-10.

---

## Settings controls that do nothing

Settings writes each of these to `config.toml`, but the daemon never reads them, so the control
has no effect.

### OI-12 The microphone picker does nothing

**Status:** Open · **Risk:** Medium · **Work:** S (40–80 lines, mostly `crates/vaak-win32/src/audio.rs`)

Capture always opens the Windows default input (`open_default_stream`, which uses
`default_input_device`). `audio.device` is only echoed back in the status reply
(`crates/vaak-cli/src/main.rs:644`).

`using_instead` is always `None` (`main.rs:650`). So the Input page's line "vaak is using X until
it's back" (`apps/vaak-settings/src/pages/Input.tsx:58`) can't be filled in correctly.
`docs/HELP.md` says "Select microphone" (Settings Pages at a Glance, Input).

**Fix:** open the named device, fall back to the default when it is missing, and report the
fallback in `using_instead`.

**Risk:** touches the capture path and its self-healing reopen loop.

**Value:**
- **Users:** people with a headset or a USB microphone can choose it.

### OI-13 "Open the microphone only while dictating" does nothing

**Status:** Open · **Risk:** Medium · **Work:** S (60–100 lines) to build it, or XS to hide the switch

`audio.lazy_open` is never read in `crates/`. Capture keeps the stream open all the time
(`crates/vaak-win32/src/audio.rs`). But the switch says the Windows microphone light stays off in
between (`apps/vaak-settings/src/pages/Input.tsx:72-73`). That is a privacy claim the code doesn't
keep.

**Fix:** open and close the stream around each recording, or hide the switch until that exists.

**Risk:**
- opening per recording adds start latency, which may clip the first word;
- it interacts with the stall detector.

**Value:**
- **Users:** a privacy setting that does what it says.

### OI-14 The Sounds switch does nothing

**Status:** Done (PR #14) · **Risk:** Low · **Work:** S (30–50 lines in `vaak-win32` and `main.rs`)

Implemented synthesized non-blocking audio cues in `crates/vaak-win32/src/sound.rs` (`play(SoundCue)`) wired to `general.sounds` in `vaak-cli` and previewed from Settings → Input.

### OI-15 The pill's screen choice does nothing

**Status:** Open · **Risk:** Low–Medium · **Work:** S (40–80 lines)

`hud.screen` is never read. The Rune pill uses only `edge` and `margin`
(`crates/vaak-hud-rune/src/lib.rs:244-249`, `:385-395`). Settings offers the choice
(`apps/vaak-settings/src/pages/Appearance.tsx:47-49`), and the Settings README lists multi-monitor
placement as not yet built.

**Fix:** place the overlay on the chosen monitor. Its size depends on whether Rune can target a
monitor.

**Risk:** HUD only.

**Value:**
- **Users:** people with more than one screen can put the pill where they look.

### OI-16 A language change waits for a speech restart

**Status:** Done (PR #11/#12) · **Risk:** Low · **Work:** XS

`ReloadConfig` now tracks `new_cfg.stt.language != cfg.stt.language` inside `speech_changed` and restarts the local speech sidecar immediately on reload (and ONNX/cloud STT send the language per request).

### OI-17 The Models page always says Ready

**Status:** Done (PR #12/#13) · **Risk:** Low · **Work:** S (30–50 lines)

Settings now checks actual on-disk model presence (`is_local_stt_model_ready` / `cleanup_model_present`) and supports streaming one-click download and deletion for local Speech-to-Text and Clean-up models.

**Value:**
- **Users:** the page tells the truth about what is installed.
- **Maintainers:** fewer support reports about LLM features failing with no visible reason.

---

## Paste and selection

### OI-18 A window switch just after Ctrl+C reads as "nothing selected"

**Status:** Open · **Risk:** Low · **Work:** XS

`capture_selection_text` (`crates/vaak-win32/src/clipboard.rs`) checks the foreground window before
it sends Ctrl+C, then polls the clipboard for about 250 ms. A switch inside that window returns
`NothingSelected`, not `WindowChanged`. The command words are then pasted as dictation, and the
paste guard copies them to the clipboard.

**Fix:** check `foreground_unchanged` again when the poll ends without a change.

**Risk:** low.

**Value:**
- **Users:** the "Window changed — nothing edited" message also covers this rare timing.

---

## Small and maintenance

### OI-19 The `[VAD]` range note repeats on every recording

**Status:** Open · **Risk:** Low · **Work:** XS

`sample_end_silence_ms` (`crates/vaak-cli/src/main.rs:280-286`) prints its "outside 250–3000"
note each time a voice sample or test sentence starts. A config with an extreme value fills the
log with repeats.

**Fix:** print it once per config load.

**Risk:** log output only.

**Value:**
- **Maintainers:** a cleaner `daemon.log`.

### OI-20 The GDI fallback pill ignores the pill settings

**Status:** Open · **Risk:** Low · **Work:** S, or XS to remove

With `hud.backend = "gdi"`, `Win32PillHud` (`crates/vaak-win32/src/hud.rs`) always centres on the
primary screen and ignores `position`, `show_app` and `show_mode`. It is started without a tray
(`crates/vaak-cli/src/main.rs:1855-1858`).

**Fix:** either honor the `[hud]` settings and add a tray, or remove the GDI backend if it is no
longer supported.

**Risk:** only affects installs that set `hud.backend = "gdi"`. Removing the backend leaves no
fallback if the Rune pill fails to start on some machine.

**Value:**
- **Maintainers:** one pill implementation to maintain, or two that behave the same.
- **Users** of the fallback: the same settings and tray as everyone else.

### OI-21 Design docs describe the old trigger rule

**Status:** Closed · **Risk:** Low · **Work:** XS

Both files below were removed from the repository in the public-release clean-up (`f20378e`), so
there is nothing left to annotate. Kept for the record.

The following described the word-boundary trigger rule that was replaced by
whole-word, punctuation-tolerant matching:

- `docs/superpowers/specs/2026-12-05-contextual-plugins-design.md:123`;
- `docs/superpowers/plans/2026-12-05-contextual-plugins-plan.md:25`.

**Fix:** add a one-line note pointing to `docs/TECHNICAL_ARCHITECTURE.md`. These are historical
documents, so a note is enough.

**Risk:** none to the product; docs only.

**Value:**
- **Maintainers:** no conflicting description of how triggers match.

### OI-22 Settings gives voice samples 20 s

**Status:** Done (PR #19) · **Risk:** Low · **Work:** XS

Settings waits 20 s for RecordSample and TestDictionary (`apps/vaak-settings/src-tauri/src/main.rs:467`,
`:487`). With cold models the daemon can take about 65 s: up to 6 s of recording, 30 s for the
speech engine to start, and 30 s of transcription. Settings then reports a failure, while the daemon
finishes the request later (OI-01).

**Fix:** raise the timeout above the daemon's worst case, or have the daemon start the speech engine
before it opens the mic, so the wait happens before the user speaks.

**Risk:** Settings only. A longer wait keeps the Dictionary page's spinner up for longer.

**Value:**
- **Users:** voice samples taken right after an idle unload work on the first try.

**Related:** OI-01, OI-03.

---

## Plugins

### OI-23 A misheard command word only works on its own

**Status:** Partly done (PR #19) · **Risk:** Low · **Work:** XS

Trigger matching accepts a short list of Whisper mishearings for a command's first word, such as
*made* for *make* (`FIRST_WORD_ALIASES` in `crates/vaak-core/src/plugins.rs`). It does so only when
the utterance is the whole trigger. "Made this concise." edits the selection, but "Made this
concise, keep the numbers" is pasted as text. That also means an action that needs a payload can
never match through an alias.

The rule is deliberate. It keeps ordinary sentences that start with *made* or *fixed* from becoming
commands.

**Fix:** allow a payload after an alias for actions that take one, and keep the whole-utterance rule
for the rest. Add tests for the false positives it must still reject.

**Done in PR #19:** an alias may be followed by a payload when the action has
`require_payload = true` (`match_pass`).

**Still open:** "Made this concise, keep the numbers" is still pasted as text, because
`make_concise` does not require a payload and "Made this concise for the client." must stay
dictation. No default pack has a payload-requiring trigger that starts with an aliased word, so
the change only reaches user packs. Closing the rest needs a rule that tells an instruction from
an ordinary sentence.

**Risk:** a looser rule turns more ordinary sentences into edit commands. The existing tests
(`mishearing_aliases_never_turn_ordinary_sentences_into_commands`) are the guard.

**Value:**
- **Users:** a misheard command with extra instructions still works.
