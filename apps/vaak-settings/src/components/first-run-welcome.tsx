// First-Run Welcome & While-Downloading Interactive Tour inside vaak-settings.exe.
// Shown automatically on launch only when no local speech model is ready and no cloud STT provider is active.
import { useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  ArrowLeft, ArrowRight, BookA, Check, Mic, SquarePen, TriangleAlert, WandSparkles,
} from "@/components/icons";
import { Button } from "@/components/ui/button";
import { RadioGroup, RadioGroupItem } from "@/components/ui/radio-group";
import { Choice, type ChoiceItem } from "@/components/choice";
import { KeyChips } from "@/components/hotkey";
import { Pill } from "@/components/pill";
import {
  HOTKEYS, isTauri, useBridge, type Device, type ModelDownloadProgress, type ModelSettings,
  type Status,
} from "@/data";
import { direction } from "@/lib/direction";
import { useLoad } from "@/lib/use";
import type { PageId } from "@/components/shell";

type WelcomeStep = "choose" | "downloading" | "mic";
type ChoiceId =
  | "ggml-large-v3-turbo-q5_0.bin"
  | "parakeet-tdt-0.6b-v3-int8"
  | "indic-conformer-600m-int8"
  | "cloud";

const CHOICE_META: Record<
  Exclude<ChoiceId, "cloud">,
  { name: string; sizeMb: number; target: string; isWhisper: boolean }
> = {
  "ggml-large-v3-turbo-q5_0.bin": {
    name: "Whisper large-v3 turbo",
    sizeMb: 574,
    target: "ggml-large-v3-turbo-q5_0.bin",
    isWhisper: true,
  },
  "parakeet-tdt-0.6b-v3-int8": {
    name: "NVIDIA Parakeet v3",
    sizeMb: 670,
    target: "parakeet-tdt-0.6b-v3-int8",
    isWhisper: false,
  },
  "indic-conformer-600m-int8": {
    name: "AI4Bharat IndicConformer 600M",
    sizeMb: 676,
    target: "indic-conformer-600m-int8",
    isWhisper: false,
  },
};

const TOUR_CHAPTERS = [
  {
    id: 0,
    icon: Mic,
    name: "Talk anywhere",
    cue: "Hold or double-tap",
    eyebrow: "One key, every app",
    title: "Hold Right Alt to talk. Let go to paste.",
    body: "Works in browsers, Slack, VS Code, Word, and WSL2. Your text lands right at the cursor.",
  },
  {
    id: 1,
    icon: WandSparkles,
    name: "Smart modes",
    cue: "Adapts to your app",
    eyebrow: "Automatic context",
    title: "Modes adapt to the app you’re typing in",
    body: "vaak reads your active window and WSL2 terminal pane to pick formatting automatically.",
  },
  {
    id: 2,
    icon: BookA,
    name: "Your dictionary",
    cue: "Voice-calibrated words",
    eyebrow: "Your words, spelled right",
    title: "Teach vaak your names, cities, and jargon",
    body: "Record a 2-second sample in Dictionary so vaak fixes mishearings automatically.",
  },
  {
    id: 3,
    icon: SquarePen,
    name: "Voice editing",
    cue: "Select & speak commands",
    eyebrow: "On-demand AI edits",
    title: "Highlight text and edit it with your voice",
    body: "Select any sentence or snippet, hold Right Alt, and say what you want changed or explained.",
  },
] as const;

type TourModeKey = "prose" | "agent" | "shell" | "structured";
const TOUR_MODE_ORDER: TourModeKey[] = ["prose", "agent", "shell", "structured"];
const TOUR_MODES: Record<
  TourModeKey,
  {
    chip: string;
    title: string;
    safety: string;
    heard: string;
    written: string;
    code?: boolean;
    pillApp: string;
    pillMode: string;
  }
