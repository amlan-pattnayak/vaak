// Browser stand-in for vaak: one mock per scenario, so every unhappy state can be looked at on every page.
// "ok" follows the real defaults (defaults/config.toml) and the reference setup: clean-up off, Whisper large-v3 turbo on
// the RTX 4050, 10 dictations kept and audio for the last 5.
import { HOTKEYS } from "./bridge";
import type { About, Bridge, Check, Device, Dictation, DictionarySettings, InputSettings, ModelSettings, ModesSettings, PackReport, PillSettings, PluginActionInfo, PluginInfo, PrivacySettings, Status, TryOutcome, TryWindow } from "./bridge";

export const SCENARIOS = {
  ok: "Everything working",
  "first-run": "First run",
  downloading: "Speech model downloading",
  "no-gpu": "No NVIDIA graphics card",
  "speech-stopped": "Speech engine stopped",
  "mic-missing": "Microphone unplugged",
  "vaak-off": "vaak not running",
  "history-off": "History turned off",
  long: "A very long dictation",
  "wsl-off": "WSL not set up",
  full: "Long history and dictionary",
  "models-loading": "Models loading",
  sleeping: "Models asleep (idle)",
  "pack-problems": "A voice-action pack with mistakes",
} as const;
export type Scenario = keyof typeof SCENARIOS;

const INPUT: InputSettings = {
  ...HOTKEYS,
  doubleTapMs: 300,
  device: "default",
  lazyOpen: true,
  sounds: false,
  dictateAndSend: false,
};

const STATUS: Status = {
  running: true,
  speech: { model: "Whisper large-v3 turbo", sizeMb: 574, device: "GPU", state: "ready", typicalMs: [350, 880] },
  cleanup: { provider: "none" },
  cloud: false,
  wsl: "connected",
  // Windows gives one figure for the whole card, so the daemon reports one part
  gpu: { name: "NVIDIA GeForce RTX 4050 Laptop GPU", totalMb: 6141, parts: [{ label: "vaak", mb: 720 }, { label: "Other apps", mb: 160 }] },
  mic: { chosen: "default", connected: true },
  memory: { inUseMb: 7400, vaakMb: 410, totalMb: 16068 },
};

const DEVICES: Device[] = [
  { id: "default", name: "Same as Windows", detail: "Microphone Array (Realtek Audio)" },
  { id: "realtek", name: "Microphone Array (Realtek Audio)" },
  { id: "bt", name: "Headset (Bluetooth Hands-Free)", detail: "Lower quality while in use" },
  { id: "usb", name: "Microphone (USB Audio Device)" },
];

const ago = (min: number) => new Date(Date.now() - min * 60_000).toISOString();
const HISTORY: Dictation[] = [
  { id: "d10", at: ago(4), app: "WezTerm", detail: "claude", kind: "terminal", mode: "agent-light", words: 17, outcome: "pasted", audioMs: 6200, totalMs: 720,
    text: "Add a retry with exponential backoff to the sidecar health check and cap it at five attempts." },
  { id: "d9", at: ago(11), app: "WezTerm", detail: "nvim", kind: "editor", mode: "prose", words: 14, outcome: "pasted", audioMs: 5100, totalMs: 610,
    text: "This resamples the 48 kHz capture down to 16 kHz before it reaches Whisper." },
  { id: "d8", at: ago(26), app: "Windows Terminal", detail: "PowerShell · admin", kind: "terminal", mode: "shell-translate", words: 6, outcome: "clipboard", audioMs: 3400, totalMs: 940,
    note: "The window runs as administrator, so vaak can't paste into it. The text is on the clipboard.",
    text: "Get-NetTCPConnection -LocalPort 18171 -State Listen" },
  { id: "d7", at: ago(48), app: "Chrome", detail: "GitHub", kind: "browser", mode: "prose", words: 16, outcome: "pasted", audioMs: 5900, totalMs: 680,
    text: "Looks good to me. One nit: the error message should name the config key that failed." },
  { id: "d6", at: ago(95), app: "Notepad", kind: "editor", mode: "prose", words: 11, outcome: "pasted", audioMs: 4300, totalMs: 530,
    text: "Renew the domain before the twentieth and check the invoice amount." },
  { id: "d5", at: ago(160), app: "WezTerm", detail: "claude", kind: "terminal", mode: "agent-structured", words: 41, outcome: "pasted", totalMs: 2140,
    text: "Goal: move the clipboard injector behind the TextInjector port.\n- keep the Win+V exclusion formats\n- keep the sequence guard\n- add a test for the staged Ctrl+Shift+V path" },
  { id: "d4", at: ago(60 * 24 + 30), app: "Slack", kind: "chat", mode: "prose", words: 8, outcome: "pasted", totalMs: 470,
    text: "Running ten minutes late, start without me." },
  { id: "d3", at: ago(60 * 24 + 75), app: "WezTerm", detail: "nvim", kind: "editor", mode: "raw", words: 8, outcome: "pasted", totalMs: 410,
    text: "todo check vad threshold on the bluetooth headset" },
  { id: "d2", at: ago(60 * 24 + 140), app: "Notepad", kind: "editor", mode: "prose", words: 9, outcome: "failed", totalMs: 0,
    note: "The window closed before the text was ready. Nothing was pasted.",
    text: "Draft the release notes for version zero point two." },
  { id: "d1", at: ago(60 * 24 + 210), app: "Chrome", detail: "Gmail", kind: "browser", mode: "prose", words: 22, outcome: "pasted", totalMs: 760,
    text: "Thanks for the quick turnaround. I've attached the signed copy and will send the remaining forms by Monday morning." },
];

