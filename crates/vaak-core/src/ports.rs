use anyhow::Result;
use crossbeam_channel::Sender;
use serde::{Deserialize, Serialize};
use vaak_bridge_proto::WslContext;

/// Broad classification of the currently focused desktop window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TargetKind {
    WindowsNative,
    TerminalWsl,
    Unknown,
}

/// Resolved target context gathered on PTT key-down (< 10 ms).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TargetContext {
    pub kind: TargetKind,
    pub process_name: String,
    pub window_title: String,
    pub wsl: Option<WslContext>,
    /// True when the OS accessibility focus is inside an editable text control (e.g. comment box).
    #[serde(default)]
    pub focus_editable: bool,
    /// Native foreground window handle (HWND on Windows) captured at key-down to prevent cross-window injection.
    #[serde(default)]
    pub hwnd: isize,
    /// Native foreground window process ID (0 when unknown), used on Linux to scope terminal/mux discovery.
    #[serde(default)]
    pub pid: u32,
}

impl Default for TargetContext {
    fn default() -> Self {
        Self {
            kind: TargetKind::Unknown,
            process_name: String::new(),
            window_title: String::new(),
            wsl: None,
            focus_editable: false,
            hwnd: 0,
            pid: 0,
        }
    }
}

/// What the user asked for with the keys held when Right Alt went down.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RecordIntent {
    /// Right Alt alone: dictation (which may still match a safe voice command).
    #[default]
    Dictate,
    /// Shift + Right Alt: the Structured Prompt mode.
    Structured,
    /// Ctrl + Right Alt: a voice command. The words are never pasted as dictation; a matched
    /// action may still type its own payload.
    Command,
}

impl RecordIntent {
    /// Ctrl wins over Shift, so Ctrl + Shift + Right Alt is still a command.
    pub fn from_modifiers(ctrl: bool, shift: bool) -> Self {
        if ctrl {
            Self::Command
        } else if shift {
            Self::Structured
        } else {
            Self::Dictate
        }
    }
}

/// Semantic hotkey events emitted by the OS hotkey adapter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyEvent {
    StartRecording { intent: RecordIntent },
    StopRecording,
    Cancel,
}

/// Raw key event forwarded from the OS keyboard hook while the settings hotkey recorder is active.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CapturedKey {
    pub code: String,
    pub label: String,
    pub down: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InjectOutcome {
    Injected { method: String },
    BlockedByUipiFallbackClipboard,
    /// A different window was in front at paste time than when dictation started; the text
    /// was copied to the clipboard instead of being pasted into the wrong app.
    ForegroundChangedFallbackClipboard,
}

/// Visual state rendered by the non-focus-stealing floating pill.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum HudState {
    Hidden,
    WarmingGpu,
    Listening {
        target_badge: String,
        mode_badge: String,
        cloud_active: bool,
        rms: f32,
    },
    Processing {
        target_badge: String,
        mode_badge: String,
        cloud_active: bool,
    },
    Done {
        preview: String,
    },
    Warning {
        message: String,
    },
}

pub trait AudioCapture: Send + Sync {
    fn start_recording(&self, on_rms: Box<dyn Fn(f32) + Send>) -> Result<()>;
    /// Stops capture and returns 16 kHz mono f32 PCM samples.
    fn stop_recording(&self) -> Result<Vec<f32>>;
}

pub trait HotkeyProvider: Send + Sync {
    fn start(&self, tx: Sender<HotkeyEvent>) -> Result<()>;
}

pub trait ContextDetector: Send + Sync {
    fn detect(&self) -> Result<TargetContext>;
}

pub trait TextInjector: Send + Sync {
    fn inject(&self, text: &str, ctx: &TargetContext, auto_send: bool) -> Result<InjectOutcome>;
}

pub trait HudOverlay: Send + Sync {
    fn set_state(&self, state: HudState);

