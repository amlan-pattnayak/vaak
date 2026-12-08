import { useCallback, useEffect, useRef, useState } from "react";
import {
  BookOpen,
  Check,
  Copy,
  FileCode2,
  FileText,
  Mail,
  Mic,
  MousePointerClick,
  RotateCcw,
  Sparkles,
  Terminal,
} from "./icons";

type SceneId = "dictation" | "concise" | "explain" | "terminal" | "nvim";
type PillPhase = "idle" | "listening" | "processing" | "done";

type Scene = {
  id: SceneId;
  tabLabel: string;
  group: "Everyday" | "Developer";
  icon: typeof Mail;
  windowTitle: string;
  targetBadge: string;
  modeBadge: string;
  spokenRaw: string;
  finalText: string;
  latencyMs: number;
  method: string;
  hint: string;
};

const SCENES: Scene[] = [
  {
    id: "dictation",
    tabLabel: "Normal Dictation",
    group: "Everyday",
    icon: FileText,
    windowTitle: "Notes — Daily standup & errands",
    targetBadge: "Win · Notes",
    modeBadge: "PROSE",
    spokenRaw:
      "“um, let’s meet near Koramangala around four thirty today, uh, and bring the updated launch notes”",
    finalText:
      "Let’s meet near Koramangala around 4:30 today and bring the updated launch notes.",
    latencyMs: 430,
    method: "pure Whisper + Tier-0",
    hint: "Everyday dictation: fillers stripped & Koramangala calibrated cleanly — zero LLM rewriting.",
  },
  {
    id: "concise",
    tabLabel: "Gmail · Make Concise",
    group: "Everyday",
    icon: Mail,
    windowTitle: "Gmail — Reply to Ananya",
    targetBadge: "Win · Gmail",
    modeBadge: "EDIT",
    spokenRaw: "“make this concise”",
    finalText:
      "Hi Ananya — we moved the Koramangala release to Thursday so QA can finish regression checks. Happy to share the staging link earlier if you need it.",
    latencyMs: 520,
    method: "selection replace",
    hint: "Highlighted a rambling draft and said “make this concise” — replaced in place.",
  },
  {
    id: "explain",
    tabLabel: "Docs · Explain This",
    group: "Everyday",
    icon: BookOpen,
    windowTitle: "Chrome — Local Inference Architecture",
    targetBadge: "Win · Chrome",
    modeBadge: "EDIT",
    spokenRaw: "“explain this”",
    finalText:
      "Your microphone audio is converted to 16 kHz locally and transcribed on your own GPU (~450 ms). Nothing is uploaded unless you explicitly turn on a BYOK cloud provider.",
    latencyMs: 540,
    method: "frameless popup + clipboard",
    hint: "Highlighted dense text in the browser and said “explain this” — opens a draggable Tally popup.",
  },
  {
    id: "terminal",
    tabLabel: "Terminal · OS Aware",
    group: "Developer",
    icon: Terminal,
    windowTitle: "Rex — Split Workspace (WSL2 + PowerShell)",
    targetBadge: "WSL · herdr · agy",
    modeBadge: "AGENT",
    spokenRaw: "“refactor the WASAPI audio watchdog in audio.rs to reopen after silent stalls”",
    finalText: "Refactor the WASAPI audio watchdog in audio.rs to reopen after silent stalls.",
    latencyMs: 438,
    method: "WSL2 bridge · git-primed",
    hint: "Click either terminal pane below — vaak detects the focused OS & shell and pastes only there.",
  },
  {
    id: "nvim",
    tabLabel: "Neovim · RPC",
    group: "Developer",
    icon: FileCode2,
    windowTitle: "Neovim — crates/vaak-core/src/pipeline.rs",
    targetBadge: "WSL · nvim · INSERT",
    modeBadge: "AGENT",
    spokenRaw: "“add a unit test verifying never auto execute stays true for shell translate”",
    finalText: "// Add a unit test verifying never_auto_execute stays true for shell-translate.",
    latencyMs: 445,
    method: "nvim_paste · 1 undo step",
    hint: "Injects directly over MessagePack-RPC — respects Normal vs. Insert mode with atomic undo.",
  },
];