const LONG: Dictation = { id: "d11", at: new Date(Date.now() - 60_000).toISOString(), app: "WezTerm", detail: "claude", kind: "terminal", mode: "prose",
  words: 175, outcome: "pasted", audioMs: 58000, totalMs: 2310, text: "Okay so here's the plan for the settings window. First, the home page should always say whether vaak can dictate right now, and if it can't, say exactly why and offer the one thing that fixes it, right there, without sending me through a setup flow. Second, the history page needs to cope with long dictations like this one, so the row stays one line and the full text opens in place, but even then it shouldn't push everything else off the screen, so clamp it to a few lines and let me ask for the rest. Third, when the microphone I picked isn't connected, don't silently switch; tell me which one you're using instead and switch back when mine returns. Fourth, if there's no NVIDIA card, say that speech will be slower and offer a smaller model or my own Groq key, but never turn the cloud on by itself. And finally, if vaak itself isn't running, the settings should still open and still save, and just say that changes apply when it starts." };

// defaults/modes/*.toml, in the words the page uses
const MODES: ModesSettings = {
  defaultMode: "prose",
  rules: [
    { kind: "pane", match: "claude", name: "Claude Code", mode: "agent-light" },
    { kind: "pane", match: "codex", name: "Codex", mode: "agent-light" },
    { kind: "pane", match: "herdr", name: "herdr", mode: "agent-light" },
    { kind: "pane", match: "aider", name: "Aider", mode: "agent-light" },
    { kind: "pane", match: "zsh", name: "zsh", mode: "shell-translate" },
    { kind: "pane", match: "bash", name: "bash", mode: "shell-translate" },
    { kind: "pane", match: "fish", name: "fish", mode: "shell-translate" },
    { kind: "app", match: "wezterm-gui.exe", name: "WezTerm", mode: "agent-light" },
    { kind: "app", match: "WindowsTerminal.exe", name: "Windows Terminal", mode: "agent-light" },
    { kind: "app", match: "alacritty.exe", name: "Alacritty", mode: "agent-light" },
    { kind: "app", match: "chrome.exe", name: "Chrome", mode: "prose" },
    { kind: "app", match: "msedge.exe", name: "Edge", mode: "prose" },
    { kind: "app", match: "slack.exe", name: "Slack", mode: "prose" },
    { kind: "app", match: "olk.exe", name: "Outlook", mode: "prose" },
    { kind: "app", match: "obsidian.exe", name: "Obsidian", mode: "prose" },
  ],
  modes: [
    { id: "prose", tier: "default", neverEnter: false, edited: false, original: "",
      summary: "Clean sentences for chat, email and notes: filler words out, punctuation in.",
      instructions: "You clean dictated prose for chat, email, and notes. Remove filler words (um, uh, like), resolve mid-sentence self-corrections, and fix punctuation and capitalization naturally. Output ONLY the cleaned text." },
    { id: "agent-light", tier: "default", neverEnter: false, edited: false, original: "",
      summary: "Tidies instructions for a coding agent, keeping your wording, file paths and flags.",
      instructions: "You clean dictated developer instructions for a CLI coding agent. Remove filler words (um, uh, like) and resolve mid-sentence self-corrections. Preserve the speaker's phrasing, technical terms, file paths, and CLI flags verbatim. Output ONLY the cleaned text." },
    { id: "agent-structured", tier: "default", neverEnter: false, edited: false, original: "",
      summary: "Turns rambling into a one-line goal and a list, for coding agents.",
      instructions: "Turn the speaker's spoken instructions into a concise, structured prompt for a coding agent: a clear 1-sentence goal followed by crisp bulleted constraints or files mentioned. Resolve all self-corrections. Never invent requirements the speaker did not state. Output ONLY the formatted prompt." },
    { id: "shell-translate", tier: "strong", neverEnter: true, edited: false, original: "",
      summary: "Turns a plain request into one shell command, for bash, zsh or PowerShell.",
      instructions: "Translate the user's plain-language request into a single safe shell command for their active shell (bash/zsh in WSL2, or PowerShell on Windows). Output ONLY the command with no markdown fences and no explanation." },
    { id: "raw", tier: "none", neverEnter: false, edited: false,
      summary: "Exactly what Whisper heard. No clean-up; your dictionary still applies.", instructions: "", original: "" },
  ],
};

MODES.modes.forEach((m) => { m.original = m.instructions; });

const DICTIONARY: DictionarySettings = {
  terms: ["tmux", "Neovim", "WSL2", "herdr", "WezTerm", "TypeScript", "Rust", "Cargo.toml", "SPEC.md", "vaak"],
  corrections: [
    { heard: "tea mux", written: "tmux" }, { heard: "t max", written: "tmux" }, { heard: "neo vim", written: "Neovim" },
    { heard: "neowim", written: "Neovim" }, { heard: "new wim", written: "Neovim" }, { heard: "herder", written: "herdr" },
    { heard: "wez term", written: "WezTerm" }, { heard: "spec dot md", written: "SPEC.md" }, { heard: "varc", written: "vaak" },
  ],
};

