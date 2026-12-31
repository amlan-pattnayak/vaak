import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { HOTKEYS } from "./bridge";
import type {
  About,
  Bridge,
  Check,
  Device,
  Dictation,
  DictionarySettings,
  InputSettings,
  LocalSttEngine,
  Mode,
  ModeId,
  ModeRule,
  ModelDownloadProgress,
  ModelSettings,
  ModesSettings,
  PillSettings,
  PackReport,
  TryKey,
  TryOutcome,
  TryWindow,
  PrivacySettings,
  ProviderCheckResult,
  ProviderDraft,
  ProviderInfo,
  ProviderPreset,
  ReleaseInfo,
  Status,
  UpdateCheckResult,
  UpdateProgress,
} from "./bridge";

type RustConfig = {
  general: {
    default_mode: string;
    history_limit: number;
    audio_ring_buffer: number;
    idle_unload_minutes: number;
    sounds: boolean;
    dictate_and_send: boolean;
  };
  hud: {
    backend: string;
    position: string;
    screen: string;
    theme?: string;
    show_app: boolean;
    show_mode: boolean;
  };
  // vaak reads only double_tap_ms; the other keys are kept so the file round-trips unchanged.
  hotkeys: {
    primary: string;
    double_tap_ms: number;
    structured_modifier: string;
    cancel_key: string;
  };
  audio: {
    device: string;
    lazy_open: boolean;
    vad_threshold: number;
    vad_min_silence_ms: number;
  };
  stt: {
    provider: string;
    model?: string;
    local_engine?: LocalSttEngine;
    onnx_bin?: string;
    local_bin: string;
    local_model: string;
    language: string;
    port: number;
  };
  llm: {
    provider: string;
    model?: string;
    local_bin: string;
    local_model: string;
    ctx_size: number;
    port: number;
    bypass_max_words: number;
    apply_to_dictation?: boolean;
  };
  byok: {
    groq: {
      enabled: boolean;
      stt_model: string;
      llm_model: string;
      base_url: string;
    };
  };
  providers?: Record<
    string,
    {
      preset: ProviderPreset;
      label: string;
      enabled: boolean;
      base_url: string;
      model: string;
      models?: string[];
      stt_models?: string[];
      account_id?: string;
      gateway_id?: string;
    }
  >;
};

type RustMode = {
  id: string;
  label: string;
  model_tier: "none" | "default" | "strong" | "byok";
  never_auto_execute: boolean;
  match: { processes: string[]; tmux_commands: string[] };
  prompt: { system: string };
  default_prompt?: string | null;
};

type RustDict = {
  whisper_prime: { terms: string[] };
  phonetic_map: Record<string, string>;
};

const MODE_SUMMARIES: Record<string, string> = {
  prose: "Natural sentences for chat, email and notes.",
  raw: "What Whisper heard, with dictionary fixes only.",
  "agent-light": "Light clean-up for coding agents and terminals.",
  "agent-structured": "Turns rambling instructions into goal and constraints.",
  "shell-translate": "Turns plain English into a shell command (never runs it).",
};

/** `get_pack_report`, as Rust sends it. */
type RawPackReport = {
  packs: {
    id: string;
    label: string;
    enabled: boolean;
    file: string;
    processes: string[];
    window_titles: string[];
    actions: {
      id: string;
      label: string;
      say: string | null;
      also: string[];
      on_dictation_key: boolean;
      review_first: boolean;
      problems: string[];
    }[];
  }[];
  unread_files: { file: string; why: string }[];
  /** Changes whenever a pack file is saved, even when nothing above does (an edit to a step). */
  revision: string;
};

