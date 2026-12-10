// The one seam between the settings window and vaak. Pages read and write only through `Bridge`.
// Today it is backed by `mock.ts` (browser mock-up, one mock per scenario). In the shipped app the same interface is
// implemented over Tauri commands that talk to the vaak process (config files + a named pipe for live state).

export type BuiltinModeId = "prose" | "raw" | "agent-light" | "agent-structured" | "shell-translate";
export type ModeId = BuiltinModeId | (string & {});

export const BUILTIN_MODE_IDS: BuiltinModeId[] = ["prose", "raw", "agent-light", "agent-structured", "shell-translate"];

export const MODE_LABEL: Record<string, string> = {
  prose: "Prose",
  raw: "Raw",
  "agent-light": "Agent",
  "agent-structured": "Structured",
  "shell-translate": "Shell",
};

export function modeLabel(id: ModeId, modes?: Mode[]): string {
  const custom = modes?.find((m) => m.id === id)?.label;
  if (custom) return custom;
  return MODE_LABEL[id] ?? id.replace(/[-_]+/g, " ").replace(/\b\w/g, (c) => c.toUpperCase());
}

export type SpeechModel = {
  model: string;
  sizeMb: number;
  /** Where it runs. "CPU" when no NVIDIA graphics card was found. */
  device: "GPU" | "CPU";
  /** "loading": vaak is putting the models into memory (starting up, or waking after sleeping). */
  state: "ready" | "sleeping" | "loading" | "missing" | "downloading" | "stopped";
  download?: { doneMb: number; mbPerS: number };
  typicalMs?: [number, number]; // measured on this PC; absent until there is something to measure
};

export type Status = {
  /** Is the vaak process running? The settings app is separate and works without it (changes apply on start). */
  running: boolean;
  speech: SpeechModel;
  cleanup: { provider: "none" | "local" | "groq"; model?: string };
  cloud: boolean;
  wsl: "connected" | "not-set-up";
  /** null: no NVIDIA graphics card. */
  gpu: { name: string; totalMb: number; parts: { label: string; mb: number }[] } | null;
  mic: { chosen: string; connected: boolean; usingInstead?: string };
  /** This PC's memory (RAM): in use by every program, the part vaak and its model servers use, and installed.
   *  null: an older vaak, or a system that doesn't say. */
  memory: { inUseMb: number; vaakMb: number; totalMb: number } | null;
};

/** Whisper's English-only models end in ".en" (small.en, ggml-small.en-q5_1.bin). */
export const englishOnly = (modelId: string) => /\.en([.-]|$)/.test(modelId);

/** A key as the keyboard hook reports it: side matters (Right Alt is not Left Alt). */
export type Key = { code: string; label: string };

export type Binding = { keys: Key[]; gesture: "hold" | "double-tap" | "press" };

export type InputSettings = {
  dictate: Binding;
  handsFree: Binding;
  structured: Binding;
  cancel: Binding;
  doubleTapMs: number;
  device: string;
  lazyOpen: boolean;
  sounds: boolean;
  dictateAndSend: boolean;
};

/** The four bindings: shown, never saved. */
export type HotkeyName = "dictate" | "handsFree" | "structured" | "cancel";

const RIGHT_ALT: Key = { code: "AltRight", label: "Right Alt" };
/**
 * The keys vaak listens for. They are fixed in vaak's keyboard hook (`crates/vaak-win32/src/hotkey.rs`): Right Alt
 * dictates, either Shift held as Right Alt goes down makes it structured, Esc cancels while listening. vaak reads only
 * `double_tap_ms` from config.toml, so the bridge reports these and never the config's hotkey keys.
 */
export const HOTKEYS: Pick<InputSettings, HotkeyName> = {
  dictate: { keys: [RIGHT_ALT], gesture: "hold" },
  handsFree: { keys: [RIGHT_ALT], gesture: "double-tap" },
  structured: { keys: [RIGHT_ALT, { code: "Shift", label: "Shift" }], gesture: "hold" },
  cancel: { keys: [{ code: "Escape", label: "Esc" }], gesture: "press" },
};

export type Device = { id: string; name: string; detail?: string; connected?: boolean };

export type Outcome = "pasted" | "clipboard" | "failed";

export type Dictation = {
  id: string;
  at: string; // ISO time
  app: string; // what the user would call the target
  detail?: string; // e.g. nvim, claude
  kind: "terminal" | "editor" | "browser" | "chat";
  mode: ModeId;
  text: string;
  words: number;
  outcome: Outcome;
  note?: string; // why it fell back or failed
  audioMs?: number; // present only while the audio is still kept (the last 5)
  totalMs: number;
};

/* ── Modes (modes/*.toml + [general] default_mode) ─────────────────────────────────────────────── */
export type Mode = {
  id: ModeId;
  /** Short display name (e.g. "Prose", or user-chosen name for custom modes). */
  label?: string;
  /** True for user-created modes (can be deleted). */
  custom?: boolean;
  /** What it does, in one line. */
  summary: string;
  /** Which clean-up model it uses: none (Raw), the local model, the stronger one, or your Groq key. */
  tier: "none" | "default" | "strong" | "byok";
  /** Shell: vaak never presses Enter for you. Fixed; not a setting. */
  neverEnter: boolean;
  /** The clean-up instructions sent with each dictation (empty for Raw). */
  instructions: string;
  /** true when the instructions differ from vaak's own. */
  edited: boolean;
  /** vaak's own instructions, to go back to. */
  original: string;
};
/** A Windows app (by its .exe) or a tmux pane (by the command running in it, read through WSL) → a mode. */
export type ModeRule = { kind: "app" | "pane"; match: string; name: string; mode: ModeId };
export type ModesSettings = { defaultMode: ModeId; rules: ModeRule[]; modes: Mode[] };