/** Extra words for the "full" scenario: places, people and tools someone in Bengaluru might dictate. */
const MANY_WORDS = (
  "Koramangala Indiranagar Jayanagar Malleswaram Whitefield Hebbal Yelahanka Basavanagudi Banashankari Marathahalli " +
  "Sarjapur Bellandur Domlur Ulsoor Shivajinagar Rajajinagar Bhubaneswar Cuttack Konark Sambalpur Rourkela Berhampur " +
  "Balasore Kendrapara Dhenkanal Koraput Chilika Gopalpur Visakhapatnam Vijayawada Gachibowli Madhapur Mylapore " +
  "Velachery Coimbatore Madurai Mysuru Mangaluru Udupi Hubballi Dharwad Belagavi Hinjewadi Powai Guwahati Shillong " +
  "Darjeeling Thiruvananthapuram Kozhikode Panaji Anirudh Aishwarya Chaitanya Debashish Ishaan Jagannath Jyotirmayee " +
  "Krishnendu Madhusmita Mrinalini Nivedita Pratyush Rajashree Sabyasachi Sanjukta Saswat Smruti Subhashree Sudeshna " +
  "Swagatika Tejaswini Yashaswini Mohapatra Tripathy Senapati Routray Satpathy Kubernetes kubectl Terraform Postgres " +
  "pgvector DuckDB Grafana Prometheus Supabase Cloudflare Caddy GraphQL tRPC Prisma Drizzle Zod SolidJS Astro Deno " +
  "Turborepo esbuild Vitest Playwright Storybook Penpot Obsidian Zulip Forgejo serde tokio axum reqwest thiserror " +
  "rayon wgpu winit egui Tauri Gesso Phosphor Fontsource WebAuthn WebGPU WASI Faust JUCE PipeWire WASAPI ffmpeg " +
  "yt-dlp rubberband Essentia librosa ONNX OpenVINO Ollama vLLM LangGraph Langfuse PostHog Razorpay DigiLocker"
).split(" ");

// sizes from huggingface.co/ggerganov/whisper.cpp and unsloth/Qwen3-1.7B-GGUF, in MB (10^6 bytes)
const MODELS: ModelSettings = {
  speech: {
    provider: "local",
    chosen: "large-v3-turbo", language: "en", onnxAvailable: true,
    options: [
      { id: "large-v3-turbo", name: "Whisper large-v3 turbo", file: "ggml-large-v3-turbo-q5_0.bin", sizeMb: 574, state: "ready", engine: "whisper", catalog: true,
        note: "The most accurate. Fast on an NVIDIA graphics card, slow on the processor. Any language." },
      { id: "parakeet-tdt-0.6b-v3-int8", name: "NVIDIA Parakeet v3", file: "parakeet-tdt-0.6b-v3-int8", sizeMb: 670, state: "missing", engine: "parakeet", catalog: true,
        note: "Very fast on the processor (keeps graphics memory free). Auto-detects 25 European languages." },
      { id: "indic-conformer-600m-int8", name: "AI4Bharat IndicConformer 600M", file: "indic-conformer-600m-int8", sizeMb: 676, state: "missing", engine: "indic-conformer", catalog: true,
        note: "Runs on the processor for all 22 official Indian languages (Hindi, Gujarati, Odia, Tamil, Telugu, and more)." },
      { id: "sense-voice-small-int8", name: "SenseVoice Small", file: "sense-voice-small-int8", sizeMb: 240, state: "missing", engine: "sensevoice", catalog: true,
        note: "Ultra-fast on the processor for Chinese, Cantonese, English, Japanese, and Korean." },
      { id: "small.en", name: "Whisper small", file: "ggml-small.en-q5_1.bin", sizeMb: 190, state: "ready", engine: "whisper", catalog: true,
        note: "English only. Good for everyday dictation and much quicker on the processor." },
      { id: "base.en", name: "Whisper base", file: "ggml-base.en-q5_1.bin", sizeMb: 60, state: "missing", engine: "whisper", catalog: true,
        note: "English only. The quickest; gets more names and jargon wrong." },
    ],
  },
  cleanup: {
    provider: "none", skipUnderWords: 5, applyToDictation: false,
    local: { id: "qwen3-1.7b", name: "Qwen3 1.7B", file: "Qwen3-1.7B-Q4_K_M.gguf", sizeMb: 1107, state: "ready",
      note: "Runs on this PC. Used for selection edits, Structured prompts, and optional dictation clean-up." },
  },
  idleUnloadMin: 15,
};

const PRIVACY: PrivacySettings = { speech: "local", groq: { keySaved: false }, providers: [], keepText: 10, keepAudio: 5 };
const PILL: PillSettings = { theme: "dark", position: "bottom", screen: "typing", showApp: true, showMode: true };
const ABOUT: About = { version: "0.1.0", build: "4dad124", configDir: "%APPDATA%\\vaak", logDir: "%APPDATA%\\vaak\\logs" };

