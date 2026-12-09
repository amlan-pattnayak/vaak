// Home: can vaak dictate right now? The stage shows the pill as it will appear; if something blocks dictation, the
// headline says so, the pill shows what you'd see, and the fix sits directly below. Then the status rows (each opens
// its page), then decisions, then the last dictation. Problems are never tucked away on another page.
import { useState } from "react";
import { ArrowRight, Check, Circle, Cpu, Download, Gauge, Info, Loader2, Mic, Pause, Power, RotateCw, ShieldCheck, Sparkles, SquareTerminal, TriangleAlert, X } from "@/components/icons";
import { MODE_LABEL, useBridge, type Status } from "@/data";
import { useLoad } from "@/lib/use";
import { direction } from "@/lib/direction";
import { blockingOf, issuesOf, pct, type Issue } from "@/lib/issues";
import { useSim } from "@/lib/sim";
import { launchVaakWithProgress, useStartup, type StartupStage } from "@/lib/startup";
import { Pill } from "@/components/pill";
import { DownloadProgress, GpuBar, gb } from "@/components/meters-status";
import { Group, Row } from "@/components/rows";
import { PageSkeleton } from "@/components/skeleton";
import { KeyChips } from "@/components/hotkey";
import { DictationRow } from "@/components/dictation-row";
import { Button } from "@/components/ui/button";
import type { PageId } from "@/components/shell";

const ICON: Record<Issue["id"], typeof Gauge> = {
  "not-running": TriangleAlert, "model-missing": Download, downloading: Download, "speech-stopped": TriangleAlert,
  "mic-missing": Mic, "no-gpu": Info, wsl: SquareTerminal,
};

const CLEANUP_SUB: Record<Status["cleanup"]["provider"], string> = {
  none: "Off. Filler words are removed and your dictionary still applies.",
  local: "On this PC. Each mode tidies the text its own way.",
  groq: "With Groq, using your key. Each mode tidies the text its own way.",
};