    /// Shows the "what can I say" list beside the pill, or removes it with `None`. It is
    /// separate from [`HudState`]: the list comes and goes while the pill keeps listening.
    ///
    /// Returns whether the list is now on screen. A pill that cannot draw it does nothing and
    /// says `false`, which is the default, so the caller never treats an unseen list as shown.
    fn set_command_panel(&self, _panel: Option<crate::command_list::CommandPanel>) -> bool {
        false
    }
}

/// Result of attempting to capture the currently selected text in the active window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SelectionCapture {
    /// Non-empty text was selected and copied.
    Text(String),
    /// No text was selected (or clipboard stayed unchanged).
    NothingSelected,
    /// Focus moved away from the dictation start window before capture completed.
    WindowChanged,
    /// There is text on the clipboard, but the capture cannot tell whether the app just
    /// copied it or it was already there. Not a selection, and not proof of none: the caller
    /// must neither edit with it nor fall back to typing over what may be selected.
    Unclear,
}

/// Outcome of executing a voice-action plugin plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActionOutcome {
    Executed { method: String },
    /// A different app was in front, so the action stopped and its text was copied for the
    /// user to paste by hand. Returned only when text really was copied; otherwise the
    /// outcome is `Failed(ActionFailure::WindowChanged)`.
    ForegroundChangedFallbackClipboard,
    /// The window refused the input (on Windows, one running as administrator) and the
    /// action's text was copied instead. Returned only when text really was copied; otherwise
    /// the outcome is `Failed(ActionFailure::Keys)`.
    BlockedByUipiFallbackClipboard,
    /// A step could not be carried out, so the action stopped there. Earlier steps may have
    /// run, and what they did stays done: text already pasted stays pasted, and anything an
    /// earlier paste step left on the clipboard stays there. Unlike the two fallbacks above,
    /// no copy of the payload is made for the user to paste by hand.
    Failed(ActionFailure),
}

/// Why an action stopped part-way (see [`ActionOutcome::Failed`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionFailure {
    /// The page could not be handed to the browser: the launcher did not start, or the
    /// action's URL was not a usable web address. A launcher that starts is all that can be
    /// known; whether the browser then opened the page is not.
    Launch,
    /// The keystrokes could not be sent, and no copy was made for the user. On Linux no key
    /// tool works in this session, and no copy is attempted, whatever text the command had.
    /// On Windows the window refused the keys, and the command had no text to copy or the
    /// copy failed.
    Keys,
    /// A different app came to the front before a step that sends input, and no copy was
    /// made for the user: the command had no text to copy, or the copy failed. The step and
    /// everything after it were not run.
    WindowChanged,
    /// A `focus_app` step found no open window of the app it names, or a `wait_for_window`
    /// step did not see its window come to the front in time. Nothing after it was run.
    AppNotFound,
    /// A `focus_app` or `restore_focus` step asked the system to bring a window to the
    /// front, and afterwards a different window was in front (Windows may refuse a
    /// background program; Wayland offers no way to ask). Nothing after it was run.
    FocusRefused,
    /// Ctrl or Shift was physically held when the next keystroke was due, and stayed held.
    /// Sending it would have produced a different shortcut (`k` as Ctrl+K).
    ModifierHeld,
}

/// One open top-level window, as an executor lists them for [`pick_window`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowCandidate {
    pub handle: isize,
    pub pid: u32,
    pub process_name: String,
    pub title: String,
}

/// The entries of a matcher list that say something. A blank entry asks nothing (every title
/// contains `""`), so it is ignored everywhere a list is read.
fn stated(entries: &[String]) -> impl Iterator<Item = &String> {
    entries.iter().filter(|e| !e.trim().is_empty())
}

/// True if `processes` and `window_title_contains` together name an app: at least one entry
/// that is not blank. A step that names nothing must never be taken to mean "whatever is on
/// top".
pub fn names_an_app(processes: &[String], window_title_contains: &[String]) -> bool {
    stated(processes).next().is_some() || stated(window_title_contains).next().is_some()
}

