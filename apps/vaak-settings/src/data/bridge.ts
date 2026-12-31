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
  /** Where it runs. "CPU" when no NVIDIA graphics card was found; "Cloud" for cloud STT. */
  device: "GPU" | "CPU" | "Cloud" | "Local";
  /** "loading": vaak is putting the models into memory (starting up, or waking after sleeping). */
  state: "ready" | "sleeping" | "loading" | "missing" | "downloading" | "stopped";
  download?: { doneMb: number; mbPerS: number };
  typicalMs?: [number, number]; // measured on this PC; absent until there is something to measure
  provider?: string;
  providerLabel?: string;
  leavesPc?: boolean;
};

export type Status = {
  /** Is the vaak process running? The settings app is separate and works without it (changes apply on start). */
  running: boolean;
  speech: SpeechModel;
  cleanup: { provider: string; model?: string; providerLabel?: string; leavesPc?: boolean };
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
  command: Binding;
  cancel: Binding;
  doubleTapMs: number;
  device: string;
  lazyOpen: boolean;
  sounds: boolean;
  dictateAndSend: boolean;
};

/** The five bindings: shown, never saved. */
export type HotkeyName = "dictate" | "handsFree" | "structured" | "command" | "cancel";

const RIGHT_ALT: Key = { code: "AltRight", label: "Right Alt" };
/**
 * The keys vaak listens for. They are fixed in vaak's keyboard hook (`crates/vaak-win32/src/hotkey.rs`): Right Alt
 * dictates, either Shift held as Right Alt goes down makes it structured, either Ctrl held as Right Alt goes down makes
 * it a voice command (matched against the packs, never typed as dictation), Esc cancels while listening. vaak reads only
 * `double_tap_ms` from config.toml, so the bridge reports these and never the config's hotkey keys.
 */