export function createTauriBridge(): Bridge {
  const listeners = new Set<() => void>();
  const notify = () => listeners.forEach((fn) => fn());

  // Deduplicated status fetcher + live background heartbeat so Home, StatusLine, OffBand, and Shell
  // share one IPC call instead of firing 4 concurrent pipe opens, and always stay in sync.
  let inFlightStatus: Promise<Status> | null = null;
  let lastSig = "";

  const fetchStatus = async (): Promise<Status> => {
    if (inFlightStatus) return inFlightStatus;
    inFlightStatus = (async () => {
      const s = await invoke<{
        running: boolean;
        speech: {
          model: string;
          size_mb: number;
          device: "GPU" | "CPU" | "Cloud" | "Local";
          state: "ready" | "sleeping" | "loading" | "missing" | "downloading" | "stopped";
          typical_ms?: [number, number];
          provider?: string;
          provider_label?: string;
          leaves_pc?: boolean;
        };
        cleanup: {
          provider: string;
          model?: string;
          provider_label?: string;
          leaves_pc?: boolean;
        };
        cloud: boolean;
        wsl: "connected" | "not-set-up";
        gpu: { name: string; total_mb: number; parts: { label: string; mb: number }[] } | null;
        mic: { chosen: string; connected: boolean; using_instead?: string };
        memory?: { in_use_mb: number; vaak_mb: number; total_mb: number } | null;
      }>("get_status");
      const next: Status = {
        running: s.running,
        speech: {
          model: s.speech.model,
          sizeMb: s.speech.size_mb,
          device: s.speech.device,
          state: s.speech.state,
          typicalMs: s.speech.typical_ms,
          provider: s.speech.provider,
          providerLabel: s.speech.provider_label,
          leavesPc: Boolean(s.speech.leaves_pc),
        },
        cleanup: {
          provider: s.cleanup.provider,
          model: s.cleanup.model,
          providerLabel: s.cleanup.provider_label,
          leavesPc: Boolean(s.cleanup.leaves_pc),
        },
        cloud: s.cloud,
        wsl: s.wsl,
        gpu: s.gpu ? { name: s.gpu.name, totalMb: s.gpu.total_mb, parts: s.gpu.parts } : null,
        mic: {
          chosen: s.mic.chosen,
          connected: s.mic.connected,
          usingInstead: s.mic.using_instead,
        },
        memory: s.memory ? { inUseMb: s.memory.in_use_mb, vaakMb: s.memory.vaak_mb, totalMb: s.memory.total_mb } : null,
      };
      // graphics memory in use, to the 0.1 GB Home shows, so the bar follows models loading and unloading
      const gpuUsed = `${Math.round((next.gpu?.parts.reduce((a, p) => a + p.mb, 0) ?? 0) / 100)}/${Math.round((next.gpu?.parts.find((p) => p.label === "vaak")?.mb ?? 0) / 100)}`;
      const ramUsed = `${Math.round((next.memory?.inUseMb ?? 0) / 100)}/${Math.round((next.memory?.vaakMb ?? 0) / 100)}`;
      const sig = `${next.running}|${next.speech.state}|${next.speech.model}|${next.mic.connected}|${next.mic.chosen}|${next.wsl}|${gpuUsed}|${ramUsed}|${next.cleanup.provider}|${next.cleanup.model ?? ""}|${next.cloud}`;
      if (lastSig && sig !== lastSig) notify();
      lastSig = sig;
      return next;
    })().finally(() => {
      inFlightStatus = null;
    });
    return inFlightStatus;
  };

  window.setInterval(() => {
    fetchStatus().catch(() => {});
  }, 3000);

  // The packs are files someone edits in another app, so nothing here knows when one is saved. Read them again
  // when this window comes back to the front, and every few seconds while it is in view beside the editor; tell
  // the pages only when what was read is different.
  let lastPacks: string | undefined;
  const fetchPacks = async () => {
    const raw = await invoke<RawPackReport>("get_pack_report");
    const sig = JSON.stringify(raw);
    const changed = lastPacks !== undefined && sig !== lastPacks;
    lastPacks = sig;
    if (changed) notify();
    return raw;
  };
  const lookAtPacks = () => { if (document.visibilityState === "visible") fetchPacks().catch(() => {}); };
  window.addEventListener("focus", lookAtPacks);
  window.setInterval(lookAtPacks, 3000);

  const loadConfig = () => invoke<RustConfig>("get_config");
  const saveConfig = async (cfg: RustConfig) => {
    await invoke("save_config", { cfg });
    notify();
  };

  return {
    async status(): Promise<Status> {
      return fetchStatus();
    },

    async input(): Promise<InputSettings> {
      const cfg = await loadConfig();
      return {
        // the keys vaak's hook actually uses, not config.toml's hotkey entries (vaak doesn't read those)
        ...structuredClone(HOTKEYS),
        doubleTapMs: cfg.hotkeys.double_tap_ms,
        device: cfg.audio.device,
        lazyOpen: cfg.audio.lazy_open,
        sounds: cfg.general.sounds,
        dictateAndSend: cfg.general.dictate_and_send,
      };
    },

    async setInput(key, value) {
      const cfg = await loadConfig();
      if (key === "doubleTapMs") cfg.hotkeys.double_tap_ms = value as number;
      if (key === "device") cfg.audio.device = value as string;
      if (key === "lazyOpen") cfg.audio.lazy_open = value as boolean;
      if (key === "sounds") cfg.general.sounds = value as boolean;
      if (key === "dictateAndSend") cfg.general.dictate_and_send = value as boolean;
      await saveConfig(cfg);
    },

    async devices(): Promise<Device[]> {
      const names = await invoke<string[]>("get_devices");
      return [
        { id: "default", name: "System default", detail: "Follows Windows", connected: true },
        ...names.map((n) => ({ id: n, name: n, connected: true })),
      ];
    },

    async history(): Promise<Dictation[]> {
      const rows = await invoke<
        {
          id: string;
          at: string;
          app: string;
          detail?: string;
          kind: "terminal" | "editor" | "browser" | "chat";
          mode: ModeId;
          text: string;
          words: number;
          outcome: "pasted" | "clipboard" | "failed";
          note?: string;
          audio_ms?: number;
          total_ms: number;
        }[]
      >("get_history");
      return rows.map((r) => ({
        id: r.id,
        at: r.at,
        app: r.app,
        detail: r.detail,
        kind: r.kind,
        mode: r.mode,
        text: r.text,
        words: r.words,
        outcome: r.outcome,
        note: r.note,
        audioMs: r.audio_ms,
        totalMs: r.total_ms,
      }));
    },

    async keepLimits() {
      const cfg = await loadConfig();
      return { text: cfg.general.history_limit, audio: cfg.general.audio_ring_buffer };
    },

    onLevel(cb: (level: number) => void): () => void {
      let unlisten: (() => void) | null = null;
      let active = true;
      listen<number>("vaak:level", (e) => cb(e.payload)).then((u) => {
        if (!active) u();
        else unlisten = u;
      });
      invoke("start_level_stream").catch(() => {});
      return () => {
        active = false;
        unlisten?.();
        invoke("stop_level_stream").catch(() => {});
      };
    },

    async replay(id: string) {
      await invoke("replay_dictation", { id });
      notify();
    },

    async pasteAgain(id: string) {
      await invoke("paste_again", { id });
    },

    async startVaak() {
      await invoke("start_vaak");
    },

    async stopVaak() {
      await invoke("stop_vaak");
      await new Promise((r) => setTimeout(r, 300));
      notify();
    },

    async downloadModel() {
      const cfg = await loadConfig();
      const target = cfg.stt.local_model.split(/[\\/]/).pop() ?? "ggml-large-v3-turbo-q5_0.bin";
      await invoke("download_speech_model", { id: target });
      notify();
    },

    async downloadSpeechModel(id: string) {
      await invoke("download_speech_model", { id });
      notify();
    },

    async deleteSpeechModel(id: string) {
      await invoke("delete_speech_model", { id });
      notify();
    },

    async downloadCleanupModel() {
      await invoke("download_cleanup_model");
      notify();
    },

    async deleteCleanupModel() {
      await invoke("delete_cleanup_model");
      notify();
    },

    async getAutostart(): Promise<boolean> {
      return invoke<boolean>("get_autostart").catch(() => false);
    },

    async setAutostart(enabled: boolean) {
      await invoke("set_autostart", { enabled });
      notify();
    },

    onModelDownload(cb: (ev: ModelDownloadProgress) => void): () => void {
      let unlisten: (() => void) | null = null;
      let active = true;
      listen<{
        id: string;
        state: "downloading" | "ready" | "error";
        pct: number;
        done_mb: number;
        total_mb: number;
        stage?: string;
        error?: string;
      }>("vaak:model-download", (e) => {
        const p = e.payload;
        cb({
          id: p.id,
          state: p.state,
          pct: p.pct,
          doneMb: p.done_mb,
          totalMb: p.total_mb,
          stage: p.stage,
          error: p.error,
        });
      }).then((u) => {
        if (!active) u();
        else unlisten = u;
      });
      return () => {
        active = false;
        unlisten?.();
      };
    },

    async restartSpeech() {
      // waking can outlast the 3 s IPC wait; the status says "loading" meanwhile, so a timeout isn't a failure
      await invoke("restart_speech").catch(() => {});
      notify();
    },

    async modes(): Promise<ModesSettings> {
      const [cfg, rawModes] = await Promise.all([loadConfig(), invoke<RustMode[]>("get_modes")]);
      const rules: ModeRule[] = [];
      const modes: Mode[] = rawModes.map((m) => {
        for (const p of m.match.processes) {
          rules.push({ kind: "app", match: p, name: p.replace(/\.exe$/i, ""), mode: m.id as ModeId });
        }
        for (const t of m.match.tmux_commands) {
          rules.push({ kind: "pane", match: t, name: t, mode: m.id as ModeId });
        }
        const custom = !["prose", "raw", "agent-light", "agent-structured", "shell-translate"].includes(m.id);
        const defaultPrompt = m.default_prompt ?? null;
        return {
          id: m.id as ModeId,
          label: m.label,
          custom,
          summary: MODE_SUMMARIES[m.id] ?? `Custom mode (${m.label})`,
          tier: m.model_tier,
          neverEnter: m.never_auto_execute,
          instructions: m.prompt.system,
          edited: !custom && defaultPrompt !== null && m.prompt.system.trim() !== defaultPrompt.trim(),
          original: defaultPrompt ?? m.prompt.system,
        };
      });
      return { defaultMode: cfg.general.default_mode as ModeId, rules, modes };
    },

    async setModes(v: ModesSettings) {
      const rawModes = await invoke<RustMode[]>("get_modes");
      const byId = new Map(rawModes.map((m) => [m.id, m]));
      const updated: RustMode[] = v.modes.map((m) => {
        const prev = byId.get(m.id);
        const processes = v.rules.filter((r) => r.kind === "app" && r.mode === m.id).map((r) => r.match);
        const tmux_commands = v.rules.filter((r) => r.kind === "pane" && r.mode === m.id).map((r) => r.match);
        return {
          id: m.id,
          label: m.label ?? prev?.label ?? m.id.toUpperCase(),
          model_tier: m.tier,
          never_auto_execute: m.id === "shell-translate" ? true : m.neverEnter,
          match: { processes, tmux_commands },
          prompt: { system: m.instructions },
        };
      });
      await invoke("save_modes", { modes: updated, defaultMode: v.defaultMode });
      notify();
    },

    async packs(): Promise<PackReport> {
      const raw = await fetchPacks();
      return {
        packs: raw.packs.map((p) => ({
          id: p.id,
          label: p.label,
          enabled: p.enabled,
          file: p.file,
          processes: p.processes,
          windowTitles: p.window_titles,
          actions: p.actions.map((a) => ({
            id: a.id,
            label: a.label,
            say: a.say,
            also: a.also,
            onDictationKey: a.on_dictation_key,
            reviewFirst: a.review_first,
            problems: a.problems,
          })),
        })),
        unread: raw.unread_files.map((f) => ({ file: f.file, why: f.why })),
      };
    },

    async tryCommand(words: string, window: TryWindow): Promise<TryOutcome> {
      type RawPlan = { pack_label: string; action_label: string; payload: string; steps: string[]; review_first: boolean };
      type RawKey = { plan: RawPlan | null; why_not: string[] };
      const raw = await invoke<{ matched_words: string; command_key: RawKey; dictation_key: RawKey }>("try_voice_command", {
        words,
        // The fields of a struct keep the names Rust gives them.
        window: { process: window.process, title: window.title, text_field: window.textField, terminal: window.terminal },
      });
      const key = (k: RawKey): TryKey => ({
        plan: k.plan && { pack: k.plan.pack_label, action: k.plan.action_label, payload: k.plan.payload, steps: k.plan.steps, reviewFirst: k.plan.review_first },
        whyNot: k.why_not,
      });
      return { matchedWords: raw.matched_words, commandKey: key(raw.command_key), dictationKey: key(raw.dictation_key) };
    },

    async setPluginEnabled(id: string, enabled: boolean) {
      await invoke("set_plugin_enabled", { id, enabled });
      notify();
    },

    async runningApps() {
      return [
        { exe: "rex.exe", name: "Rex" },
        { exe: "wezterm-gui.exe", name: "WezTerm" },
        { exe: "WindowsTerminal.exe", name: "Windows Terminal" },
        { exe: "ghostty.exe", name: "Ghostty" },
        { exe: "alacritty.exe", name: "Alacritty" },
        { exe: "chrome.exe", name: "Chrome" },
        { exe: "Code.exe", name: "VS Code" },
        { exe: "Notepad.exe", name: "Notepad" },
      ];
    },

    async dictionary(): Promise<DictionarySettings> {
      const d = await invoke<RustDict>("get_dictionary");
      return {
        terms: d.whisper_prime.terms,
        corrections: Object.entries(d.phonetic_map).map(([heard, written]) => ({ heard, written })),
      };
    },

    async setDictionary(v: DictionarySettings) {
      const phonetic_map: Record<string, string> = {};
      for (const c of v.corrections) phonetic_map[c.heard] = c.written;
      await invoke("save_dictionary", {
        dict: { whisper_prime: { terms: v.terms }, phonetic_map },
      });
      notify();
    },

    async recordPronunciationSample(): Promise<{ heard: string }> {
      const heard = await invoke<string>("record_pronunciation_sample", { durationMs: 3200 });
      return { heard };
    },

    async testDictionarySentence(): Promise<{ raw: string; corrected: string }> {
      return await invoke<{ raw: string; corrected: string }>("test_dictionary_sentence", {
        durationMs: 4500,
      });
    },

    whisperPrompt(terms: string[]): string {
      if (terms.length === 0) return "";
      return `Developer dictating notes and coding instructions mentioning ${terms.join(", ")}.`;
    },

    async models(): Promise<ModelSettings> {
      const [cfg, entries, onnxAvailable, cleanupPresent] = await Promise.all([
        loadConfig(),
        invoke<
          {
            id: string;
            name: string;
            engine: LocalSttEngine;
            file: string;
            size_mb: number;
            ready: boolean;
            note: string;
            catalog: boolean;
          }[]
        >("list_speech_models"),
        invoke<boolean>("onnx_runtime_available").catch(() => false),
        invoke<boolean>("cleanup_model_present").catch(() => true),
      ]);
      const speechFile = cfg.stt.local_model.split(/[\\/]/).pop() ?? "ggml-large-v3-turbo-q5_0.bin";
      const hasChosen = entries.some((e) => e.file === speechFile || e.id === speechFile);
      const all = hasChosen
        ? entries
        : [
            {
              id: speechFile,
              name: "",
              engine: (cfg.stt.local_engine ?? "whisper") as LocalSttEngine,
              file: speechFile,
              size_mb: 0,
              ready: false,
              note: "",
              catalog: false,
            },
            ...entries,
          ];
      return {
        speech: {
          provider: cfg.stt.provider || "local",
          model: cfg.stt.model,
          chosen: speechFile,
          onnxAvailable,
          language: cfg.stt.language,
          options: all.map((f) => {
            const fallback = whisperName(f.file);
            return {
              id: f.file,
              name: f.name || fallback.name,
              note: f.note || fallback.note,
              file: f.file,
              sizeMb: f.size_mb,
              engine: f.engine,
              catalog: f.catalog,
              state: f.ready ? "ready" : "missing",
            };
          }),
        },
        cleanup: {
          provider: cfg.llm.provider,
          model: cfg.llm.model,
          local: {
            id: "qwen3-1.7b",
            name: "Qwen3 1.7B",
            file: cfg.llm.local_model.split(/[\\/]/).pop() ?? "Qwen3-1.7B-Q4_K_M.gguf",
            sizeMb: 1200,
            state: cleanupPresent ? "ready" : "missing",
            note: "Optional local clean-up model.",
          },
          skipUnderWords: cfg.llm.bypass_max_words,
          applyToDictation: Boolean(cfg.llm.apply_to_dictation),
        },
        idleUnloadMin: cfg.general.idle_unload_minutes,
      };
    },

    async setModels(v: ModelSettings) {
      const cfg = await loadConfig();
      // keep the folder vaak already uses; only the file/folder name changes
      const dir = cfg.stt.local_model.replace(/[^\\/]*$/, "");
      const chosenOpt = v.speech.options.find((o) => o.id === v.speech.chosen);
      cfg.stt.provider = v.speech.provider || "local";
      cfg.stt.model = v.speech.model;
      cfg.stt.local_engine = chosenOpt?.engine ?? "whisper";
      cfg.stt.local_model = dir + v.speech.chosen;
      cfg.stt.language = v.speech.language;
      cfg.llm.provider = v.cleanup.provider;
      cfg.llm.model = v.cleanup.model;
      cfg.llm.bypass_max_words = v.cleanup.skipUnderWords;
      cfg.llm.apply_to_dictation = v.cleanup.applyToDictation;
      cfg.general.idle_unload_minutes = v.idleUnloadMin;
      await saveConfig(cfg);
    },

    async privacy(): Promise<PrivacySettings> {
      const [cfg, keyInfo, rawProviders] = await Promise.all([
        loadConfig(),
        invoke<{ key_saved: boolean; key_end?: string }>("get_groq_key_info"),
        invoke<
          {
            id: string;
            preset: ProviderPreset;
            label: string;
            enabled: boolean;
            base_url: string;
            model: string;
            models?: string[];
            stt_models?: string[];
            supports_stt?: boolean;
            supports_llm?: boolean;
            account_id?: string;
            gateway_id?: string;
            leaves_pc: boolean;
            key_saved: boolean;
            key_end?: string;
            key_masked?: string;
            gateway_token_saved: boolean;
          }[]
        >("list_providers").catch(() => []),
      ]);
      const providers: ProviderInfo[] = rawProviders.map((p) => ({
        id: p.id,
        preset: p.preset,
        label: p.label,
        enabled: p.enabled,
        baseUrl: p.base_url,
        model: p.model,
        models: p.models && p.models.length > 0 ? p.models : (p.model ? [p.model] : []),
        sttModels: p.stt_models ?? [],
        supportsStt: Boolean(p.supports_stt),
        supportsLlm: p.supports_llm !== false,
        accountId: p.account_id,
        gatewayId: p.gateway_id,
        leavesPc: p.leaves_pc,
        keySaved: p.key_saved,
        keyEnd: p.key_end,
        keyMasked: p.key_masked,
        gatewayTokenSaved: p.gateway_token_saved,
      }));
      return {
        speech: cfg.stt.provider === "groq" ? "groq" : "local",
        groq: { keySaved: keyInfo.key_saved, keyEnd: keyInfo.key_end },
        providers,
        keepText: cfg.general.history_limit,
        keepAudio: cfg.general.audio_ring_buffer,
      };
    },

    async setPrivacy(v: PrivacySettings) {
      const cfg = await loadConfig();
      // Speech-to-text provider is configured on Models (and supports Sarvam, OpenAI,
      // ElevenLabs, Groq, etc.), so Privacy only persists history retention limits.
      cfg.general.history_limit = v.keepText;
      cfg.general.audio_ring_buffer = v.keepAudio;
      await saveConfig(cfg);
    },

    async saveGroqKey(key: string): Promise<"ok" | "rejected"> {
      const res = await invoke<"ok" | "rejected">("save_groq_key", { key });
      notify();
      return res;
    },

    async forgetGroqKey() {
      await invoke("forget_groq_key");
      notify();
    },

    async saveProvider(draft: ProviderDraft): Promise<ProviderCheckResult> {
      const res = await invoke<ProviderCheckResult>("save_provider", {
        id: draft.id,
        provider: {
          preset: draft.preset,
          label: draft.label,
          enabled: draft.enabled ?? true,
          base_url: draft.baseUrl,
          model: draft.model,
          models: draft.models ?? (draft.model ? [draft.model] : []),
          stt_models: draft.sttModels ?? [],
          account_id: draft.accountId || null,
          gateway_id: draft.gatewayId || null,
        },
        apiKey: draft.apiKey || null,
        gatewayToken: draft.gatewayToken || null,
        skipCheck: draft.skipCheck ?? false,
      });
      if (res.ok) notify();
      return res;
    },

    async testProvider(id: string): Promise<ProviderCheckResult> {
      return await invoke<ProviderCheckResult>("test_provider", { id });
    },

    async removeProvider(id: string): Promise<void> {
      await invoke("remove_provider", { id });
      notify();
    },

    async pill(): Promise<PillSettings> {
      const cfg = await loadConfig();
      return {
        theme: cfg.hud.theme === "light" ? "light" : "dark",
        position: cfg.hud.position === "top" ? "top" : "bottom",
        screen: cfg.hud.screen === "main" ? "main" : "typing",
        showApp: cfg.hud.show_app,
        showMode: cfg.hud.show_mode,
      };
    },

    async setPill(v: PillSettings) {
      const cfg = await loadConfig();
      cfg.hud.theme = v.theme;
      cfg.hud.position = v.position;
      cfg.hud.screen = v.screen;
      cfg.hud.show_app = v.showApp;
      cfg.hud.show_mode = v.showMode;
      await saveConfig(cfg);
    },

    async checks(): Promise<Check[]> {
      return invoke<Check[]>("get_checks");
    },

    async about(): Promise<About> {
      const a = await invoke<{
        version: string;
        build: string;
        config_dir: string;
        log_dir: string;
      }>("get_about");
      return {
        version: a.version,
        build: a.build,
        configDir: a.config_dir,
        logDir: a.log_dir,
      };
    },

    async logTail(lines = 200): Promise<string[]> {
      return invoke<string[]>("get_log_tail", { maxLines: lines }).catch(() => []);
    },

    async openFolder(path: string) {
      await invoke("open_folder", { path });
    },

    async openPackFile(file: string) {
      await invoke("open_pack_file", { file });
    },

    async openExternalUrl(url: string) {
      await invoke("open_external_url", { url });
    },

    async playSoundPreview() {
      await invoke("play_sound_preview");
    },

    async checkUpdates(includePrerelease: boolean): Promise<UpdateCheckResult> {
      return invoke<UpdateCheckResult>("check_updates", { includePrerelease });
    },

    async downloadUpdate(rel: ReleaseInfo) {
      if (!rel.zipUrl) {
        throw new Error("This release does not include a Windows update archive.");
      }
      await invoke("download_update", {
        tag: rel.tag,
        zipUrl: rel.zipUrl,
        checksumsUrl: rel.checksumsUrl ?? null,
        bridgeUrl: rel.bridgeUrl ?? null,
      });
    },

    async applyUpdate(tag: string) {
      await invoke("apply_staged_update", { tag });
    },

    onUpdateProgress(cb: (ev: UpdateProgress) => void): () => void {
      let unlisten: (() => void) | undefined;
      let disposed = false;
      listen<UpdateProgress>("vaak:update-progress", (e) => {
        if (!disposed) cb(e.payload);
      }).then((fn) => {
        if (disposed) fn();
        else unlisten = fn;
      });
      return () => {
        disposed = true;
        unlisten?.();
      };
    },

    async clearHistory() {
      await invoke("clear_history");
      notify();
    },

    async deleteDictation(id) {
      await invoke("delete_dictation", { id });
      notify();
    },

    async resetSettings() {
      await invoke("reset_settings");
      notify();
    },

    onChange(cb: () => void): () => void {
      listeners.add(cb);
      return () => listeners.delete(cb);
    },
  };
}

/** A name and a line for a Whisper / IndicWhisper model file. */
function whisperName(file: string): { name: string; note: string } {
  if (/indic/i.test(file)) {
    const clean = file.replace(/\.(bin|gguf)$/i, "");
    return {
      name: `IndicWhisper (${clean})`,
      note: "Fine-tuned for Indian languages (Hindi, Gujarati, Odia, etc.) on this PC.",
    };
  }
  const size = /large-v3-turbo/.test(file) ? "large-v3 turbo" : (/(tiny|base|small|medium|large(-v\d)?)/.exec(file)?.[1] ?? file.replace(/^ggml-|\.(bin|gguf)$/g, ""));
  const en = /\.en([.-]|$)/.test(file);
  const note = size === "large-v3 turbo" ? "The most accurate. Fast on an NVIDIA graphics card, slow on the processor. Any language."
    : size === "small" ? "Good for everyday dictation and much quicker on the processor."
    : size === "base" || size === "tiny" ? "The quickest; gets more names and jargon wrong."
    : "A Whisper model.";
  return { name: `Whisper ${size}${en ? " (English)" : ""}`, note: en ? `English only. ${note.replace(" Any language.", "")}` : note };
}