> = {
  prose: {
    chip: "Email · Prose",
    title: "Gmail · Compose",
    safety: "Clean punctuation",
    heard: "“um let’s push the alpha build to friday morning”",
    written: "Let’s push the alpha build to Friday morning.",
    pillApp: "EMAIL",
    pillMode: "PROSE",
  },
  agent: {
    chip: "Claude Code · Agent",
    title: "Windows Terminal · Claude Code",
    safety: "WSL2 pane detected",
    heard: "“fix the retry loop in sidecar dot rs and add a unit test”",
    written: "Fix the retry loop in sidecar.rs and add a unit test.",
    pillApp: "CLAUDE",
    pillMode: "AGENT",
  },
  shell: {
    chip: "Terminal · Shell",
    title: "PowerShell · Terminal",
    safety: "Never auto-runs · press Enter",
    heard: "“show the last five git commits one per line”",
    written: "$ git log --oneline -n 5",
    code: true,
    pillApp: "SHELL",
    pillMode: "SHELL",
  },
  structured: {
    chip: "Right Alt + Shift",
    title: "VS Code · Chat prompt",
    safety: "Right Alt + Shift",
    heard: "“refactor the cache to expire entries and log misses”",
    written: "Goal: Add TTL expiration to the cache.\n• Evict stale entries on read\n• Log cache misses at debug level",
    pillApp: "VSCODE",
    pillMode: "STRUCTURED",
  },
};

function micItems(devices: Device[], chosen: string): ChoiceItem[] {
  const list: ChoiceItem[] = [
    { value: "default", label: "System default", detail: "Follows Windows input setting" },
    ...devices.map((d) => ({ value: d.id, label: d.name, detail: d.detail })),
  ];
  if (chosen && chosen !== "default" && !list.some((i) => i.value === chosen)) {
    list.push({ value: chosen, label: chosen, detail: "Not connected right now" });
  }
  return list;
}