/// True if a window of `process_name` titled `title` is one a pack means by `processes` and
/// `window_title_contains`. A list with no stated entry asks nothing; process names ignore
/// case and `.exe`; a title needs to contain any one of the given pieces, ignoring case.
pub fn window_matches(
    processes: &[String],
    window_title_contains: &[String],
    process_name: &str,
    title: &str,
) -> bool {
    if stated(processes).next().is_some() {
        let actual = normalize_process_name(process_name);
        if !stated(processes).any(|p| normalize_process_name(p) == actual) {
            return false;
        }
    }
    if stated(window_title_contains).next().is_some() {
        let title = title.to_ascii_lowercase();
        if !stated(window_title_contains)
            .any(|needle| title.contains(&needle.trim().to_ascii_lowercase()))
        {
            return false;
        }
    }
    true
}

/// The window a `focus_app` step means: the first of `candidates` that matches. Executors
/// list windows front to back, so of several windows of one app (a chat window and a
/// meeting window) this is the one used most recently. A step that names nothing matches
/// nothing, so that it can never mean "whatever is on top".
pub fn pick_window<'a>(
    processes: &[String],
    window_title_contains: &[String],
    candidates: &'a [WindowCandidate],
) -> Option<&'a WindowCandidate> {
    if !names_an_app(processes, window_title_contains) {
        return None;
    }
    candidates.iter().find(|c| {
        window_matches(processes, window_title_contains, &c.process_name, &c.title)
    })
}

/// The longest a `wait_for_window` step waits, whatever the pack asks for.
pub const WAIT_FOR_WINDOW_MAX_MS: u64 = 5000;

/// True if the window now in front belongs to the app a command was aimed at: it is the
/// window the command started in, or another window of the same process. Executors ask this
/// before each step of a command that sends input.
///
/// The app, not the window, because a command's own keys often open a window: `Ctrl+G` in
/// Word or Notepad opens a Go To dialog, `Ctrl+N` a new document. The cost is that a switch
/// between two windows of one app is not noticed; nor is a change of tab, pane or focused
/// control inside a window.
///
/// `target_pid` 0 means the app was not known, and then only the same window passes.
pub fn same_target_app(
    target_hwnd: isize,
    target_pid: u32,
    front_hwnd: isize,
    front_pid: u32,
) -> bool {
    front_hwnd == target_hwnd || (target_pid != 0 && front_pid == target_pid)
}

/// How long an executor waits, before each keystroke step, for the user to let go of Ctrl and
/// Shift. Short: the daemon has already waited for the command chord to be released, so this
/// only catches a modifier pressed again while a multi-step action is running.
pub const STEP_MODIFIER_WAIT_MS: u64 = 350;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyChord {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
    pub key: KeyToken,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyToken {
    Enter,
    Tab,
    Escape,
    Space,
    Backspace,
    Delete,
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    MediaPlayPause,
    MediaNext,
    MediaPrev,
    VolumeMute,
    Char(char),
}

/// Parses a declarative key chord like `"/"`, `"Ctrl+A"`, `"Ctrl+Shift+P"`, or `"Enter"`.
pub fn parse_chord(spec: &str) -> Option<KeyChord> {
    let mut ctrl = false;
    let mut alt = false;
    let mut shift = false;
    let mut win = false;
    let mut key: Option<KeyToken> = None;

    for raw in spec.split('+') {
        let tok = raw.trim();
        if tok.is_empty() {
            continue;
        }
        match tok.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => ctrl = true,
            "alt" => alt = true,
            "shift" => shift = true,
            "win" | "meta" | "super" => win = true,
            "enter" | "return" => key = Some(KeyToken::Enter),
            "tab" => key = Some(KeyToken::Tab),
            "esc" | "escape" => key = Some(KeyToken::Escape),
            "space" => key = Some(KeyToken::Space),
            "backspace" => key = Some(KeyToken::Backspace),
            "delete" | "del" => key = Some(KeyToken::Delete),
            "up" | "arrowup" => key = Some(KeyToken::Up),
            "down" | "arrowdown" => key = Some(KeyToken::Down),
            "left" | "arrowleft" => key = Some(KeyToken::Left),
            "right" | "arrowright" => key = Some(KeyToken::Right),
            "home" => key = Some(KeyToken::Home),
            "end" => key = Some(KeyToken::End),
            "mediaplaypause" | "playpause" => key = Some(KeyToken::MediaPlayPause),
            "medianext" | "nexttrack" => key = Some(KeyToken::MediaNext),
            "mediaprev" | "prevtrack" => key = Some(KeyToken::MediaPrev),
            "volumemute" | "mute" => key = Some(KeyToken::VolumeMute),
            _ => {
                let mut chars = tok.chars();
                if let (Some(c), None) = (chars.next(), chars.next()) {
                    key = Some(KeyToken::Char(c));
                } else {
                    return None;
                }
            }
        }
    }

    Some(KeyChord {
        ctrl,
        alt,
        shift,
        win,
        key: key?,
    })
}