/** The checks `vaak doctor` runs, plus the ones only the running app can do, read from the same status as Home. */
function checksOf(st: Status, m: ModelSettings, dict: DictionarySettings, modes: ModesSettings, input: InputSettings, devices: Device[]): Check[] {
  const off = !st.running, sp = st.speech;
  const mic = devices.find((d) => d.id === st.mic.chosen);
  const key = input.dictate.keys.map((k) => k.label).join(" + ");
  return [
    st.gpu
      ? { id: "gpu", label: "Graphics card", state: "pass", detail: `${st.gpu.name}, ${(st.gpu.totalMb / 1024).toFixed(1)} GB. Speech runs on it.` }
      : { id: "gpu", label: "Graphics card", state: "warn", detail: "No NVIDIA graphics card found. Speech runs on the processor, so it's slower." },
    { id: "config", label: "Settings files", state: "pass",
      detail: `config.toml, dictionary.toml (${dict.terms.length} words, ${dict.corrections.length} corrections) and ${modes.modes.length} modes read without errors.` },
    { id: "sidecars", label: "Speech and clean-up engines", state: "pass", detail: "whisper-server and llama-server are installed." },
    sp.state === "missing"
      ? { id: "models", label: "Models", state: "fail", detail: `${sp.model} isn't downloaded. Download it on Home or in Models.` }
      : sp.state === "downloading"
        ? { id: "models", label: "Models", state: "warn", detail: `${sp.model} is downloading (${Math.round((sp.download!.doneMb / sp.sizeMb) * 100)}%).` }
        : { id: "models", label: "Models", state: "pass", detail: `${sp.model}${m.cleanup.local.state === "ready" ? ` and ${m.cleanup.local.name}` : ""} are downloaded.` },
    off ? { id: "speech", label: "Speech engine", state: "skip", detail: "Checked while vaak is running." }
      : sp.state === "stopped"
        ? { id: "speech", label: "Speech engine", state: "fail", detail: "whisper-server closed at 10:42 and wasn't restarted. Its log says the graphics card ran out of memory.",
            log: ["10:42:07  whisper-server  loading ggml-large-v3-turbo-q5_0.bin", "10:42:09  whisper-server  CUDA error: out of memory", "10:42:09  vaak            speech engine exited (code 1); not restarted"] }
        : sp.state === "sleeping"
          ? { id: "speech", label: "Speech engine", state: "pass", detail: "Sleeping to save graphics memory. Wakes automatically on your next dictation." }
          : sp.state !== "ready" ? { id: "speech", label: "Speech engine", state: "skip", detail: "Starts once the speech model is downloaded." }
            : { id: "speech", label: "Speech engine", state: "pass", detail: `Answering. ${sp.device === "GPU" ? "On the graphics card." : "On the processor."}` },
    off ? { id: "mic", label: "Microphone", state: "skip", detail: "Checked while vaak is running." }
      : st.mic.connected
        ? { id: "mic", label: "Microphone", state: "pass", detail: `${mic?.name ?? "Default"}${mic?.detail ? ` (${mic.detail})` : ""} is connected.` }
        : { id: "mic", label: "Microphone", state: "warn", detail: `${mic?.name ?? "Your microphone"} isn't connected. Using ${st.mic.usingInstead} until it's back.` },
    off ? { id: "hotkey", label: "Hotkey", state: "skip", detail: "Checked while vaak is running." }
      : { id: "hotkey", label: "Hotkey", state: "pass", detail: `${key} reaches vaak. It won't reach windows running as administrator.` },
    st.wsl === "connected"
      ? { id: "wsl", label: "WSL", state: "pass", detail: "Connected. vaak can see which tmux pane you're in." }
      : { id: "wsl", label: "WSL", state: "skip", detail: "Not set up. vaak pastes into terminals through Windows, without knowing the tmux pane." },
  ];
}

const wait = <T,>(v: T) => new Promise<T>((r) => setTimeout(() => r(structuredClone(v)), 60));

function scenarioData(s: Scenario) {
  const status: Status = structuredClone(STATUS);
  const input: InputSettings = structuredClone(INPUT);
  let history: Dictation[] = HISTORY;
  const models: ModelSettings = structuredClone(MODELS);
  const privacy: PrivacySettings = structuredClone(PRIVACY);
  const turbo = models.speech.options[0];
  switch (s) {
    case "first-run":
      status.speech = { ...status.speech, state: "missing", typicalMs: undefined };
      turbo.state = "missing"; models.cleanup.local.state = "missing";
      status.gpu!.parts = [{ label: "Other apps", mb: 760 }];
      history = [];
      break;
    case "downloading":
      status.speech = { ...status.speech, state: "downloading", download: { doneMb: 356, mbPerS: 11.8 }, typicalMs: undefined };
      turbo.state = "downloading"; models.cleanup.local.state = "missing";
      status.gpu!.parts = [{ label: "Other apps", mb: 760 }];
      history = [];
      break;
    case "no-gpu":
      status.gpu = null;
      status.speech = { ...status.speech, device: "CPU", typicalMs: undefined };
      break;
    case "speech-stopped":
      status.speech = { ...status.speech, state: "stopped" };
      status.gpu!.parts = [{ label: "Other apps", mb: 760 }];
      break;
    case "mic-missing":
      input.device = "bt";
      status.mic = { chosen: "bt", connected: false, usingInstead: "Microphone Array (Realtek Audio)" };
      break;
    case "vaak-off":
      status.running = false;
      break;
    case "history-off":
      privacy.keepText = 0; privacy.keepAudio = 0;
      history = [];
      break;
    case "long":
      history = [LONG, ...HISTORY.slice(0, 9)];
      break;
    case "models-loading":
      status.speech = { ...status.speech, state: "loading" };
      status.gpu!.parts = [{ label: "Other apps", mb: 760 }];
      break;
    case "sleeping":
      status.speech = { ...status.speech, state: "sleeping" };
      status.gpu!.parts = [{ label: "Other apps", mb: 760 }];
      break;
    case "wsl-off":
      // without the WSL bridge vaak only sees the terminal window, never the pane
      status.wsl = "not-set-up";
      history = HISTORY.map((h) => (h.app === "WezTerm" ? { ...h, detail: undefined } : h));
      break;
  }
  const modes = structuredClone(MODES);
  let dictionary = structuredClone(DICTIONARY);
  if (s === "full") {
    // History at Privacy's largest cap, and a big dictionary: what "Show more" and the pager are for
    privacy.keepText = 50; privacy.keepAudio = 10;
    history = Array.from({ length: 50 }, (_, i) => {
      const h = HISTORY[i % HISTORY.length];
      return { ...h, id: `f${i}`, at: ago(4 + i * 47), audioMs: i < 10 ? h.audioMs ?? 4000 : undefined };
    });
    dictionary = { terms: [...dictionary.terms, ...MANY_WORDS], corrections: dictionary.corrections };
  }
  return { status, input, history, models, privacy, modes, dictionary, pill: { ...PILL } };
}