const PS_OUTPUT = "git log --oneline -n 10   # staged only · never auto-executes";

export function InteractivePillDemo({
  onEnergyChange,
}: {
  onEnergyChange?: (level: number) => void;
}) {
  const [sceneId, setSceneId] = useState<SceneId>("dictation");
  const [focusedPane, setFocusedPane] = useState<"wsl" | "ps">("wsl");
  const [phase, setPhase] = useState<PillPhase>("idle");
  const [level, setLevel] = useState(0);
  const [peak, setPeak] = useState(0);

  // Per-scene & per-pane independent outputs so switching panes never leaks text across panes
  const [sceneOutputs, setSceneOutputs] = useState<Record<Exclude<SceneId, "terminal">, string>>({
    dictation: "",
    concise: "",
    explain: "",
    nvim: "",
  });
  const [paneOutputs, setPaneOutputs] = useState<{ wsl: string; ps: string }>({
    wsl: "",
    ps: "",
  });

  const timers = useRef<number[]>([]);
  const rafRef = useRef<number>(0);
  const listeningRef = useRef(false);

  const scene = SCENES.find((s) => s.id === sceneId) ?? SCENES[0];
  const activeBadge =
    scene.id === "terminal"
      ? focusedPane === "wsl"
        ? "WSL · herdr · agy"
        : "Win · rex"
      : scene.targetBadge;
  const activeMode =
    scene.id === "terminal"
      ? focusedPane === "wsl"
        ? "AGENT"
        : "SHELL"
      : scene.modeBadge;

  const hasCurrentOutput =
    scene.id === "terminal"
      ? Boolean(paneOutputs[focusedPane])
      : Boolean(sceneOutputs[scene.id]);

  const clearTimers = () => {
    timers.current.forEach((t) => window.clearTimeout(t));
    timers.current = [];
  };

  const commitOutput = useCallback(
    (targetScene: SceneId, targetPane: "wsl" | "ps") => {
      if (targetScene === "terminal") {
        setPaneOutputs((prev) => ({
          ...prev,
          [targetPane]:
            targetPane === "wsl"
              ? SCENES.find((s) => s.id === "terminal")!.finalText
              : PS_OUTPUT,
        }));
      } else {
        const text = SCENES.find((s) => s.id === targetScene)!.finalText;
        setSceneOutputs((prev) => ({ ...prev, [targetScene]: text }));
      }
    },
    []
  );

  const resetCurrentScene = useCallback(() => {
    clearTimers();
    listeningRef.current = false;
    setPhase("idle");
    if (sceneId === "terminal") {
      setPaneOutputs({ wsl: "", ps: "" });
    } else {
      setSceneOutputs((prev) => ({ ...prev, [sceneId]: "" }));
    }
  }, [sceneId]);

  // 60fps broadcast-ballistics meter while listening
  useEffect(() => {
    if (phase !== "listening") {
      cancelAnimationFrame(rafRef.current);
      setLevel(0);
      setPeak(0);
      onEnergyChange?.(0.2);
      return;
    }

    let lvl = 0.08;
    let pk = 0.1;
    let hold = 0;
    let last = performance.now();

    const tick = (now: number) => {
      const dt = Math.min((now - last) / 1000, 0.05);
      last = now;
      const t = now / 1000;
      const speechEnvelope =
        0.24 +
        Math.abs(Math.sin(t * 5.2)) * 0.42 +
        Math.abs(Math.sin(t * 11.7 + 1.2)) * 0.24;
      const tau = speechEnvelope > lvl ? 0.015 : 0.28;
      lvl += (speechEnvelope - lvl) * Math.min(1, dt / tau);
      if (lvl >= pk) {
        pk = lvl;
        hold = 0;
      } else {
        hold += dt;
        if (hold > 0.55) pk = Math.max(lvl, pk - dt * 0.85);
      }
      setLevel(lvl);
      setPeak(pk);
      onEnergyChange?.(0.32 + lvl * 0.85);
      rafRef.current = requestAnimationFrame(tick);
    };

    rafRef.current = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(rafRef.current);
  }, [phase, onEnergyChange]);

  const startHold = useCallback(() => {
    if (listeningRef.current) return;
    clearTimers();
    listeningRef.current = true;
    setPhase("listening");
  }, []);

  const stopHold = useCallback(() => {
    if (!listeningRef.current) return;
    listeningRef.current = false;
    const snapScene = sceneId;
    const snapPane = focusedPane;
    setPhase("processing");
    const t1 = window.setTimeout(() => {
      commitOutput(snapScene, snapPane);
      setPhase("done");
      const t2 = window.setTimeout(() => setPhase("idle"), 2400);
      timers.current.push(t2);
    }, 450);
    timers.current.push(t1);
  }, [sceneId, focusedPane, commitOutput]);

  // One-click full demo cycle (also works as Replay if already pasted)
  const runQuickDemo = useCallback(() => {
    clearTimers();
    listeningRef.current = false;
    const snapScene = sceneId;
    const snapPane = focusedPane;

    // Clear only the active target before replaying so the transition is visible
    if (snapScene === "terminal") {
      setPaneOutputs((prev) => ({ ...prev, [snapPane]: "" }));
    } else {
      setSceneOutputs((prev) => ({ ...prev, [snapScene]: "" }));
    }

    setPhase("listening");
    const t1 = window.setTimeout(() => {
      setPhase("processing");
      const t2 = window.setTimeout(() => {
        commitOutput(snapScene, snapPane);
        setPhase("done");
        const t3 = window.setTimeout(() => setPhase("idle"), 2400);
        timers.current.push(t3);
      }, 440);
      timers.current.push(t2);
    }, 1350);
    timers.current.push(t1);
  }, [sceneId, focusedPane, commitOutput]);

  // Hold Space anywhere (outside inputs/buttons) to dictate live
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.code !== "Space" || e.repeat) return;
      const tag = (e.target as HTMLElement | null)?.tagName;
      if (tag === "INPUT" || tag === "TEXTAREA" || tag === "BUTTON") return;
      e.preventDefault();
      startHold();
    };
    const onKeyUp = (e: KeyboardEvent) => {
      if (e.code !== "Space") return;
      if (listeningRef.current) {
        e.preventDefault();
        stopHold();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    window.addEventListener("keyup", onKeyUp);
    return () => {
      window.removeEventListener("keydown", onKeyDown);
      window.removeEventListener("keyup", onKeyUp);
    };
  }, [startHold, stopHold]);

  const switchScene = (id: SceneId) => {
    clearTimers();
    listeningRef.current = false;
    setSceneId(id);
    setPhase("idle");
  };

  return (
    <div className="mx-auto w-full max-w-[1000px]">
      {/* Scene Switcher */}
      <div className="mb-5 flex flex-wrap items-center justify-center gap-2">
        {SCENES.map((s) => {
          const Icon = s.icon;
          const active = s.id === sceneId;
          return (
            <button
              key={s.id}
              type="button"
              onClick={() => switchScene(s.id)}
              className={`inline-flex items-center gap-2 rounded-full border px-3.5 py-1.5 text-[13px] font-medium transition-all ${
                active
                  ? "border-[#131417] bg-[#131417] text-white shadow-sm"
                  : "border-[#dfdCD2] bg-white/90 text-[#4a4e57] hover:border-[#bab6a9] hover:text-[#131417]"
              }`}
            >
              <Icon className="h-3.5 w-3.5" weight="bold" />
              <span>{s.tabLabel}</span>
              <span
                className={`rounded-full px-1.5 py-0.5 text-[10px] font-semibold uppercase tracking-wide ${
                  active ? "bg-white/15 text-white/90" : "bg-[#f2f0e8] text-[#6d717a]"
                }`}
              >
                {s.group}
              </span>
            </button>
          );
        })}
      </div>

      {/* Studio Desktop Backdrop (Aqua-inspired elevated OS canvas) */}
      <div className="relative rounded-[26px] border border-[#dfdcd2] bg-gradient-to-b from-[#ebe8df] via-[#e4e0d5] to-[#dad5c8] p-3 shadow-[0_30px_80px_-28px_rgba(19,20,23,0.22)] sm:p-5">
        {/* Subtle decorative wallpaper light sheen */}
        <div
          aria-hidden="true"
          className="pointer-events-none absolute inset-0 rounded-[26px] opacity-60"
          style={{
            backgroundImage:
              "radial-gradient(circle at 18% 18%, rgba(255,255,255,0.75), transparent 46%), radial-gradient(circle at 84% 82%, rgba(60,203,107,0.12), transparent 48%)",
          }}
        />

        {/* Application Window — STRICT FIXED HEIGHT so containers never jump */}
        <div className="relative overflow-hidden rounded-[18px] border border-black/8 bg-white shadow-[0_12px_36px_rgba(19,20,23,0.1)]">
          {/* Window Chrome */}
          <div className="flex items-center justify-between border-b border-[#eceae2] bg-[#f8f7f2] px-4 py-2.5 text-[12px] text-[#676b74]">
            <div className="flex items-center gap-2">
              <div className="flex items-center gap-1.5">
                <span className="h-2.5 w-2.5 rounded-full bg-[#e2dfd6]" />
                <span className="h-2.5 w-2.5 rounded-full bg-[#e2dfd6]" />
                <span className="h-2.5 w-2.5 rounded-full bg-[#e2dfd6]" />
              </div>
              <span className="ml-1.5 font-medium text-[#3e424b]">{scene.windowTitle}</span>
            </div>
            <div className="flex items-center gap-2">
              <span className="hidden rounded-md bg-white px-2 py-0.5 font-mono-code text-[11px] text-[#555962] ring-1 ring-[#e6e4dc] sm:inline">
                {scene.latencyMs} ms · {scene.method}
              </span>
              <button
                type="button"
                onClick={resetCurrentScene}
                disabled={!hasCurrentOutput && phase === "idle"}
                title="Reset this demo scene"
                className="inline-flex items-center gap-1 rounded-md border border-[#e3e0d6] bg-white px-2 py-0.5 text-[11.5px] font-medium text-[#4a4e57] transition hover:border-[#c4c0b4] hover:text-[#131417] disabled:cursor-default disabled:opacity-40"
              >
                <RotateCcw className="h-3 w-3" weight="bold" />
                <span>Reset</span>
              </button>
            </div>
          </div>

          {/* Fixed-height Window Body (340px mobile / 356px desktop — zero vertical shift ever) */}
          <div className="relative h-[356px] overflow-hidden p-6 pb-20 sm:px-8 sm:pt-7">
            {/* 1. NORMAL DICTATION */}
            {scene.id === "dictation" && (
              <div className="mx-auto flex h-full max-w-[680px] flex-col justify-between">
                <div className="space-y-4">
                  <div className="flex items-center justify-between border-b border-[#efede6] pb-2.5 font-mono-code text-[11px] uppercase tracking-wider text-[#848892]">
                    <span>Everyday Dictation · Pure Whisper + Tier-0</span>
                    <span>Fillers removed automatically</span>
                  </div>
                  <p className="text-[14px] text-[#7a7e88]">
                    Spoken: <span className="italic">{scene.spokenRaw}</span>
                  </p>
                  <div className="h-[116px] overflow-hidden rounded-xl border border-[#eceae2] bg-[#faf9f5] p-5 text-[15.5px] leading-[1.65] text-[#131417]">
                    {sceneOutputs.dictation ? (
                      <p className="text-[15.5px] font-medium leading-[1.65] text-[#131417]">
                        {sceneOutputs.dictation}
                      </p>
                    ) : (
                      <div className="flex items-start gap-2 text-[15px] leading-[1.65] text-[#8a8e98]">
                        <span className="mt-1 inline-block h-4 w-[2px] shrink-0 animate-pulse bg-[#131417]" />
                        <span>
                          Hold{" "}
                          <kbd className="rounded border border-[#dcdad0] bg-white px-1.5 py-0.5 font-mono-code text-xs text-[#131417]">
                            Space
                          </kbd>{" "}
                          or click <strong>Simulate dictation</strong> below to dictate cleanly into
                          any note, doc, or message…
                        </span>
                      </div>
                    )}
                  </div>
                </div>
              </div>
            )}

            {/* 2. GMAIL · MAKE CONCISE (Ananya, no mixed-up Explain button) */}
            {scene.id === "concise" && (
              <div className="mx-auto max-w-[680px] space-y-4">
                <div className="flex items-center justify-between border-b border-[#efede6] pb-2.5 text-[12.5px] text-[#6d717a]">
                  <span>
                    To: <strong className="font-medium text-[#131417]">Ananya Rao</strong>{" "}
                    &lt;ananya@company.com&gt; · Subject: Koramangala release update
                  </span>
                  <span className="font-mono-code text-[11px] text-[#1f8441]">
                    Voice command: “make this concise”
                  </span>
                </div>
                <div className="h-[168px] overflow-hidden pt-1">
                  {sceneOutputs.concise ? (
                    <div className="space-y-2.5">
                      <p className="text-[15.5px] font-medium leading-[1.7] text-[#131417]">
                        {sceneOutputs.concise}
                      </p>
                      <p className="font-mono-code text-[11.5px] text-[#1f8441]">
                        ✓ Replaced highlighted 46-word draft with 27-word crisp reply
                      </p>
                    </div>
                  ) : (
                    <p className="text-[15.5px] leading-[1.7] text-[#3d414a]">
                      <mark className="rounded bg-[#fff1b8] px-1 py-0.5 text-[#131417]">
                        Hey Ananya, so basically I just wanted to quickly reach out and let you know
                        that we ended up moving the Koramangala release out to Thursday because QA
                        still needs a little more time to finish up the regression checks, and
                        please let me know if you happen to need the staging link any earlier than
                        that.
                      </mark>
                    </p>
                  )}
                </div>
              </div>
            )}

            {/* 3. DOCS / BROWSER · EXPLAIN THIS */}
            {scene.id === "explain" && (
              <div className="relative mx-auto max-w-[720px] space-y-3.5">
                <div className="flex items-center justify-between border-b border-[#efede6] pb-2.5 text-[12px] text-[#6d717a]">
                  <span className="font-mono-code">docs.vaak.dev/architecture#pipeline</span>
                  <span className="font-mono-code text-[11px] text-[#1f8441]">
                    Voice command: “explain this”
                  </span>
                </div>
                <p className="text-[14.5px] leading-[1.75] text-[#4c505a]">
                  <mark className="rounded bg-[#dceeff] px-1 py-0.5 text-[#131417]">
                    Shared-mode WASAPI captures 48 kHz frames and anti-aliased decimation outputs
                    16 kHz mono PCM to a local CUDA Whisper sidecar; optional LLM transforms invoke
                    local Vulkan llama.cpp, Ollama, or user-configured BYOK endpoints strictly on
                    demand.
                  </mark>
                </p>

                {/* Frameless Tally Explain Popup — overlays smoothly inside fixed height */}
                <div
                  className={`ml-auto mt-3 max-w-[460px] rounded-xl border border-white/12 bg-[#141518] p-4 text-left text-[#eeeff1] shadow-[0_18px_42px_rgba(0,0,0,0.28)] transition-all duration-300 ${
                    sceneOutputs.explain
                      ? "translate-y-0 opacity-100"
                      : "pointer-events-none translate-y-2 opacity-0"
                  }`}
                >
                  <div className="mb-2 flex items-center justify-between">
                    <span className="inline-flex items-center gap-2 text-[12px] font-medium text-[#b5b8c2]">
                      <Sparkles className="h-3.5 w-3.5 text-[#3ccb6b]" weight="bold" />
                      Explain this · Always-on-top popup
                    </span>
                    <span className="inline-flex items-center gap-1 rounded bg-white/10 px-2 py-0.5 font-mono-code text-[10.5px] text-[#eeeff1]">
                      <Copy className="h-3 w-3" weight="bold" /> Copied
                    </span>
                  </div>
                  <p className="text-[13.5px] leading-relaxed text-[#dcdfe6]">
                    {sceneOutputs.explain}
                  </p>
                </div>
              </div>
            )}

            {/* 4. TERMINAL · OS AWARE (Split WSL2 + Windows PowerShell with independent per-pane paste) */}
            {scene.id === "terminal" && (
              <div className="flex h-full flex-col">
                <div className="mb-3 flex items-center justify-between text-[12px] text-[#5c606a]">
                  <span className="inline-flex items-center gap-1.5 font-medium text-[#131417]">
                    <MousePointerClick className="h-3.5 w-3.5 text-[#1f8441]" weight="bold" />
                    Click either pane to switch focus — vaak only pastes into the focused pane
                  </span>
                  <span className="hidden font-mono-code text-[11px] text-[#7a7e88] sm:inline">
                    Focused: {focusedPane === "wsl" ? "WSL2 Linux" : "Windows PowerShell"}
                  </span>
                </div>

                <div className="grid flex-1 gap-3.5 md:grid-cols-2">
                  {/* Left Pane: WSL2 */}
                  <button
                    type="button"
                    onClick={() => setFocusedPane("wsl")}
                    className={`group flex flex-col justify-between rounded-xl border p-4 text-left font-mono-code text-[12.5px] transition-all ${
                      focusedPane === "wsl"
                        ? "border-[#3ccb6b] bg-[#121418] text-[#eeeff1] shadow-[0_8px_24px_rgba(18,20,24,0.22)] ring-2 ring-[#3ccb6b]/25"
                        : "border-[#d8d5ca] bg-[#22252c] text-[#aeb3be] opacity-85 hover:border-[#8c919e] hover:opacity-100"
                    }`}
                  >
                    <div className="w-full space-y-2.5">
                      <div className="flex items-center justify-between border-b border-white/10 pb-2 text-[11px]">
                        <span className="inline-flex items-center gap-1.5 font-semibold text-[#3ccb6b]">
                          <span className="h-2 w-2 rounded-full bg-[#3ccb6b]" />
                          WSL2 · herdr · agy
                        </span>
                        <span
                          className={`rounded-full px-2 py-0.5 text-[10px] font-semibold uppercase tracking-wide ${
                            focusedPane === "wsl"
                              ? "bg-[#3ccb6b]/20 text-[#3ccb6b]"
                              : "bg-white/10 text-[#d0d4dd] group-hover:bg-white/20"
                          }`}
                        >
                          {focusedPane === "wsl" ? "Focused" : "Click to focus"}
                        </span>
                      </div>
                      <div className="text-[11px] text-[#838894]">
                        ~/projects/vaak (main) · git primed: audio.rs
                      </div>
                      <div className="min-h-[64px] text-[12.5px] leading-relaxed">
                        <span className="text-[#3ccb6b]">❯</span>{" "}
                        {paneOutputs.wsl ? (
                          <span className="text-white">{paneOutputs.wsl}</span>
                        ) : (
                          <span className="text-[#8a8f9c]">
                            {focusedPane === "wsl"
                              ? "Ready — simulate dictation to paste into WSL2 agent…"
                              : "Empty — focus this pane and dictate to paste here."}
                          </span>
                        )}
                      </div>
                    </div>
                  </button>

                  {/* Right Pane: Windows PowerShell */}
                  <button
                    type="button"
                    onClick={() => setFocusedPane("ps")}
                    className={`group flex flex-col justify-between rounded-xl border p-4 text-left font-mono-code text-[12.5px] transition-all ${
                      focusedPane === "ps"
                        ? "border-[#e69d2c] bg-[#121418] text-[#eeeff1] shadow-[0_8px_24px_rgba(18,20,24,0.22)] ring-2 ring-[#e69d2c]/25"
                        : "border-[#d8d5ca] bg-[#22252c] text-[#aeb3be] opacity-85 hover:border-[#8c919e] hover:opacity-100"
                    }`}
                  >
                    <div className="w-full space-y-2.5">
                      <div className="flex items-center justify-between border-b border-white/10 pb-2 text-[11px]">
                        <span className="inline-flex items-center gap-1.5 font-semibold text-[#e69d2c]">
                          <span className="h-2 w-2 rounded-full bg-[#e69d2c]" />
                          Windows PowerShell · rex
                        </span>
                        <span
                          className={`rounded-full px-2 py-0.5 text-[10px] font-semibold uppercase tracking-wide ${
                            focusedPane === "ps"
                              ? "bg-[#e69d2c]/20 text-[#e69d2c]"
                              : "bg-white/10 text-[#d0d4dd] group-hover:bg-white/20"
                          }`}
                        >
                          {focusedPane === "ps" ? "Focused" : "Click to focus"}
                        </span>
                      </div>
                      <div className="text-[11px] text-[#838894]">
                        PS C:\Users\dev\vaak&gt; · never_auto_execute = true
                      </div>
                      <div className="min-h-[64px] text-[12.5px] leading-relaxed">
                        <span className="text-[#e69d2c]">&gt;</span>{" "}
                        {paneOutputs.ps ? (
                          <span className="text-white">{paneOutputs.ps}</span>
                        ) : (
                          <span className="text-[#8a8f9c]">
                            {focusedPane === "ps"
                              ? "Ready — simulate dictation to stage a shell command…"
                              : "Empty — focus this pane and dictate to stage here."}
                          </span>
                        )}
                      </div>
                    </div>
                  </button>
                </div>
              </div>
            )}

            {/* 5. NEOVIM · RPC */}
            {scene.id === "nvim" && (
              <div className="h-full rounded-xl border border-[#2a2d34] bg-[#121418] p-5 font-mono-code text-[12.5px] text-[#eeeff1]">
                <div className="mb-3 flex items-center justify-between border-b border-white/10 pb-2 text-[11px] text-[#9a9ca3]">
                  <span>crates/vaak-core/src/pipeline.rs</span>
                  <span className="rounded bg-[#3ccb6b]/15 px-2 py-0.5 text-[#3ccb6b]">
                    MessagePack-RPC · INSERT
                  </span>
                </div>
                <div className="space-y-1.5 text-[12.5px] leading-6">
                  <div className="text-[#787c88]">
                    41&nbsp;&nbsp;<span className="text-[#c678dd]">pub fn</span>{" "}
                    <span className="text-[#61afef]">effective_auto_send</span>(global: bool, mode:
                    &amp;Mode) -&gt; bool {"{"}
                  </div>
                  <div className="text-[#787c88]">
                    42&nbsp;&nbsp;&nbsp;&nbsp;!mode.safety.never_auto_execute &amp;&amp; global
                  </div>
                  <div className="text-[#787c88]">43&nbsp;&nbsp;{"}"}</div>
                  <div className="pt-2">
                    <span className="text-[#787c88]">44&nbsp;&nbsp;</span>
                    {sceneOutputs.nvim ? (
                      <span className="text-[#3ccb6b]">{sceneOutputs.nvim}</span>
                    ) : (
                      <span className="inline-block h-4 w-2 animate-pulse bg-[#eeeff1] align-middle" />
                    )}
                  </div>
                </div>
              </div>
            )}

            {/* Real Auto-Sizing Rune Floating Pill */}
            <div className="pointer-events-none absolute inset-x-0 bottom-5 flex justify-center px-4">
              <div
                className="inline-flex h-[44px] items-center gap-2.5 rounded-full border border-white/12 bg-[#141518]/96 px-4 text-[13.5px] text-[#eeeff1] shadow-[0_14px_38px_rgba(0,0,0,0.3)] transition-all duration-200"
                role="status"
                aria-live="polite"
              >
                {phase === "idle" && (
                  <>
                    <span className="h-2 w-2 rounded-full bg-[#3ccb6b]" />
                    <span className="font-medium">Ready</span>
                    <span className="rounded-md bg-white/8 px-2 py-0.5 text-[12px] text-[#9a9ca3]">
                      ▣ {activeBadge}
                    </span>
                  </>
                )}
                {phase === "listening" && (
                  <>
                    <span className="h-2 w-2 rounded-full bg-[#f2463a]" />
                    <span className="relative h-1.5 w-14 overflow-hidden rounded-full bg-white/14">
                      <span
                        className="absolute inset-y-0 left-0 rounded-full bg-[#3ccb6b]"
                        style={{ width: `${Math.max(6, Math.min(100, level * 100))}%` }}
                      />
                      <span
                        className="absolute inset-y-0 w-[3px] rounded-full"
                        style={{
                          left: `${Math.min(94, peak * 100)}%`,
                          backgroundColor: peak > 0.85 ? "#eeeff1" : "#3ccb6b",
                        }}
                      />
                    </span>
                    <span className="font-medium">Listening</span>
                    <span className="rounded-md bg-white/8 px-2 py-0.5 text-[12px] text-[#9a9ca3]">
                      ▣ {activeBadge}
                    </span>
                    <span className="rounded-md bg-white/8 px-2 py-0.5 text-[12px] text-[#9a9ca3]">
                      ✦ {activeMode}
                    </span>
                  </>
                )}
                {phase === "processing" && (
                  <>
                    <span className="h-2 w-2 animate-pulse rounded-full bg-[#9a9ca3]" />
                    <span className="font-medium">Writing</span>
                    <span className="rounded-md bg-white/8 px-2 py-0.5 text-[12px] text-[#9a9ca3]">
                      ▣ {activeBadge}
                    </span>
                    <span className="rounded-md bg-white/8 px-2 py-0.5 text-[12px] text-[#9a9ca3]">
                      ✦ {activeMode}
                    </span>
                  </>
                )}
                {phase === "done" && (
                  <>
                    <Check className="h-3.5 w-3.5 text-[#3ccb6b]" weight="bold" />
                    <span className="font-medium">Pasted · {scene.latencyMs} ms</span>
                  </>
                )}
              </div>
            </div>
          </div>
        </div>
      </div>

      {/* Interactive Trigger & Replay Bar */}
      <div className="mt-4 flex flex-wrap items-center justify-between gap-3 px-1 text-[13px] text-[#5c606a]">
        <div className="flex flex-wrap items-center gap-2.5">
          <button
            type="button"
            onMouseDown={startHold}
            onMouseUp={stopHold}
            onMouseLeave={stopHold}
            onClick={runQuickDemo}
            className="inline-flex items-center gap-2 rounded-full border border-[#131417] bg-[#131417] px-4 py-1.5 text-[13px] font-medium text-white shadow-sm transition hover:bg-[#272930] active:scale-[0.98]"
          >
            {hasCurrentOutput ? (
              <RotateCcw className="h-3.5 w-3.5 text-[#3ccb6b]" weight="bold" />
            ) : (
              <Mic className="h-3.5 w-3.5 text-[#f2463a]" weight="bold" />
            )}
            <span>{hasCurrentOutput ? "Replay dictation" : "Simulate dictation"}</span>
          </button>
          <span>
            or hold{" "}
            <kbd className="rounded-md border border-[#dbd9cf] bg-white px-2 py-0.5 font-mono-code text-[12px] text-[#131417] shadow-[0_1px_0_#d8d6cc]">
              Space
            </kbd>{" "}
            to try live
          </span>
        </div>
        <span className="text-[12.5px] text-[#6d717a]">{scene.hint}</span>
      </div>
    </div>
  );
}