/// Normalizes a process name for cross-platform matching (case-insensitive, stripping `.exe`).
pub fn normalize_process_name(name: &str) -> String {
    let lower = name.trim().to_ascii_lowercase();
    lower.strip_suffix(".exe").unwrap_or(&lower).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_target_app_is_the_same_window_or_another_window_of_its_process() {
        // The window the command started in.
        assert!(same_target_app(10, 700, 10, 700));
        // A dialog or second window of the same app.
        assert!(same_target_app(10, 700, 11, 700));
        // Another app.
        assert!(!same_target_app(10, 700, 20, 900));
        // The app was not known: only the same window passes, and two unknown
        // processes are not "the same".
        assert!(same_target_app(10, 0, 10, 0));
        assert!(!same_target_app(10, 0, 11, 0));
    }

    #[test]
    fn a_focus_step_picks_the_frontmost_window_that_matches() {
        let win = |handle: isize, process: &str, title: &str| WindowCandidate {
            handle,
            pid: handle as u32 * 10,
            process_name: process.into(),
            title: title.into(),
        };
        // Front to back.
        let open = [
            win(1, "Code.exe", "main.rs - vaak"),
            win(2, "ms-teams.exe", "Chat | Microsoft Teams"),
            win(3, "ms-teams.exe", "Weekly sync | Microsoft Teams"),
            win(4, "chrome.exe", "Inbox - Gmail"),
        ];
        let list = |items: &[&str]| items.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let pick = |p: &[&str], t: &[&str]| pick_window(&list(p), &list(t), &open).map(|w| w.handle);

        // By process: the frontmost of the app's windows. `.exe` and case do not matter.
        assert_eq!(pick(&["ms-teams.exe"], &[]), Some(2));
        assert_eq!(pick(&["MS-Teams"], &[]), Some(2));
        // Process and title together narrow it to one window.
        assert_eq!(pick(&["ms-teams.exe"], &["weekly sync"]), Some(3));
        // By title alone; any one of several pieces is enough.
        assert_eq!(pick(&[], &["nope", "gmail"]), Some(4));
        // Any one of several processes; the frontmost wins.
        assert_eq!(pick(&["chrome.exe", "Code.exe"], &[]), Some(1));
        // Not open.
        assert_eq!(pick(&["zoom.exe"], &[]), None);
        assert_eq!(pick(&["ms-teams.exe"], &["standup"]), None);
        // A step that names nothing never means "whatever is on top", and blank entries
        // name nothing: every title contains "".
        assert_eq!(pick(&[], &[]), None);
        assert_eq!(pick(&[], &[""]), None);
        assert_eq!(pick(&[" "], &["  "]), None);
        assert!(!names_an_app(&list(&[""]), &list(&[" "])));
        assert!(names_an_app(&list(&[""]), &list(&["gmail"])));
        // A blank entry beside a real one is ignored, not a wildcard.
        assert_eq!(pick(&["ms-teams.exe"], &["", "weekly sync"]), Some(3));
        assert_eq!(pick(&["", "chrome.exe"], &[""]), Some(4));
    }
}