export function Home({ go }: { go: (p: PageId, sub?: string) => void }) {
  const b = useBridge();
  const [status] = useLoad((b) => b.status());
  const [input] = useLoad((b) => b.input());
  const [history] = useLoad((b) => b.history());
  const [open, setOpen] = useState(false);
  const [stopping, setStopping] = useState(false);
  const [pausing, setPausing] = useState(false);
  const handlePause = async () => {
    setPausing(true);
    try { await b.pauseModels(); } finally { setPausing(false); }
  };
  const sim = useSim();
  const handleStop = async () => {
    setStopping(true);
    try {
      await b.stopVaak();
    } finally {
      setStopping(false);
    }
  };
  const startup = useStartup();
  const issues = status ? issuesOf(status) : [];
  const block = blockingOf(issues);
  const last = history?.[0];
  const held = sim.phase === "warming" || sim.phase === "listening";
  if (!status) return <PageSkeleton stage groups={[3, 2]} />;

  const starting = startup.stage === "launching" || startup.stage === "ipc" || startup.stage === "speech";
  // vaak is putting its models into memory: starting up, or waking them for a dictation or "Wake now"
  const loading = status.running && status.speech.state === "loading";
  const showStartup = starting || startup.stage === "done" || (!status.running && startup.stage === "failed");
  const headline = showStartup
    ? (startup.stage === "done" ? "vaak is running" : startup.stage === "failed" ? "Couldn't start vaak" : "Starting vaak…")
    : !status.running
      ? "vaak isn't running"
      : loading
        ? "Loading models"
        : block?.id === "downloading"
        ? "Almost ready"
        : block
          ? "Not ready to dictate"
          : "Ready to dictate";
  const stagePhase = sim.phase !== "ready" ? sim.phase : loading ? "warming" : block && status.running ? "warning" : "ready";
  const problems = issues.filter((i) => i.kind === "problem" && i.id !== "not-running"); // vaak off: the stage says it
  const decisions = issues.filter((i) => i.kind === "decision");

  return (
    <>
      <section className="stage" aria-label="Try vaak" data-blocked={block ? "" : undefined} data-off={(!status.running && !showStartup) || undefined}>
        <div className="stage-copy">
          <h1 className="page-title">{headline}</h1>
          <p className="text-sm text-muted-foreground">
            {showStartup
              ? (startup.stage === "failed"
                ? (startup.error ?? "vaak did not respond in time.")
                : startup.stage === "done"
                  ? "Daemon, microphone, and speech engine are online."
                  : "Bringing up the daemon, microphone, and local speech engine.")
              : !status.running
                ? "Your hotkey does nothing until vaak starts. You can still change settings."
                : loading
                  ? "The speech model is going into graphics memory. It takes a few seconds; what you dictate meanwhile waits for it."
                  : block
                  ? block.lead
                  : <>Click the line below, hold {input ? <KeyChips keys={input.dictate.keys} pressed={held} /> : "Right Alt"}, speak, and let go.<br />Your real dictation lands right here.</>}
          </p>
          {showStartup && <StartupStepper stage={startup.stage} onRetry={() => launchVaakWithProgress(b)} />}
          {!status.running && !showStartup && (
            <div className="mt-3"><Button size="sm" onClick={() => launchVaakWithProgress(b)}>Start vaak</Button></div>
          )}
        </div>
        {status.running && !block && !loading && !showStartup && (
          <LiveTestLine keyLabel={input?.dictate.keys.map((k) => k.label).join(" + ") ?? "Right Alt"} />
        )}
        {status.running && !showStartup && (
          <div className="stage-floor">
            <Pill variant={direction} phase={stagePhase} level={sim.level} message={sim.message ?? block?.pill}
              target="settings" mode={MODE_LABEL.prose.toUpperCase()} words={10} className="stage-pill" />
          </div>
        )}
      </section>

      {problems.length > 0 && (
        <Group label="Needs a look">
          {problems.map((i) => <IssueRow key={i.id} issue={i} status={status} go={go} />)}
        </Group>
      )}

      {status.running && (
        <Group label="Active setup">
          <div className="pipeline-strip" role="list" aria-label="Active dictation pipeline">
            <button type="button" className="pipeline-step" onClick={() => go("input")} title={status.mic.chosen}>
              {status.mic.connected
                ? <span className="status-dot-ok" aria-hidden />
                : <TriangleAlert className="size-3.5 shrink-0 text-foreground" aria-hidden weight="bold" />}
              <Mic className="size-3.5 shrink-0 text-muted-foreground" weight="bold" />
              <span className="pipeline-val truncate max-w-[115px]">{status.mic.chosen}</span>
            </button>
            <ArrowRight className="size-3 shrink-0 text-subtle-foreground" aria-hidden weight="bold" />
            <button type="button" className="pipeline-step" onClick={() => go("models")} title={status.speech.model}>
              {status.speech.state === "ready" && <span className="status-dot-ok" aria-hidden />}
              <Gauge className="size-3.5 shrink-0 text-muted-foreground" weight="bold" />
              <span className="pipeline-val truncate max-w-[140px]">{status.speech.model.replace(/^ggml-|\.bin$/g, "")}</span>
              <span className="hw-chip shrink-0">{status.speech.device}</span>
            </button>
            <ArrowRight className="size-3 shrink-0 text-subtle-foreground" aria-hidden weight="bold" />
            <button type="button" className="pipeline-step" onClick={() => go("models")}>
              {status.cleanup.provider === "groq" && <span className="status-dot-cloud" aria-hidden />}
              <Sparkles className="size-3.5 shrink-0 text-muted-foreground" weight="bold" />
              <span className="pipeline-val">
                {status.cleanup.provider === "none" ? "Clean-up off" : status.cleanup.provider === "groq" ? <span className="text-cloud">Groq</span> : "Local LLM"}
              </span>
            </button>
            <ArrowRight className="size-3 shrink-0 text-subtle-foreground" aria-hidden weight="bold" />
            <button type="button" className="pipeline-step" onClick={() => go("privacy")}>
              <span className={status.cloud ? "status-dot-cloud" : "status-dot-ok"} aria-hidden />
              <ShieldCheck className="size-3.5 shrink-0 text-muted-foreground" weight="bold" />
              <span className="pipeline-val">{status.cloud ? <span className="text-cloud">Cloud</span> : "Local"}</span>
            </button>
          </div>
          <Row icon={Gauge} title="Speech to text" sub={speechSub(status)}
            value={<span className="ready-tag">{status.speech.state === "ready" && <span className="status-dot-ok" aria-hidden />}{speechValue(status)}</span>}
            onOpen={() => go("models")} />
          <Row icon={Sparkles} title="Clean-up" sub={CLEANUP_SUB[status.cleanup.provider]}
            value={status.cleanup.provider === "none" ? "Off" : status.cleanup.provider === "local" ? status.cleanup.model : <span className="text-cloud">Groq</span>} onOpen={() => go("models")} />
          {status.gpu
            ? <Row icon={Cpu} title="Graphics memory" sub={<GpuBar gpu={status.gpu} />} value={`${gb(status.gpu.parts.reduce((a, p) => a + p.mb, 0))} of ${gb(status.gpu.totalMb)} GB`} onOpen={() => go("models")} />
            : <Row icon={Cpu} title="Graphics memory" sub="No NVIDIA graphics card found, so vaak doesn't use one." value="Not used" disabled />}
          {modelsRow(status) && (
            <Row icon={Pause} title="AI models" sub={modelsRow(status)}
              control={status.speech.state === "ready"
                ? <Button variant="outline" size="sm" disabled={pausing} onClick={handlePause}>{pausing ? "Pausing…" : "Pause models"}</Button>
                : <Button variant="outline" size="sm" disabled={status.speech.state === "loading"} onClick={() => b.restartSpeech()}>{status.speech.state === "loading" ? "Loading…" : "Wake now"}</Button>} />
          )}
          <Row icon={Power} title="Background daemon" sub="Listening for your hotkey in the background. Stopping quits vaak and its tray icon, and frees all memory."
            control={<Button variant="outline" size="sm" disabled={stopping} onClick={handleStop}>{stopping ? "Stopping…" : "Stop vaak"}</Button>} />
        </Group>
      )}

      {decisions.length > 0 && (
        <Group label="Needs a decision">
          {decisions.map((i) => <IssueRow key={i.id} issue={i} status={status} go={go} />)}
        </Group>
      )}

      {last && (
        <Group label="Last dictation">
          <div className="rows-flush"><DictationRow d={last} open={open} onToggle={() => setOpen(!open)} /></div>
          <Row title="All history" value={`${history!.length} kept`} onOpen={() => go("history")} />
        </Group>
      )}
    </>
  );
}