/** The packs of the mock. With `problems`, one more pack that has a command and a way of saying one left out, and a file that is not a pack. */
function packReport(problems: boolean): PackReport {
  const act = (id: string, label: string, say: string | null, also: string[] = [], more: Partial<PluginActionInfo> = {}): PluginActionInfo =>
    ({ id, label, say, also, onDictationKey: true, reviewFirst: false, problems: [], ...more });
  const packs: PluginInfo[] = [
    {
      id: "vscode", label: "VS Code & Cursor", enabled: true, file: "vscode.toml", processes: ["Code.exe", "Cursor.exe"], windowTitles: [],
      actions: [
        act("open_file", "Open File", "open file <text>", ["go to file <text>"]),
        act("run_command", "Command Palette", "run command <text>"),
        act("goto_line", "Go to Line", "go to line <number>"),
      ],
    },
    {
      id: "youtube", label: "YouTube", enabled: true, file: "youtube.toml", processes: ["chrome.exe", "msedge.exe"], windowTitles: ["YouTube"],
      actions: [
        act("search", "Search", "search <text>", ["search for <text>"]),
        act("play_pause", "Play / Pause", "pause", ["pause video"]),
      ],
    },
    {
      id: "zz-global", label: "Global Launcher & Media", enabled: true, file: "zz-global.toml", processes: [], windowTitles: [],
      actions: [
        act("open_google", "Google Search", "google <text>", ["search google <text>"]),
        act("snippet_todo", "Insert TODO", "insert todo <text>", [], { reviewFirst: true }),
      ],
    },
  ];
  if (!problems) return { packs, unread: [] };
  packs.splice(1, 0, {
    id: "my-editor", label: "My editor commands", enabled: true, file: "my-pack.toml", processes: ["Code.exe"], windowTitles: [],
    actions: [
      act("jump", "Jump", "line <number>", ["to line <number>"], { problems: ['"hop" is left out: the steps use `{{n}}`, which this trigger has no slot for'] }),
      act("typed", "Typed after open", null, [], { onDictationKey: false, problems: ["step 2 sends input after `open_url` without saying where: put a `wait_for_window` step before it"] }),
    ],
  });
  return { packs, unread: [{ file: "notes.toml", why: "TOML parse error at line 2, column 9: invalid string, expected `\"`, `'`" }] };
}

const MOCK_HALLUCINATIONS = new Set([
  "thank you.",
  "thank you",
  "thanks for watching.",
  "thanks for watching!",
  "subtitles by",
  "you",
]);

function normalizePhoneticKey(s: string): string {
  return s.trim().toLowerCase().replace(/[\s-]+/g, " ");
}