export const HOTKEYS: Pick<InputSettings, HotkeyName> = {
  dictate: { keys: [RIGHT_ALT], gesture: "hold" },
  handsFree: { keys: [RIGHT_ALT], gesture: "double-tap" },
  structured: { keys: [RIGHT_ALT, { code: "Shift", label: "Shift" }], gesture: "hold" },
  command: { keys: [{ code: "Control", label: "Ctrl" }, RIGHT_ALT], gesture: "hold" },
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
export type LocalSttEngine = "whisper" | "parakeet" | "indic-conformer" | "sensevoice";

export type ModelDownloadProgress = {
  id: string;
  state: "downloading" | "ready" | "error";
  pct: number;
  doneMb: number;
  totalMb: number;
  stage?: string;
  error?: string;
};

export type ModelFile = {
  id: string;
  name: string;
  file: string;
  sizeMb: number;
  state: "ready" | "missing" | "downloading";
  /** Local STT runtime engine (defaults to whisper when omitted). */
  engine?: LocalSttEngine;
  /** True for built-in catalog models that can be downloaded with one click. */
  catalog?: boolean;
  /** One plain line: what it's good for. */
  note: string;
};
export const SPEECH_LANGUAGES: { value: string; label: string }[] = [
  { value: "en", label: "English" },
  { value: "hi", label: "Hindi (हिन्दी)" },
  { value: "gu", label: "Gujarati (ગુજરાતી)" },
  { value: "or", label: "Odia (ଓଡ଼ିଆ)" },
  { value: "ta", label: "Tamil (தமிழ்)" },
  { value: "te", label: "Telugu (తెలుగు)" },
  { value: "bn", label: "Bengali (বাংলা)" },
  { value: "mr", label: "Marathi (मराठी)" },
  { value: "kn", label: "Kannada (ಕನ್ನಡ)" },
  { value: "ml", label: "Malayalam (മലയാളം)" },
  { value: "pa", label: "Punjabi (ਪੰਜਾਬੀ)" },
  { value: "as", label: "Assamese (অসমীয়া)" },
  { value: "ur", label: "Urdu (اردو)" },
  { value: "ne", label: "Nepali (नेपाली)" },
  { value: "sa", label: "Sanskrit (संस्कृतम्)" },
  { value: "zh", label: "Chinese (中文)" },
  { value: "yue", label: "Cantonese (粵語)" },
  { value: "ja", label: "Japanese (日本語)" },
  { value: "ko", label: "Korean (한국어)" },
  { value: "auto", label: "Detect automatically" },
];

export type ModelSettings = {
  speech: {
    provider: string; // "local" | "<provider_id>"
    model?: string;   // active model ID when provider !== "local"
    chosen: string;   // active local Whisper file or ONNX folder name
    onnxAvailable?: boolean;
    options: ModelFile[];
    language: string;
  };
  cleanup: {
    provider: string; // "none" | "local" | "<provider_id>"
    model?: string;
    /** The clean-up model on this PC; state "missing" when its file isn't there (Home's "This PC" can't be picked). */
    local: ModelFile;
    skipUnderWords: number;
    /** When false (default), normal dictation stays pure Whisper + Tier-0; AI model runs only on demand. */
    applyToDictation: boolean;
  };
  /** Free the graphics memory after this many idle minutes (0 = never). */
  idleUnloadMin: number;
};

/* ── AI & Cloud Providers ([providers.*], Windows Credential Manager) ──────────────────────────── */
export type ProviderPreset =
  | "openrouter"
  | "cloudflare_ai_gateway"
  | "ollama"
  | "ollama_cloud"
  | "sarvam"
  | "elevenlabs"
  | "huggingface"
  | "groq"
  | "openai"
  | "gemini"
  | "anthropic"
  | "mistral"
  | "fireworks"
  | "together"
  | "lm_studio"
  | "custom";

export type ProviderPresetMeta = {
  preset: ProviderPreset;
  defaultId: string;
  label: string;
  defaultBaseUrl: string;
  defaultModel: string;
  defaultSttModel?: string;
  supportsStt?: boolean;
  supportsLlm?: boolean;
  requiresKey: boolean;
  keyPlaceholder: string;
  keyHint: string;
  localByDefault?: boolean;
};

export const PROVIDER_PRESETS: ProviderPresetMeta[] = [
  {
    preset: "openrouter",
    defaultId: "openrouter",
    label: "OpenRouter",
    defaultBaseUrl: "https://openrouter.ai/api/v1",
    defaultModel: "google/gemini-2.5-flash",
    supportsLlm: true,
    requiresKey: true,
    keyPlaceholder: "sk-or-v1-…",
    keyHint: "Create a key at openrouter.ai/keys. Append :nitro to a model ID for lowest latency.",
  },
  {
    preset: "cloudflare_ai_gateway",
    defaultId: "cloudflare",
    label: "Cloudflare AI Gateway",
    defaultBaseUrl: "",
    defaultModel: "openai/gpt-4o-mini",
    supportsLlm: true,
    requiresKey: true,
    keyPlaceholder: "Cloudflare API token",
    keyHint: "Uses Cloudflare's unified AI Gateway endpoint (model format: provider/model, e.g. openai/gpt-4o-mini or workers-ai/@cf/meta/llama-3.3-70b-instruct-fp8-fast).",
  },
  {
    preset: "ollama",
    defaultId: "ollama",
    label: "Ollama (this PC)",
    defaultBaseUrl: "http://localhost:11434/v1",
    defaultModel: "",
    supportsLlm: true,
    requiresKey: false,
    keyPlaceholder: "",
    keyHint: "Runs locally on this PC. Leave model blank to pick from installed Ollama models.",
    localByDefault: true,
  },
  {
    preset: "ollama_cloud",
    defaultId: "ollama-cloud",
    label: "Ollama Cloud",
    defaultBaseUrl: "https://ollama.com/v1",
    defaultModel: "gpt-oss:20b",
    supportsLlm: true,
    requiresKey: true,
    keyPlaceholder: "Ollama API key",
    keyHint: "Create an API key in your ollama.com account settings.",
  },
  {
    preset: "sarvam",
    defaultId: "sarvam",
    label: "Sarvam AI (Indian STT)",
    defaultBaseUrl: "https://api.sarvam.ai",
    defaultModel: "",
    defaultSttModel: "saaras:v4",
    supportsStt: true,
    supportsLlm: false,
    requiresKey: true,
    keyPlaceholder: "Sarvam API subscription key",
    keyHint: "Best-in-class speech to text for all 22 Indian languages (Hindi, Gujarati, Odia, etc.) & Hinglish. Create a key at dashboard.sarvam.ai.",
  },
  {
    preset: "elevenlabs",
    defaultId: "elevenlabs",
    label: "ElevenLabs Scribe (STT)",
    defaultBaseUrl: "https://api.elevenlabs.io/v1",
    defaultModel: "",
    defaultSttModel: "scribe_v2",
    supportsStt: true,
    supportsLlm: false,
    requiresKey: true,
    keyPlaceholder: "sk_…",
    keyHint: "High-accuracy speech to text across 90+ languages including Hindi, Gujarati, Odia, and Chinese.",
  },
  {
    preset: "huggingface",
    defaultId: "huggingface",
    label: "Hugging Face",
    defaultBaseUrl: "https://router.huggingface.co/v1",
    defaultModel: "",
    defaultSttModel: "openai/whisper-large-v3-turbo",
    supportsStt: true,
    supportsLlm: true,
    requiresKey: true,
    keyPlaceholder: "hf_…",
    keyHint: "Access Hugging Face Inference Router for both STT and LLM models with your HF token.",
  },
  {
    preset: "groq",
    defaultId: "groq",
    label: "Groq",
    defaultBaseUrl: "https://api.groq.com/openai/v1",
    defaultModel: "llama-3.1-8b-instant",
    defaultSttModel: "whisper-large-v3-turbo",
    supportsStt: true,
    supportsLlm: true,
    requiresKey: true,
    keyPlaceholder: "gsk_…",
    keyHint: "Create a key at console.groq.com/keys. Supports both fast cloud Whisper STT and LLM clean-up.",
  },
  {
    preset: "openai",
    defaultId: "openai",
    label: "OpenAI",
    defaultBaseUrl: "https://api.openai.com/v1",
    defaultModel: "gpt-4o-mini",
    defaultSttModel: "gpt-4o-mini-transcribe",
    supportsStt: true,
    supportsLlm: true,
    requiresKey: true,
    keyPlaceholder: "sk-…",
    keyHint: "Create a key at platform.openai.com/api-keys. Supports both STT and LLM clean-up.",
  },
  {
    preset: "gemini",
    defaultId: "gemini",
    label: "Google Gemini",
    defaultBaseUrl: "https://generativelanguage.googleapis.com/v1beta/openai",
    defaultModel: "gemini-2.5-flash",
    supportsLlm: true,
    requiresKey: true,
    keyPlaceholder: "AIza…",
    keyHint: "Create a key in Google AI Studio (aistudio.google.com/apikey).",
  },
  {
    preset: "anthropic",
    defaultId: "anthropic",
    label: "Anthropic",
    defaultBaseUrl: "https://api.anthropic.com/v1",
    defaultModel: "claude-haiku-4-5-20251001",
    supportsLlm: true,
    requiresKey: true,
    keyPlaceholder: "sk-ant-…",
    keyHint: "Create a key at console.anthropic.com.",
  },
  {
    preset: "mistral",
    defaultId: "mistral",
    label: "Mistral (Voxtral STT & LLM)",
    defaultBaseUrl: "https://api.mistral.ai/v1",
    defaultModel: "mistral-small-latest",
    defaultSttModel: "voxtral-mini-latest",
    supportsStt: true,
    supportsLlm: true,
    requiresKey: true,
    keyPlaceholder: "Mistral API key",
    keyHint: "Supports Voxtral speech to text (50+ languages incl. Hindi & Chinese) and Mistral LLMs.",
  },
  {
    preset: "fireworks",
    defaultId: "fireworks",
    label: "Fireworks AI",
    defaultBaseUrl: "https://api.fireworks.ai/inference/v1",
    defaultModel: "accounts/fireworks/models/llama-v3p3-70b-instruct",
    defaultSttModel: "whisper-v3-turbo",
    supportsStt: true,
    supportsLlm: true,
    requiresKey: true,
    keyPlaceholder: "fw_…",
    keyHint: "Supports fast cloud Whisper STT and open-weights LLMs.",
  },
  {
    preset: "together",
    defaultId: "together",
    label: "Together AI",
    defaultBaseUrl: "https://api.together.ai/v1",
    defaultModel: "meta-llama/Meta-Llama-3.1-8B-Instruct-Turbo",
    defaultSttModel: "openai/whisper-large-v3",
    supportsStt: true,
    supportsLlm: true,
    requiresKey: true,
    keyPlaceholder: "Together API key",
    keyHint: "Supports Whisper STT and open-weights LLMs.",
  },
  {
    preset: "lm_studio",
    defaultId: "lm-studio",
    label: "LM Studio (this PC)",
    defaultBaseUrl: "http://localhost:1234/v1",
    defaultModel: "",
    supportsLlm: true,
    requiresKey: false,
    keyPlaceholder: "",
    keyHint: "Start the Local Server in LM Studio first.",
    localByDefault: true,
  },
  {
    preset: "custom",
    defaultId: "custom",
    label: "Custom OpenAI-compatible",
    defaultBaseUrl: "",
    defaultModel: "",
    supportsStt: true,
    supportsLlm: true,
    requiresKey: false,
    keyPlaceholder: "Optional API key",
    keyHint: "Any OpenAI-compatible server (/v1/chat/completions or /v1/audio/transcriptions, e.g. speaches, faster-whisper-server, vLLM, Cerebras).",
  },
];

export type ProviderInfo = {
  id: string;
  preset: ProviderPreset;
  label: string;
  enabled: boolean;
  baseUrl: string;
  model: string;
  models: string[];
  sttModels: string[];
  supportsStt: boolean;
  supportsLlm: boolean;
  accountId?: string;
  gatewayId?: string;
  leavesPc: boolean;
  keySaved: boolean;
  keyEnd?: string;
  keyMasked?: string;
  gatewayTokenSaved: boolean;
};

export type ProviderDraft = {
  id: string;
  preset: ProviderPreset;
  label: string;
  enabled?: boolean;
  baseUrl: string;
  model: string;
  models?: string[];
  sttModels?: string[];
  accountId?: string;
  gatewayId?: string;
  apiKey?: string;
  gatewayToken?: string;
  skipCheck?: boolean;
};

export type ProviderCheckResult = {
  ok: boolean;
  models: string[];
  error?: string;
};

/* ── Privacy & cloud ([byok.groq], [providers.*], [general] history limits, clipboard) ─────────── */
export type PrivacySettings = {
  /** Where speech to text runs. "groq" needs a saved Groq key. */
  speech: "local" | "groq";
  groq: { keySaved: boolean; keyEnd?: string; checked?: "ok" | "rejected" };
  providers: ProviderInfo[];
  keepText: number;
  keepAudio: number;
};

/* ── Appearance (the pill) ─────────────────────────────────────────────────────────────────────── */
export type PillSettings = {
  theme: "dark" | "light";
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
  /** How to say it, as `go to line <number>`: the first way that runs. `null` when none does. */
  say: string | null;
  /** The other ways to say it that run. */
  also: string[];
  /** Some way of saying it has two words or more, so the dictation key runs it too. */
  onDictationKey: boolean;
  reviewFirst: boolean;
  /** What is left out of this action and why, in vaak's words. Empty when nothing is. */
  problems: string[];
};

export type PluginInfo = {
  id: string;
  label: string;
  enabled: boolean;
  /** The pack's file name, such as `vscode.toml`. */
  file: string;
  processes: string[];
  windowTitles: string[];
  actions: PluginActionInfo[];
};

/** The packs, and the files in the packs folder that could not be read as packs. */
export type PackReport = { packs: PluginInfo[]; unread: { file: string; why: string }[] };

/** The window a command is tried in. It is chosen, never detected: Settings is in front while you try. */
export type TryWindow = { process: string; title: string; textField: boolean; terminal: boolean };
export type TryPlan = { pack: string; action: string; payload: string; steps: string[]; reviewFirst: boolean };
/** What one key would do with the words: a command, or the reasons nothing runs. */
export type TryKey = { plan: TryPlan | null; whyNot: string[] };
export type TryOutcome = {
  /** The words as matched after Tier 0 clean-up (filler words removed, dictionary applied). */
  matchedWords: string;
  commandKey: TryKey;
  dictationKey: TryKey;
};

export type About = { version: string; build: string; configDir: string; logDir: string };

export type ReleaseInfo = {
  tag: string;
  version: string;
  name: string;
  publishedAt: string;
  prerelease: boolean;
  body: string;
  htmlUrl: string;
  zipUrl?: string;
  zipSizeMb: number;
  bridgeUrl?: string;
  checksumsUrl?: string;
};

export type UpdateCheckResult = {
  currentVersion: string;
  updateAvailable: boolean;
  latest?: ReleaseInfo;
  releases: ReleaseInfo[];
  checkedAt: string;
};

export type UpdateProgress = {
  tag: string;
  state: "downloading" | "verifying" | "ready" | "error";
  pct: number;
  doneMb: number;
  totalMb: number;
  stage: string;
  error?: string;
};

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
  downloadSpeechModel(id: string): Promise<void>;
  deleteSpeechModel(id: string): Promise<void>;
  downloadCleanupModel(): Promise<void>;
  deleteCleanupModel(): Promise<void>;
  getAutostart(): Promise<boolean>;
  setAutostart(enabled: boolean): Promise<void>;
  onModelDownload(cb: (ev: ModelDownloadProgress) => void): () => void;
  restartSpeech(): Promise<void>;

  modes(): Promise<ModesSettings>;
  setModes(v: ModesSettings): Promise<void>;
  packs(): Promise<PackReport>;
  /** What the words would do in that window on each key. A dry run: nothing is sent to any app. */
  tryCommand(words: string, window: TryWindow): Promise<TryOutcome>;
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
  /** Verifies and saves an LLM provider (OpenRouter, Cloudflare AI Gateway, Ollama, Groq, Custom, etc.). */
  saveProvider(draft: ProviderDraft): Promise<ProviderCheckResult>;
  testProvider(id: string): Promise<ProviderCheckResult>;
  removeProvider(id: string): Promise<void>;
  pill(): Promise<PillSettings>;
  setPill(v: PillSettings): Promise<void>;
  checks(): Promise<Check[]>;
  about(): Promise<About>;
  /** Trailing redacted lines from daemon.log (never includes dictated text). */
  logTail(lines?: number): Promise<string[]>;
  /** Opens a vaak folder (logs or config) in Windows File Explorer. */
  openFolder(path: string): Promise<void>;
  /** Opens one file of the packs folder, by its name, in the app this PC uses for it. */
  openPackFile(file: string): Promise<void>;
  /** Opens an HTTPS URL in the default browser. */
  openExternalUrl(url: string): Promise<void>;
  /** Plays a short preview of the listening-start cue when enabling Sounds. */
  playSoundPreview(): Promise<void>;
  /** Queries GitHub Releases for newer versions and release history. */
  checkUpdates(includePrerelease: boolean): Promise<UpdateCheckResult>;
  /** Streams, verifies (SHA-256), and stages the release archive locally. */
  downloadUpdate(rel: ReleaseInfo): Promise<void>;
  /** Swaps staged binaries into the install folder and restarts vaak-settings. */
  applyUpdate(tag: string): Promise<void>;
  /** Subscribes to live update download/verification progress events. */
  onUpdateProgress(cb: (ev: UpdateProgress) => void): () => void;
  clearHistory(): Promise<void>;
  /** Deletes one dictation and its audio. */
  deleteDictation(id: string): Promise<void>;
  resetSettings(): Promise<void>;
  /** Called after any setting changes, so every view that shows it reloads (Home, the sidebar). */
  onChange(cb: () => void): () => void;
}