/** The AI models row's line, or nothing when there are no models to pause (not downloaded, or stopped). */
function modelsRow(s: Status) {
  const mem = s.speech.device === "GPU" ? "graphics memory" : "memory";
  if (s.speech.state === "ready") return `Loaded in ${mem}. Pausing frees it; vaak keeps listening, and your next dictation loads them again.`;
  if (s.speech.state === "sleeping") return `Paused, so they use no ${mem}. Your next dictation loads them again, in a few seconds.`;
  if (s.speech.state === "loading") return `Loading into ${mem}.`;
  return undefined;
}

function speechSub(s: Status) {
  const sp = s.speech;
  if (sp.state === "missing") return `${sp.model} · not downloaded`;
  if (sp.state === "downloading") return `${sp.model} · downloading`;
  if (sp.state === "sleeping") return `${sp.model} · paused to save ${sp.device === "GPU" ? "graphics memory" : "memory"}`;
  if (sp.state === "loading") return `${sp.model} · loading into ${sp.device === "GPU" ? "graphics memory" : "memory"}`;
  if (sp.state === "stopped") return `${sp.model} · stopped`;
  return `${sp.model} · on the ${sp.device === "GPU" ? "graphics card" : "processor"}`;
}
function speechValue(s: Status) {
  const sp = s.speech;
  if (sp.state === "downloading") return `${pct(sp)}%`;
  if (sp.state === "sleeping") return "Paused";
  if (sp.state === "loading") return "Loading";
  if (sp.state !== "ready") return "—";
  return sp.typicalMs ? `${(sp.typicalMs[0] / 1000).toFixed(2)}–${(sp.typicalMs[1] / 1000).toFixed(2)} s` : "Not measured yet";
}