/** Browser preview equivalent of `vaak_core::tier0::run_tier0` (hallucinations, fillers, single-pass dictionary). */
function mockTier0(raw: string, corrections: { heard: string; written: string }[]): string {
  const trimmed = raw.trim();
  if (!trimmed || MOCK_HALLUCINATIONS.has(trimmed.toLowerCase())) return "";
  let cleaned = trimmed.replace(/\b(um+|uh+|er+|hmm+)\b[,\s]*/gi, " ");

  const lookup = new Map<string, string>();
  const keys: string[] = [];
  for (const { heard, written } of corrections) {
    const norm = normalizePhoneticKey(heard);
    if (!norm) continue;
    if (!lookup.has(norm)) keys.push(norm);
    lookup.set(norm, written);
  }
  if (keys.length) {
    keys.sort((a, b) => b.length - a.length || a.localeCompare(b));
    const fragments = keys.map((norm) => {
      const body = norm
        .split(" ")
        .map((p) => p.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"))
        .join("[\\s-]+");
      const prefix = /^[\p{L}\p{N}]/u.test(norm) ? "\\b" : "";
      const suffix = /[\p{L}\p{N}]$/u.test(norm) ? "\\b" : "";
      return `${prefix}${body}${suffix}`;
    });
    const combined = new RegExp(`(?:${fragments.join("|")})`, "giu");
    cleaned = cleaned.replace(combined, (matched) => lookup.get(normalizePhoneticKey(matched)) ?? matched);
  }
  return cleaned.trim().replace(/\s{2,}/g, " ");
}

/** A stand-in for vaak's dry run, enough to look at the page: applies Tier 0 fillers/dictionary, then matches. */
function tryInMock(
  report: PackReport,
  words: string,
  window: TryWindow,
  corrections: { heard: string; written: string }[],
): TryOutcome {
  const cleaned = mockTier0(words, corrections);
  const none = (why: string): TryOutcome => ({
    matchedWords: cleaned,
    commandKey: { plan: null, whyNot: [why] },
    dictationKey: { plan: null, whyNot: [why] },
  });
  if (words.trim() && !cleaned) return none("Nothing was left after clean-up.");
  const said = cleaned.toLowerCase().split(/\s+/).filter(Boolean);
  let best: { pack: PluginInfo; action: PluginActionInfo; lead: string[] } | undefined;
  for (const pack of report.packs) {
    for (const action of pack.actions) {
      for (const way of [action.say, ...action.also]) {
        const lead = (way ?? "").split(" ").filter((w) => w && !w.startsWith("<"));
        if (lead.length && lead.every((w, i) => said[i] === w) && lead.length > (best?.lead.length ?? 0)) best = { pack, action, lead };
      }
    }
  }
  if (!best) return none("No command matches these words.");
  const { pack, action, lead } = best;
  const inApp = (!pack.processes.length || pack.processes.some((p) => p.toLowerCase() === window.process.toLowerCase()))
    && (!pack.windowTitles.length || pack.windowTitles.some((t) => window.title.includes(t)));
  if (!inApp) return none(`"${action.label}" belongs to ${pack.label}, which needs ${pack.windowTitles[0] ? `a window titled ${pack.windowTitles[0]}` : pack.processes.map((p) => p.replace(/\.exe$/i, "")).join(" or ")} in front.`);
  if (window.textField && pack.id !== "vscode" && pack.id !== "my-editor" && action.id !== "snippet_todo") return none(`"${action.label}" stands down while the cursor is in a text field.`);
  const payload = said.slice(lead.length).join(" ");
  if (action.say?.endsWith("<text>") && !payload) return none(`"${action.label}" needs words after it.`);
  const plan = { pack: pack.label, action: action.label, payload, steps: payload ? [`Paste "${payload}"`, "Press Enter"] : ["Press k"], reviewFirst: action.reviewFirst };
  return {
    matchedWords: cleaned,
    commandKey: { plan, whyNot: [] },
    dictationKey: lead.length >= 2
      ? { plan, whyNot: [] }
      : { plan: null, whyNot: ["On the dictation key alone, only commands of two or more words run. This one needs the command key."] },
  };
}

/** A mock vaak in the given scenario. */
export function createMockBridge(s: Scenario): Bridge {
  const d = scenarioData(s);
  const devices = DEVICES.map((x) => ({ ...x, connected: !(s === "mic-missing" && x.id === "bt") }));
  const subs = new Set<() => void>();
  const changed = () => setTimeout(() => subs.forEach((f) => f()), 0);
  // Home and the sidebar read clean-up and cloud from status; keep them in step with Models and Privacy
  const resolveCleanupStatus = (): Status["cleanup"] => {
    const pid = d.models.cleanup.provider;
    if (pid === "none") return { provider: "none", leavesPc: false };
    if (pid === "local") return { provider: "local", model: d.models.cleanup.local.name, providerLabel: d.models.cleanup.local.name, leavesPc: false };
    const ext = d.privacy.providers.find((p) => p.id === pid);
    if (ext) return { provider: ext.id, model: d.models.cleanup.model || ext.model, providerLabel: ext.label, leavesPc: ext.leavesPc };
    if (pid === "groq") return { provider: "groq", model: "llama-3.1-8b-instant", providerLabel: "Groq", leavesPc: true };
    return { provider: "none", leavesPc: false };
  };
  const status = (): Status => {
    const cleanup = resolveCleanupStatus();
    return {
      ...d.status,
      cleanup,
      cloud: d.privacy.speech === "groq" || Boolean(cleanup.leavesPc),
    };
  };
  return {
    status: () => wait(status()),
    input: () => wait(d.input),
    setInput: async (key, value) => { d.input = { ...d.input, [key]: value }; changed(); },
    devices: () => wait(devices),
    history: () => wait(d.history),
    keepLimits: () => wait({ text: d.privacy.keepText, audio: d.privacy.keepAudio }),
    onLevel(cb) {
      if (!d.status.running) return () => {};
      // speech-like: syllables on a slow phrase envelope, with pauses
      let t = 0;
      const id = setInterval(() => {
        t += 1 / 30;
        const phrase = Math.max(0, Math.sin(t * 0.9)) ** 0.6;
        const syll = 0.55 + 0.45 * Math.abs(Math.sin(t * 7.3 + Math.sin(t * 2.1)));
        cb(Math.min(1, phrase * syll * (0.75 + Math.random() * 0.25)));
      }, 1000 / 30);
      return () => clearInterval(id);
    },
    replay: async () => {},
    pasteAgain: async () => {},
    startVaak: async () => { d.status.running = true; changed(); },
    stopVaak: async () => { d.status.running = false; changed(); },
    downloadModel: async () => {},
    downloadSpeechModel: async (id: string) => {
      d.models.speech.options = d.models.speech.options.map((o) => (o.id === id ? { ...o, state: "downloading" } : o));
      changed();
      await new Promise((r) => setTimeout(r, 900));
      d.models.speech.options = d.models.speech.options.map((o) => (o.id === id ? { ...o, state: "ready" } : o));
      changed();
    },
    deleteSpeechModel: async (id: string) => {
      d.models.speech.options = d.models.speech.options.map((o) => (o.id === id ? { ...o, state: "missing" } : o));
      if (d.models.speech.provider === "local" && d.models.speech.chosen === id) {
        const nextReady = d.models.speech.options.find((o) => o.state === "ready");
        if (nextReady) {
          d.models.speech.chosen = nextReady.id;
        } else {
          d.status.speech = { ...d.status.speech, state: "missing" };
        }
      }
      changed();
    },
    downloadCleanupModel: async () => {
      d.models.cleanup.local = { ...d.models.cleanup.local, state: "downloading" };
      changed();
      await new Promise((r) => setTimeout(r, 900));
      d.models.cleanup.local = { ...d.models.cleanup.local, state: "ready" };
      changed();
    },
    deleteCleanupModel: async () => {
      d.models.cleanup.local = { ...d.models.cleanup.local, state: "missing" };
      if (d.models.cleanup.provider === "local") d.models.cleanup.provider = "none";
      changed();
    },
    getAutostart: async () => false,
    setAutostart: async () => { changed(); },
    onModelDownload: () => () => {},
    restartSpeech: async () => {
      d.status.speech = { ...d.status.speech, state: "loading" };
      changed();
      await new Promise((r) => setTimeout(r, 1500));
      d.status.speech = { ...d.status.speech, state: "ready" };
      if (d.status.gpu) d.status.gpu.parts = structuredClone(STATUS.gpu!.parts);
      if (d.status.memory) d.status.memory = structuredClone(STATUS.memory);
      changed();
    },
    modes: () => wait(d.modes),
    setModes: async (v) => { d.modes = structuredClone(v); changed(); },
    runningApps: () => wait([
      { exe: "Code.exe", name: "Visual Studio Code" }, { exe: "notepad.exe", name: "Notepad" }, { exe: "Discord.exe", name: "Discord" },
      { exe: "WINWORD.EXE", name: "Word" }, { exe: "Notion.exe", name: "Notion" },
    ]),
    dictionary: () => wait(d.dictionary),
    setDictionary: async (v) => { d.dictionary = structuredClone(v); changed(); },
    recordPronunciationSample: async (word) => {
      await new Promise((r) => setTimeout(r, 1200));
      const lower = word.toLowerCase();
      if (lower.includes("koramangala")) return { heard: "Kora Mangala" };
      if (lower.includes("herdr")) return { heard: "herder" };
      if (lower.includes("vaak")) return { heard: "varc" };
      return { heard: word.length > 5 ? `${word.slice(0, 4)} ${word.slice(4)}` : word };
    },
    testDictionarySentence: async () => {
      await new Promise((r) => setTimeout(r, 1200));
      return {
        raw: "Let's meet in Kora Mangala and check herder in tea mux.",
        corrected: "Let's meet in Koramangala and check herdr in tmux.",
      };
    },
    whisperPrompt: (terms) => (terms.length ? `Developer dictating notes and coding instructions mentioning ${terms.join(", ")}.` : ""),
    models: () => wait(d.models),
    setModels: async (v) => {
      const was = d.models;
      d.models = structuredClone(v);
      d.status.cleanup = resolveCleanupStatus();
      // as vaak does: clean-up on this PC loads Qwen (about 1.3 GB), and a new speech model reloads Whisper
      const llm = v.cleanup.provider === "local" ? 1300 : 0;
      if (d.status.gpu) d.status.gpu.parts = [{ label: "vaak", mb: STATUS.gpu!.parts[0].mb + llm }, STATUS.gpu!.parts[1]];
      if (d.status.memory) d.status.memory = { ...STATUS.memory!, inUseMb: STATUS.memory!.inUseMb + (llm ? 300 : 0), vaakMb: STATUS.memory!.vaakMb + (llm ? 300 : 0) };
      const opt = v.speech.options.find((o) => o.id === v.speech.chosen);
      if (opt && v.speech.chosen !== was.speech.chosen && d.status.running) {
        d.status.speech = { ...d.status.speech, model: opt.name, state: "loading" };
        changed();
        setTimeout(() => { d.status.speech = { ...d.status.speech, state: "ready" }; changed(); }, 1500);
        return;
      }
      changed();
    },
    privacy: () => wait(d.privacy),
    setPrivacy: async (v) => { d.privacy = structuredClone(v); changed(); },
    saveGroqKey: async (key) => {
      await new Promise((r) => setTimeout(r, 700));
      const ok = /^gsk_[A-Za-z0-9]{20,}$/.test(key.trim());
      d.privacy.groq = ok ? { keySaved: true, keyEnd: key.trim().slice(-4), checked: "ok" } : { keySaved: false, checked: "rejected" };
      changed();
      return ok ? "ok" : "rejected";
    },
    forgetGroqKey: async () => { d.privacy.groq = { keySaved: false }; d.privacy.providers = d.privacy.providers.filter((p) => p.id !== "groq"); if (d.privacy.speech === "groq") d.privacy.speech = "local";
      if (d.models.cleanup.provider === "groq") d.models.cleanup.provider = "none"; changed(); },
    saveProvider: async (draft) => {
      await new Promise((r) => setTimeout(r, 400));
      const leavesPc = !/^https?:\/\/(localhost|127\.0\.0\.1|\[::1\])(?::|\/|$)/i.test(draft.baseUrl || "https://cloud");
      const mockModels = draft.preset === "ollama" ? ["qwen3:4b", "llama3.2:3b"] : [draft.model || "google/gemini-2.5-flash"];
      const prev = d.privacy.providers.find((p) => p.id === draft.id);
      const rawKey = draft.apiKey?.trim();
      const masked = rawKey
        ? `${rawKey.slice(0, rawKey.startsWith("sk-or-") ? 6 : 4)}••••••••${rawKey.slice(-4)}`
        : prev?.keyMasked;
      const models = draft.models && draft.models.length > 0
        ? draft.models
        : [draft.model || mockModels[0]];
      const next = {
        id: draft.id,
        preset: draft.preset,
        label: draft.label,
        enabled: draft.enabled ?? true,
        baseUrl: draft.baseUrl,
        model: draft.model || models[0],
        models,
        sttModels: draft.sttModels ?? prev?.sttModels ?? [],
        supportsStt: ["groq", "openai", "sarvam", "elevenlabs", "huggingface", "mistral", "fireworks", "together", "custom"].includes(draft.preset),
        supportsLlm: !["sarvam", "elevenlabs"].includes(draft.preset),
        accountId: draft.accountId,
        gatewayId: draft.gatewayId,
        leavesPc,
        keySaved: Boolean(rawKey) || Boolean(prev?.keySaved),
        keyEnd: rawKey ? rawKey.slice(-4) : prev?.keyEnd,
        keyMasked: masked,
        gatewayTokenSaved: Boolean(draft.gatewayToken?.trim()) || Boolean(prev?.gatewayTokenSaved),
      };
      d.privacy.providers = [...d.privacy.providers.filter((p) => p.id !== draft.id), next];
      if (draft.id === "groq" && next.keySaved) d.privacy.groq = { keySaved: true, keyEnd: next.keyEnd, checked: "ok" };
      changed();
      return { ok: true, models: mockModels };
    },
    testProvider: async (id) => {
      await new Promise((r) => setTimeout(r, 350));
      const p = d.privacy.providers.find((x) => x.id === id);
      return p ? { ok: true, models: [p.model || "default"] } : { ok: false, models: [], error: "Provider not found" };
    },
    removeProvider: async (id) => {
      d.privacy.providers = d.privacy.providers.filter((p) => p.id !== id);
      if (id === "groq") {
        d.privacy.groq = { keySaved: false };
        if (d.privacy.speech === "groq") d.privacy.speech = "local";
      }
      if (d.models.cleanup.provider === id) d.models.cleanup.provider = "none";
      changed();
    },
    pill: () => wait(d.pill),
    setPill: async (v) => { d.pill = { ...v }; changed(); },
    checks: () => wait(checksOf(d.status, d.models, d.dictionary, d.modes, d.input, devices)),
    about: () => wait(ABOUT),
    packs: () => wait(packReport(s === "pack-problems")),
    tryCommand: (words, window) => wait(tryInMock(packReport(s === "pack-problems"), words, window, d.dictionary.corrections)),
    setPluginEnabled: async () => { changed(); },
    openFolder: async () => {},
    openPackFile: async () => {},
    openExternalUrl: async (url) => { window.open(url, "_blank", "noopener,noreferrer"); },
    playSoundPreview: async () => {},
    checkUpdates: async () => ({
      currentVersion: "0.1.0-alpha.1",
      updateAvailable: true,
      checkedAt: String(Math.floor(Date.now() / 1000)),
      latest: {
        tag: "v0.1.0-alpha.2",
        version: "0.1.0-alpha.2",
        name: "vaak v0.1.0-alpha.2",
        publishedAt: "2026-12-13T00:00:00Z",
        prerelease: true,
        body: "- Soft synthesized audio cues when listening starts, stops, or cancels.\n- In-app updater with SHA-256 verification and Release history.\n- Help & guide and About pages.",
        htmlUrl: "https://github.com/amlan-pattnayak/vaak/releases",
        zipUrl: "https://example.invalid/vaak-win-x64.zip",
        zipSizeMb: 38,
      },
      releases: [
        {
          tag: "v0.1.0-alpha.2",
          version: "0.1.0-alpha.2",
          name: "vaak v0.1.0-alpha.2",
          publishedAt: "2026-12-13T00:00:00Z",
          prerelease: true,
          body: "- Soft synthesized audio cues when listening starts, stops, or cancels.\n- In-app updater with SHA-256 verification and Release history.\n- Help & guide and About pages.",
          htmlUrl: "https://github.com/amlan-pattnayak/vaak/releases",
          zipUrl: "https://example.invalid/vaak-win-x64.zip",
          zipSizeMb: 38,
        },
        {
          tag: "v0.1.0-alpha.1",
          version: "0.1.0-alpha.1",
          name: "vaak v0.1.0-alpha.1",
          publishedAt: "2026-12-12T00:00:00Z",
          prerelease: true,
          body: "- Custom Tally Windows installer with WSL2 bridge support.\n- 2-step First-Run Welcome & While-Downloading Tour.\n- Offline ONNX Parakeet v3, IndicConformer 600M, and SenseVoice Small.",
          htmlUrl: "https://github.com/amlan-pattnayak/vaak/releases",
          zipUrl: "https://example.invalid/vaak-win-x64.zip",
          zipSizeMb: 38,
        },
      ],
    }),
    downloadUpdate: async () => { await new Promise((r) => setTimeout(r, 800)); },
    applyUpdate: async () => {},
    onUpdateProgress: () => () => {},
    clearHistory: async () => { d.history = []; changed(); },
    deleteDictation: async (id) => { d.history = d.history.filter((x) => x.id !== id); changed(); },
    logTail: async () => [
      "[BOOT] vaak is LIVE (IPC pipe \\\\.\\pipe\\vaak-ipc ready)",
      "[RAW]  (420ms) [redacted]",
    ],
    resetSettings: async () => { const f = scenarioData("ok"); d.input = f.input; d.modes = f.modes; d.dictionary = f.dictionary; d.pill = f.pill; changed(); },
    onChange: (cb) => { subs.add(cb); return () => { subs.delete(cb); }; },
  };
}