/* ── Dictionary (dictionary.toml) ──────────────────────────────────────────────────────────────── */
export type DictionarySettings = {
  /** [whisper_prime] terms: names Whisper should expect. */
  terms: string[];
  /** [phonetic_map]: what Whisper wrote → what you meant. Applied after speech to text, before clean-up. */
  corrections: { heard: string; written: string }[];
};

/* ── Models ([stt], [llm], [general] idle_unload_minutes) ──────────────────────────────────────── */
export type ModelFile = {
  id: string;
  name: string;
  file: string;
  sizeMb: number;
  state: "ready" | "missing" | "downloading";
  /** One plain line: what it's good for. */
  note: string;
};
export type ModelSettings = {
  speech: { chosen: string; options: ModelFile[]; language: string };
  cleanup: {
    provider: "none" | "local" | "groq";
    /** The clean-up model on this PC; state "missing" when its file isn't there (Home's "This PC" can't be picked). */
    local: ModelFile;
    skipUnderWords: number;
    /** When false (default), normal dictation stays pure Whisper + Tier-0; AI model runs only on demand. */
    applyToDictation: boolean;
  };
  /** Free the graphics memory after this many idle minutes (0 = never). */
  idleUnloadMin: number;
};

/* ── Privacy & cloud ([byok.groq], [general] history limits, clipboard) ────────────────────────── */
export type PrivacySettings = {
  /** Where speech to text runs. "groq" needs a saved key. */
  speech: "local" | "groq";
  groq: { keySaved: boolean; keyEnd?: string; checked?: "ok" | "rejected" };
  keepText: number;
  keepAudio: number;
};

/* ── Appearance (the pill) ─────────────────────────────────────────────────────────────────────── */
export type PillSettings = {
  position: "bottom" | "top";
  screen: "typing" | "main";
  showApp: boolean;
  showMode: boolean;
};

/* ── Diagnostics (vaak doctor, plus live checks only the running app can do) ───────────────────── */
export type Check = {
  id: "gpu" | "config" | "sidecars" | "models" | "speech" | "mic" | "hotkey" | "paste" | "wsl" | "dictionary" | "modes";
  label: string;
  state: "pass" | "warn" | "fail" | "skip";
  detail: string;
  /** Lines from a log, shown on request. */
  log?: string[];
};
export type PluginActionInfo = {
  id: string;
  label: string;
  triggers: string[];
  safety: "read_only" | "mutating";
  requirePayload: boolean;
  autoSubmit: boolean;
};

export type PluginInfo = {
  id: string;
  label: string;
  enabled: boolean;
  processes: string[];
  windowTitles: string[];
  actions: PluginActionInfo[];
};

export type About = { version: string; build: string; configDir: string; logDir: string };

export interface Bridge {
  status(): Promise<Status>;
  input(): Promise<InputSettings>;
  /** Saves immediately; vaak picks the change up without a restart (or when it next starts). Hotkeys are read-only. */
  setInput<K extends Exclude<keyof InputSettings, HotkeyName>>(key: K, value: InputSettings[K]): Promise<void>;
  devices(): Promise<Device[]>;
  history(): Promise<Dictation[]>;
  /** How many dictations and audio clips vaak keeps. text = 0 means history is off. */
  keepLimits(): Promise<{ text: number; audio: number }>;
  /** Live microphone level, 0–1, about 30 times a second, while subscribed. Nothing while vaak isn't running. */
  onLevel(cb: (level: number) => void): () => void;
  replay(id: string): Promise<void>;
  pasteAgain(id: string): Promise<void>;
  startVaak(): Promise<void>;
  stopVaak(): Promise<void>;
  downloadModel(): Promise<void>;
  restartSpeech(): Promise<void>;

  modes(): Promise<ModesSettings>;
  setModes(v: ModesSettings): Promise<void>;
  plugins(): Promise<PluginInfo[]>;
  setPluginEnabled(id: string, enabled: boolean): Promise<void>;
  /** Windows apps open right now, to pick from when adding a rule. */
  runningApps(): Promise<{ exe: string; name: string }[]>;
  dictionary(): Promise<DictionarySettings>;
  setDictionary(v: DictionarySettings): Promise<void>;
  /** Records a short voice sample and transcribes it unprimed so Dictionary can auto-map mishearings. */
  recordPronunciationSample(word: string): Promise<{ heard: string }>;
  /** Records a short test sentence and returns Whisper's raw text + the Dictionary-corrected output. */
  testDictionarySentence(): Promise<{ raw: string; corrected: string }>;
  /** The sentence Whisper is given before each dictation, built from the terms (vaak's build_whisper_prompt). */
  whisperPrompt(terms: string[]): string;
  models(): Promise<ModelSettings>;
  setModels(v: ModelSettings): Promise<void>;
  privacy(): Promise<PrivacySettings>;
  setPrivacy(v: PrivacySettings): Promise<void>;
  /** Stores the key in Windows Credential Manager (never in config.toml) and tries it once against Groq. */
  saveGroqKey(key: string): Promise<"ok" | "rejected">;
  forgetGroqKey(): Promise<void>;
  pill(): Promise<PillSettings>;
  setPill(v: PillSettings): Promise<void>;
  checks(): Promise<Check[]>;
  about(): Promise<About>;
  clearHistory(): Promise<void>;
  /** Deletes one dictation and its audio. */
  deleteDictation(id: string): Promise<void>;
  resetSettings(): Promise<void>;
  /** Called after any setting changes, so every view that shows it reloads (Home, the sidebar). */
  onChange(cb: () => void): () => void;
}