export function FirstRunWelcome({
  status,
  models,
  onDone,
  onOpenProviders,
}: {
  status: Status;
  models: ModelSettings;
  onDone: () => void;
  onOpenProviders: (page: PageId, sub?: string) => void;
}) {
  const b = useBridge();
  const [input] = useLoad((x) => x.input());
  const [devices] = useLoad((x) => x.devices());

  const hasGpu = status.gpu !== null;
  const recommendedId: Exclude<ChoiceId, "cloud"> = hasGpu
    ? "ggml-large-v3-turbo-q5_0.bin"
    : "parakeet-tdt-0.6b-v3-int8";

  const [step, setStep] = useState<WelcomeStep>("choose");
  const [choice, setChoice] = useState<ChoiceId>(recommendedId);
  const [dl, setDl] = useState<ModelDownloadProgress | null>(null);
  const [dlError, setDlError] = useState<string | null>(null);

  // Tour state (Step 1b)
  const [chapter, setChapter] = useState(0);
  const [autoPlay, setAutoPlay] = useState(true);
  const [tourMode, setTourMode] = useState<TourModeKey>("prose");
  const [tourEdit, setTourEdit] = useState<"concise" | "explain">("concise");
  const [calibIdx, setCalibIdx] = useState(0);
  const [s0Phase, setS0Phase] = useState<"idle" | "listening" | "writing" | "pasted">("idle");
  const [s0Level, setS0Level] = useState(0.25);

  // Mic check state (Step 2)
  const [micLevel, setMicLevel] = useState(0);
  const [testText, setTestText] = useState("");
  const [dictationSucceeded, setDictationSucceeded] = useState(false);
  const [startingDaemon, setStartingDaemon] = useState(false);
  const tryBoxRef = useRef<HTMLTextAreaElement | null>(null);

  // Keep default selection aligned with detected GPU until user starts downloading
  useEffect(() => {
    if (step === "choose") {
      setChoice(hasGpu ? "ggml-large-v3-turbo-q5_0.bin" : "parakeet-tdt-0.6b-v3-int8");
    }
  }, [hasGpu]); // eslint-disable-line react-hooks/exhaustive-deps

  // Subscribe to real download progress events
  useEffect(() => {
    return b.onModelDownload((ev) => {
      if (choice !== "cloud" && ev.id === choice) {
        setDl(ev);
        if (ev.state === "error") {
          setDlError(ev.error ?? "Download failed.");
        } else {
          setDlError(null);
        }
      }
    });
  }, [b, choice]);

  // Tour auto-advance timer
  useEffect(() => {
    if (step !== "downloading" || !autoPlay) return;
    const t = window.setInterval(() => {
      setChapter((c) => (c + 1) % TOUR_CHAPTERS.length);
    }, 7000);
    return () => window.clearInterval(t);
  }, [step, autoPlay]);

  // Scene 0 mini-dictation loop
  useEffect(() => {
    if (step !== "downloading" || chapter !== 0) return;
    let alive = true;
    const timers: number[] = [];
    const runCycle = () => {
      if (!alive) return;
      setS0Phase("idle");
      timers.push(window.setTimeout(() => {
        if (!alive) return;
        setS0Phase("listening");
        const m = window.setInterval(() => {
          setS0Level(0.18 + Math.random() * 0.78);
        }, 95);
        timers.push(m);
        timers.push(window.setTimeout(() => {
          window.clearInterval(m);
          if (alive) setS0Phase("writing");
        }, 1600));
        timers.push(window.setTimeout(() => {
          if (alive) setS0Phase("pasted");
        }, 2300));
      }, 700));
    };
    runCycle();
    const loop = window.setInterval(runCycle, 5000);
    return () => {
      alive = false;
      window.clearInterval(loop);
      timers.forEach((id) => {
        window.clearTimeout(id);
        window.clearInterval(id);
      });
    };
  }, [step, chapter]);

  // Scene 1 mode auto-cycle
  useEffect(() => {
    if (step !== "downloading" || chapter !== 1 || !autoPlay) return;
    let idx = TOUR_MODE_ORDER.indexOf(tourMode);
    const t = window.setInterval(() => {
      idx = (idx + 1) % TOUR_MODE_ORDER.length;
      setTourMode(TOUR_MODE_ORDER[idx]);
    }, 2400);
    return () => window.clearInterval(t);
  }, [step, chapter, autoPlay]); // eslint-disable-line react-hooks/exhaustive-deps

  // Scene 2 calibration row highlight
  useEffect(() => {
    if (step !== "downloading" || chapter !== 2) return;
    const t = window.setInterval(() => {
      setCalibIdx((i) => (i + 1) % 3);
    }, 1900);
    return () => window.clearInterval(t);
  }, [step, chapter]);

  // Scene 3 rewrite vs explain toggle
  useEffect(() => {
    if (step !== "downloading" || chapter !== 3 || !autoPlay) return;
    const t = window.setInterval(() => {
      setTourEdit((e) => (e === "concise" ? "explain" : "concise"));
    }, 3200);
    return () => window.clearInterval(t);
  }, [step, chapter, autoPlay]);

  // Live microphone level stream on Step 2
  useEffect(() => {
    if (step !== "mic") return;
    return b.onLevel((lvl) => setMicLevel(lvl));
  }, [b, step]);

  const onnxAvailable = models.speech.onnxAvailable ?? true;

  const activateAndOpenMic = async (modelId: Exclude<ChoiceId, "cloud">) => {
    const meta = CHOICE_META[modelId];
    try {
      const latest = await b.models();
      await b.setModels({
        ...latest,
        speech: { ...latest.speech, provider: "local", chosen: meta.target },
      });
    } catch {
      // Best effort — user can still switch later in Models.
    }
    setStep("mic");
    if (!status.running) {
      setStartingDaemon(true);
      b.startVaak()
        .catch(() => {})
        .finally(() => setStartingDaemon(false));
    }
    requestAnimationFrame(() => tryBoxRef.current?.focus());
  };

  const startDownload = async (modelId: Exclude<ChoiceId, "cloud">) => {
    const existing = models.speech.options.find((o) => o.id === modelId);
    if (existing?.state === "ready") {
      await activateAndOpenMic(modelId);
      return;
    }

    const meta = CHOICE_META[modelId];
    setDlError(null);
    setDl({
      id: modelId,
      state: "downloading",
      pct: 0,
      doneMb: 0,
      totalMb: meta.sizeMb,
      stage: meta.isWhisper
        ? (hasGpu ? "Whisper CUDA engine" : "Whisper CPU engine")
        : meta.name,
    });
    setChapter(0);
    setAutoPlay(true);
    setStep("downloading");

    try {
      await b.downloadSpeechModel(modelId);
      setDl({
        id: modelId,
        state: "ready",
        pct: 100,
        doneMb: meta.sizeMb,
        totalMb: meta.sizeMb,
      });
    } catch (err) {
      setDlError(err instanceof Error ? err.message : String(err));
      setDl((prev) => ({
        id: modelId,
        state: "error",
        pct: prev?.pct ?? 0,
        doneMb: prev?.doneMb ?? 0,
        totalMb: meta.sizeMb,
        error: err instanceof Error ? err.message : String(err),
      }));
    }
  };

  const handleChooseNext = async () => {
    if (choice === "cloud") {
      onDone();
      onOpenProviders("models", "providers");
      return;
    }
    await startDownload(choice);
  };

  const handleCloseToTray = async () => {
    onDone();
    if (isTauri) {
      await invoke("close_window").catch(() => {});
    }
  };

  const activeMeta = choice !== "cloud" ? CHOICE_META[choice] : CHOICE_META[recommendedId];
  const dlReady = dl?.state === "ready";
  const dlPct = dlReady ? 100 : (dl?.pct ?? 0);
  const dlDone = dlReady ? activeMeta.sizeMb : (dl?.doneMb ?? 0);
  const dlTotal = dl?.totalMb || activeMeta.sizeMb;
  const dlLabel = dlReady
    ? activeMeta.name
    : (dl?.stage ? dl.stage.replace(/^Downloading\s+/i, "").replace(/…$/, "") : activeMeta.name);

  const curChapter = TOUR_CHAPTERS[chapter] ?? TOUR_CHAPTERS[0];
  const curMode = TOUR_MODES[tourMode];
  const micList = useMemo(
    () => micItems(devices ?? [], input?.device ?? "default"),
    [devices, input?.device],
  );

  const selectChapter = (idx: number) => {
    setAutoPlay(false);
    setChapter((idx + TOUR_CHAPTERS.length) % TOUR_CHAPTERS.length);
  };

  const pillPhase = startingDaemon || status.speech.state === "loading"
    ? "warming"
    : dictationSucceeded
      ? "done"
      : "ready";

  return (
    <div className="welcome-root">
      {step === "choose" && (
        <div className="onboard-wrap">
          <div className="onboard-top">
            <span className="step-chip">Step 1 of 2 · Speech model</span>
            <span className="ready-tag">
              <span className="status-dot-ok" aria-hidden />
              {hasGpu ? `${status.gpu?.name} detected` : "Processor mode (no NVIDIA GPU)"}
            </span>
          </div>

          <h1 className="page-title">Choose how vaak listens</h1>
          <p className="onboard-sub">
            Everything runs privately on this PC by default. You can switch, add, or delete any model later on the Models page.
          </p>

          <RadioGroup
            value={choice}
            onValueChange={(v) => setChoice(v as ChoiceId)}
            className="gap-0 border-y border-hairline"
          >
            <label
              className={`onboard-radio-row${choice === "ggml-large-v3-turbo-q5_0.bin" ? " is-selected" : ""}`}
            >
              <RadioGroupItem value="ggml-large-v3-turbo-q5_0.bin" />
              <div className="onboard-radio-copy">
                <span className="onboard-radio-title">
                  Whisper large-v3 turbo
                  <span className="hw-chip">{hasGpu ? "GPU" : "CPU · slower"}</span>
                  {hasGpu && <span className="hw-chip text-level">Recommended</span>}
                </span>
                <span className="row-sub">
                  Best all-round accuracy across 99 languages. Fast on NVIDIA graphics cards.
                </span>
              </div>
              <span className="onboard-radio-size">574 MB</span>
            </label>

            <label
              className={`onboard-radio-row${choice === "parakeet-tdt-0.6b-v3-int8" ? " is-selected" : ""}${!onnxAvailable ? " opacity-50 pointer-events-none" : ""}`}
            >
              <RadioGroupItem value="parakeet-tdt-0.6b-v3-int8" disabled={!onnxAvailable} />
              <div className="onboard-radio-copy">
                <span className="onboard-radio-title">
                  NVIDIA Parakeet v3
                  <span className="hw-chip">CPU · ONNX</span>
                  {!hasGpu && <span className="hw-chip text-level">Recommended</span>}
                </span>
                <span className="row-sub">
                  Very fast on any processor (keeps graphics memory free). Auto-detects 25 European languages.
                </span>
              </div>
              <span className="onboard-radio-size">670 MB</span>
            </label>

            <label
              className={`onboard-radio-row${choice === "indic-conformer-600m-int8" ? " is-selected" : ""}${!onnxAvailable ? " opacity-50 pointer-events-none" : ""}`}
            >
              <RadioGroupItem value="indic-conformer-600m-int8" disabled={!onnxAvailable} />
              <div className="onboard-radio-copy">
                <span className="onboard-radio-title">
                  AI4Bharat IndicConformer 600M
                  <span className="hw-chip">CPU · ONNX</span>
                </span>
                <span className="row-sub">
                  Offline recognition for all 22 official Indian languages (Hindi, Gujarati, Odia, Tamil &amp; more).
                </span>
              </div>
              <span className="onboard-radio-size">676 MB</span>
            </label>

            <label className={`onboard-radio-row${choice === "cloud" ? " is-selected" : ""}`}>
              <RadioGroupItem value="cloud" />
              <div className="onboard-radio-copy">
                <span className="onboard-radio-title">
                  Use a cloud API key instead
                  <span className="hw-chip text-cloud">Cloud</span>
                </span>
                <span className="row-sub">
                  No model download. Connect Sarvam AI, Groq, ElevenLabs, or OpenAI in Providers &amp; API keys.
                </span>
              </div>
              <span className="onboard-radio-size">0 MB</span>
            </label>
          </RadioGroup>

          <div className="onboard-foot">
            <Button variant="ghost" size="sm" onClick={onDone}>
              Skip to Settings
            </Button>
            <Button variant="primary" size="sm" onClick={handleChooseNext}>
              {choice === "cloud" ? "Open Providers & API keys" : "Download & continue"}
            </Button>
          </div>
        </div>
      )}

      {step === "downloading" && (
        <div className={`tour-shell${!autoPlay ? " paused-tour" : ""}`}>
          <aside className="tour-rail">
            <div className="tour-rail-head">
              <h2 className="tour-rail-title">While it downloads</h2>
              <p className="tour-rail-sub">Four quick essentials to get the most out of vaak.</p>
            </div>

            <div className="chapter-list" role="tablist" aria-label="Tour chapters">
              {TOUR_CHAPTERS.map((ch) => {
                const Icon = ch.icon;
                const active = chapter === ch.id;
                return (
                  <button
                    key={ch.id}
                    type="button"
                    role="tab"
                    aria-selected={active}
                    className={`chapter-btn${active ? " active" : ""}`}
                    onClick={() => selectChapter(ch.id)}
                  >
                    <span className="chapter-icon" aria-hidden>
                      <Icon className="size-[18px]" />
                    </span>
                    <span className="chapter-copy">
                      <span className="chapter-name">{ch.name}</span>
                      <span className="chapter-cue">{ch.cue}</span>
                    </span>
                    <span className="chapter-timer" />
                  </button>
                );
              })}
            </div>

            <div className="rail-dl">
              <div className="rail-dl-head">
                <span className="rail-dl-state">
                  {dlError ? (
                    <>
                      <TriangleAlert className="size-3.5 text-foreground" weight="bold" aria-hidden />
                      <span className="text-foreground">Download failed</span>
                    </>
                  ) : dlReady ? (
                    <>
                      <span className="status-dot-ok" aria-hidden />
                      <span className="text-foreground">Ready</span>
                    </>
                  ) : (
                    <>
                      <span className="tally-lamp-warm" aria-hidden />
                      <span>Downloading</span>
                    </>
                  )}
                </span>
                {dlError && choice !== "cloud" && (
                  <button
                    type="button"
                    className="rail-dl-link"
                    onClick={() => startDownload(choice)}
                  >
                    Retry
                  </button>
                )}
              </div>
              <div className="rail-dl-name" title={dlError ?? dlLabel}>
                {dlError ?? dlLabel}
              </div>
              <div className="onboard-progress">
                <div
                  className={`onboard-progress-fill${!dlReady && !dlError ? " sweeping" : ""}${dlReady ? " is-done" : ""}`}
                  style={{ width: `${dlPct}%` }}
                />
              </div>
              <div className="rail-dl-meta font-mono">
                <span>{dlPct}% · {dlDone}/{dlTotal} MB</span>
              </div>
            </div>
          </aside>

          <section className="tour-main">
            <div className="tour-header">
              <div className="tour-eyebrow">{curChapter.eyebrow}</div>
              <h1 className="tour-h">{curChapter.title}</h1>
              <p className="tour-p">{curChapter.body}</p>
            </div>

            <div className="studio-canvas">
              {/* Scene 0: Talk anywhere */}
              <div className={`slide-scene${chapter === 0 ? " active" : ""}`}>
                <div className="mini-win">
                  <div className="mini-bar">
                    <div className="mini-dots"><span /><span /><span /></div>
                    <span>Notes · Product update</span>
                    <span className="font-mono text-[10.5px]">PROSE</span>
                  </div>
                  <div className="mini-body flex flex-col justify-center min-h-[118px]">
                    <div className="text-xs text-subtle-foreground mb-1.5">Release checklist</div>
                    <div className="s0-input-line">
                      {s0Phase === "pasted" ? (
                        <>
                          <span>Let’s ship the alpha installer right after lunch today.</span>
                          <span className="s0-caret ml-0.5" />
                        </>
                      ) : (
                        <>
                          <span className="s0-caret" />
                          <span className="s0-placeholder">Click anywhere and hold Right Alt…</span>
                        </>
                      )}
                    </div>
                  </div>
                </div>

                <div className="canvas-dock">
                  <span
                    className="key-chip h-[30px] px-3 text-[12.5px]"
                    data-pressed={s0Phase === "listening" ? "" : undefined}
                  >
                    Right Alt
                  </span>
                  <Pill
                    variant={direction}
                    phase={
                      s0Phase === "listening"
                        ? "listening"
                        : s0Phase === "writing"
                          ? "processing"
                          : s0Phase === "pasted"
                            ? "done"
                            : "ready"
                    }
                    level={s0Level}
                    mode="PROSE"
                    words={9}
                  />
                </div>

                <div className="canvas-legend">
                  <span className="legend-pair"><span className="key-chip">Right Alt</span> <span className="key-gesture">hold to talk</span></span>
                  <span className="legend-pair"><span className="key-chip">Right Alt ×2</span> <span className="key-gesture">hands-free</span></span>
                  <span className="legend-pair"><span className="key-chip">Esc</span> <span className="key-gesture">cancel</span></span>
                </div>
              </div>

              {/* Scene 1: Smart modes */}
              <div className={`slide-scene${chapter === 1 ? " active" : ""}`}>
                <div className="scene-switcher">
                  {TOUR_MODE_ORDER.map((k) => (
                    <button
                      key={k}
                      type="button"
                      className={`scene-tab${tourMode === k ? " active" : ""}`}
                      onClick={() => {
                        setAutoPlay(false);
                        setTourMode(k);
                      }}
                    >
                      {TOUR_MODES[k].chip}
                    </button>
                  ))}
                </div>

                <div className="mini-win">
                  <div className="mini-bar">
                    <div className="mini-dots"><span /><span /><span /></div>
                    <span>{curMode.title}</span>
                    <span className="hw-chip h-[18px] text-[10.5px]">{curMode.safety}</span>
                  </div>
                  <div className="mini-body min-h-[142px] py-3 px-4">
                    <div className="mode-io">
                      <div className="mode-heard">
                        <span className="hw-chip h-[18px] text-[10.5px]">You say</span>
                        <span className="italic">{curMode.heard}</span>
                      </div>
                      <div className={`mode-written whitespace-pre-line${curMode.code ? " font-mono text-[12.5px]" : ""}`}>
                        {curMode.written}
                      </div>
                    </div>
                  </div>
                </div>

                <div className="canvas-dock">
                  <Pill
                    variant={direction}
                    phase="ready"
                    target={curMode.pillApp.toLowerCase()}
                    mode={curMode.pillMode}
                  />
                </div>
              </div>

              {/* Scene 2: Your dictionary */}
              <div className={`slide-scene${chapter === 2 ? " active" : ""}`}>
                <div className="calib-list">
                  <div className={`calib-row${calibIdx === 0 ? " hl" : ""}`}>
                    <span>“meet me in <span className="strike-word">Kora Mangala</span>”</span>
                    <span className="text-subtle-foreground">→</span>
                    <span>“meet me in <span className="fixed-word">Koramangala</span>”</span>
                  </div>
                  <div className={`calib-row${calibIdx === 1 ? " hl" : ""}`}>
                    <span>“check <span className="strike-word">herder</span> in <span className="strike-word">tea mux</span>”</span>
                    <span className="text-subtle-foreground">→</span>
                    <span>“check <span className="fixed-word">herdr</span> in <span className="fixed-word">tmux</span>”</span>
                  </div>
                  <div className={`calib-row${calibIdx === 2 ? " hl" : ""}`}>
                    <span>“open <span className="strike-word">varc</span> settings”</span>
                    <span className="text-subtle-foreground">→</span>
                    <span>“open <span className="fixed-word">vaak</span> settings”</span>
                  </div>
                </div>

                <div className="calib-strip">
                  <div className="flex items-center gap-2.5">
                    <span className="wave-bars" aria-hidden><span /><span /><span /><span /><span /></span>
                    <span><strong>Voice-Calibrated Dictionary</strong> · record a 2s sample once</span>
                  </div>
                  <span className="hw-chip text-level">Runs before clean-up</span>
                </div>
              </div>

              {/* Scene 3: Voice editing */}
              <div className={`slide-scene${chapter === 3 ? " active" : ""}`}>
                <div className="scene-switcher">
                  <button
                    type="button"
                    className={`scene-tab${tourEdit === "concise" ? " active" : ""}`}
                    onClick={() => {
                      setAutoPlay(false);
                      setTourEdit("concise");
                    }}
                  >
                    “make this concise”
                  </button>
                  <button
                    type="button"
                    className={`scene-tab${tourEdit === "explain" ? " active" : ""}`}
                    onClick={() => {
                      setAutoPlay(false);
                      setTourEdit("explain");
                    }}
                  >
                    “explain this”
                  </button>
                </div>

                <div className="mini-win">
                  <div className="mini-bar">
                    <div className="mini-dots"><span /><span /><span /></div>
                    <span>{tourEdit === "concise" ? "Pull Request #13 · Comment" : "VS Code · daemon.rs"}</span>
                    <span className="hw-chip h-[18px] text-[10.5px] text-level">
                      {tourEdit === "concise" ? "Replaced in place" : "Floating answer card"}
                    </span>
                  </div>
                  <div className="mini-body min-h-[178px] py-3.5 px-4 flex flex-col justify-center">
                    {tourEdit === "concise" ? (
                      <div>
                        <div className="text-[11.5px] text-subtle-foreground mb-1.5">Selected text:</div>
                        <div className="mb-3">
                          <span className="edit-selection">
                            I just wanted to follow up to see if you had a chance to look at the PR yet.
                          </span>
                        </div>
                        <div className="text-[11.5px] text-subtle-foreground mb-1.5">
                          After holding Right Alt &amp; saying “make this concise”:
                        </div>
                        <div>
                          <span className="edit-replaced">Have you had a chance to review the PR?</span>
                        </div>
                      </div>
                    ) : (
                      <div>
                        <div className="text-[11.5px] text-subtle-foreground mb-1.5">Highlighted in VS Code:</div>
                        <div className="font-mono text-[12.5px]">
                          <span className="edit-selection">Arc::new(RwLock::new(state))</span>
                        </div>
                        <div className="explain-popup-mini">
                          <div className="explain-popup-mini-head">
                            <span>vaak · Explain</span>
                            <span className="font-mono">Esc to close</span>
                          </div>
                          Shares mutable state safely across threads: multiple readers can read at once, while writers get exclusive access.
                        </div>
                      </div>
                    )}
                  </div>
                </div>

                <div className="canvas-legend pt-2">
                  <span className="legend-pair"><span className="status-dot-ok" aria-hidden />This PC (local model or Ollama)</span>
                  <span className="legend-pair">
                    <span className="status-dot-cloud" aria-hidden />
                    <span className="text-cloud">Cloud</span> (OpenRouter, Groq, OpenAI &amp; more)
                  </span>
                </div>
              </div>
            </div>

            <div className="tour-foot">
              <Button variant="ghost" size="sm" onClick={() => setStep("choose")}>
                <ArrowLeft className="size-3.5" weight="bold" />
                Pick another model
              </Button>
              <div className="flex items-center gap-2">
                <Button
                  variant="outline"
                  size="icon-sm"
                  aria-label="Previous chapter"
                  onClick={() => selectChapter(chapter - 1)}
                >
                  <ArrowLeft className="size-3.5" weight="bold" />
                </Button>
                <Button
                  variant="outline"
                  size="icon-sm"
                  aria-label="Next chapter"
                  onClick={() => selectChapter(chapter + 1)}
                >
                  <ArrowRight className="size-3.5" weight="bold" />
                </Button>
                <Button
                  variant="primary"
                  size="sm"
                  disabled={!dlReady}
                  onClick={() => choice !== "cloud" && activateAndOpenMic(choice)}
                >
                  {dlReady ? "Continue to mic check" : "Waiting for download…"}
                  {dlReady && <ArrowRight className="size-3.5" weight="bold" />}
                </Button>
              </div>
            </div>
          </section>
        </div>
      )}

      {step === "mic" && (
        <div className="onboard-wrap">
          <div className="onboard-top">
            <span className="step-chip">Step 2 of 2 · Try your first dictation</span>
            <span className="ready-tag">
              <span className="status-dot-ok" aria-hidden />
              {activeMeta.name} ready
            </span>
          </div>

          <h1 className="page-title">Say your first sentence</h1>
          <p className="onboard-sub">
            Click the line below, hold <KeyChips keys={HOTKEYS.dictate.keys} />, speak, and let go.
          </p>

          <div className="onboard-stage">
            <div className="onboard-mic-strip">
              <div className="min-w-0 flex flex-col gap-0.5">
                <span className="row-title flex items-center gap-2">
                  <span className="status-dot-ok" aria-hidden />
                  Microphone
                  <span className="mini-level ml-1">
                    <span style={{ transform: `scaleX(${Math.max(0.06, Math.min(1, micLevel)).toFixed(2)})` }} />
                  </span>
                </span>
                <span className="row-sub">Speak normally to confirm the green bar moves. Switch devices if needed.</span>
              </div>
              {input && (
                <Choice
                  label="Microphone"
                  width={220}
                  value={input.device}
                  items={micList}
                  onChange={(v) => b.setInput("device", v)}
                />
              )}
            </div>

            <textarea
              ref={tryBoxRef}
              value={testText}
              onChange={(e) => {
                setTestText(e.target.value);
                if (e.target.value.trim().length > 0) {
                  setDictationSucceeded(true);
                }
              }}
              className="onboard-landing-box"
              placeholder="Your real dictation lands right here…"
            />

            <div className="flex justify-center pt-1">
              <Pill
                variant={direction}
                phase={pillPhase}
                level={micLevel}
                message={startingDaemon ? "Starting vaak…" : undefined}
                target="settings"
                mode="PROSE"
                words={testText.trim() ? testText.trim().split(/\s+/).length : 0}
              />
            </div>
          </div>

          <div className={`ready-callout${dictationSucceeded ? " visible" : ""}`} aria-live="polite">
            <span className="ready-callout-check" aria-hidden>
              <Check className="size-3.5" weight="bold" />
            </span>
            <div className="min-w-0 flex flex-col gap-0.5">
              <span className="text-[13px] font-medium text-foreground">
                You’re all set. vaak is running in your system tray.
              </span>
              <span className="row-sub">
                Hold Right Alt in any app to dictate, or explore Settings to customize modes, dictionary, and clean-up.
              </span>
            </div>
          </div>

          <div className="onboard-foot">
            <Button variant="ghost" size="sm" onClick={() => setStep("choose")}>
              <ArrowLeft className="size-3.5" weight="bold" />
              Back
            </Button>
            <div className="flex items-center gap-2">
              {dictationSucceeded && (
                <Button variant="outline" size="sm" onClick={onDone}>
                  Explore Settings
                </Button>
              )}
              <Button
                variant="primary"
                size="sm"
                onClick={dictationSucceeded ? handleCloseToTray : onDone}
              >
                {dictationSucceeded ? "Done, start using vaak" : "Skip to Settings"}
              </Button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