function IssueRow({ issue: i, status, go }: { issue: Issue; status: Status; go: (p: PageId, sub?: string) => void }) {
  const b = useBridge();
  const Icon = ICON[i.id];
  const act = () => {
    if (i.id === "not-running") launchVaakWithProgress(b);
    else if (i.id === "model-missing") b.downloadModel();
    else if (i.id === "speech-stopped") b.restartSpeech();
    else if (i.id === "mic-missing") go("input");
    else if (i.id === "no-gpu") go("models");
    else if (i.id === "wsl") go("modes", "panes");
  };
  const ActIcon = i.id === "speech-stopped" ? RotateCw : null;
  return (
    <Row icon={Icon} className={i.blocking ? "row-issue" : undefined} title={i.title}
      sub={i.id === "downloading" ? <DownloadProgress s={status.speech} /> : i.sub}
      control={i.action && (
        <span className="flex shrink-0 items-center gap-2">
          {i.id === "no-gpu" && <Button variant="ghost" size="sm" onClick={() => go("privacy")}>Use Groq</Button>}
          <Button variant={i.blocking && i.id !== "downloading" ? "primary" : "outline"} size="sm" onClick={act}>
            {ActIcon && <ActIcon className="size-3.5" weight="bold" />}{i.action}
          </Button>
        </span>
      )} />
  );
}

const TEST_PROMPTS = [
  "The quick brown fox jumps over the lazy dog.",
  "Schedule the standup for four thirty tomorrow afternoon.",
  "Refactor the audio capture loop to reopen on stream error.",
  "Check Koramangala delivery status on vaak.",
];

const STARTUP_STEPS: { id: "launching" | "ipc" | "speech"; label: string }[] = [
  { id: "launching", label: "Launch daemon" },
  { id: "ipc", label: "Connect mic & IPC" },
  { id: "speech", label: "Warm speech engine" },
];

function StartupStepper({ stage, onRetry }: { stage: StartupStage; onRetry: () => void }) {
  const rank = stage === "launching" ? 0 : stage === "ipc" ? 1 : stage === "speech" ? 2 : stage === "done" ? 3 : -1;
  return (
    <div className="startup-stepper" role="status" aria-live="polite">
      <div className="startup-steps">
        {STARTUP_STEPS.map((step, i) => {
          const done = rank > i;
          const active = rank === i;
          return (
            <div key={step.id} className="startup-step" data-state={done ? "done" : active ? "active" : "pending"}>
              {done ? (
                <Check className="size-3.5 shrink-0 text-[var(--vaak-level)]" weight="bold" />
              ) : active ? (
                <Loader2 className="size-3.5 shrink-0 animate-spin text-foreground" weight="bold" />
              ) : (
                <Circle className="size-3.5 shrink-0 text-subtle-foreground" weight="bold" />
              )}
              <span>{step.label}</span>
            </div>
          );
        })}
      </div>
      {stage === "failed" && (
        <div className="mt-2">
          <Button size="sm" variant="outline" onClick={onRetry}>Try again</Button>
        </div>
      )}
    </div>
  );
}

/** Real live dictation test field: click to focus your OS cursor here, hold your hotkey, speak, and watch vaak paste. */
function LiveTestLine({ keyLabel }: { keyLabel: string }) {
  const [text, setText] = useState("");
  const [promptIdx, setPromptIdx] = useState(0);
  const words = text.trim() ? text.trim().split(/\s+/).length : 0;

  return (
    <div className="live-test-wrap">
      <div className="live-test-box">
        <input
          type="text"
          value={text}
          onChange={(e) => setText(e.target.value)}
          placeholder={`Click here, hold ${keyLabel}, and speak…`}
          aria-label="Live dictation test box"
          className="live-test-input"
        />
        {text && (
          <button type="button" className="icon-btn shrink-0" aria-label="Clear test text" onClick={() => setText("")}>
            <X className="size-3.5" weight="bold" />
          </button>
        )}
      </div>
      <div className="live-test-meta">
        {words > 0 ? (
          <span className="inline-flex items-center gap-1.5 text-xs font-medium text-foreground">
            <Check className="size-3.5 text-[var(--vaak-level)]" weight="bold" />
            Working — {words} {words === 1 ? "word" : "words"} landed here
          </span>
        ) : (
          <>
            <span className="min-w-0 truncate text-xs text-subtle-foreground" title={TEST_PROMPTS[promptIdx]}>
              Try saying: <span className="italic text-muted-foreground">“{TEST_PROMPTS[promptIdx]}”</span>
            </span>
            <button type="button" className="text-btn h-6 shrink-0 px-1.5 text-xs text-muted-foreground"
              onClick={() => setPromptIdx((i) => (i + 1) % TEST_PROMPTS.length)}>
              Another
            </button>
          </>
        )}
      </div>
    </div>
  );
}
