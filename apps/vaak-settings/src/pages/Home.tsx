// Home: can vaak dictate right now? The stage shows the pill as it will appear; if something blocks dictation, the
// headline says so, the pill shows what you'd see, and the fix sits directly below. Then the status rows (each opens
// its page), then decisions, then the last dictation. Problems are never tucked away on another page.
import { useState } from "react";
import { Check, ChevronRight, Circle, Download, Gauge, Info, Loader2, Memory, Mic, Power, RotateCw, Sparkles, SquareTerminal, TriangleAlert, X } from "@/components/icons";
import { MODE_LABEL, englishOnly, useBridge, type Device, type ModelSettings, type Status } from "@/data";
import { useLoad } from "@/lib/use";
import { direction } from "@/lib/direction";
import { blockingOf, issuesOf, pct, type Issue } from "@/lib/issues";
import { useSim } from "@/lib/sim";
import { launchVaakWithProgress, useStartup, type StartupStage } from "@/lib/startup";
import { Pill } from "@/components/pill";
import { DownloadProgress, MemoryMeters } from "@/components/meters-status";
import { Choice } from "@/components/choice";
import { Segmented } from "@/components/segmented";
import { Group, Row } from "@/components/rows";
import { PageSkeleton } from "@/components/skeleton";
import { KeyChips } from "@/components/hotkey";
import { DictationRow } from "@/components/dictation-row";
import { Button } from "@/components/ui/button";
import { Switch } from "@/components/ui/switch";
import type { PageId } from "@/components/shell";

const ICON: Record<Issue["id"], typeof Gauge> = {
  "not-running": TriangleAlert, "model-missing": Download, downloading: Download, "speech-stopped": TriangleAlert,
  "mic-missing": Mic, "no-gpu": Info, wsl: SquareTerminal, packs: TriangleAlert,
};

function cleanupSubText(cleanup: Status["cleanup"], localName?: string): { text: string; cloud: boolean } {
  if (cleanup.provider === "none") {
    return { text: "Removes filler words and applies your dictionary.", cloud: false };
  }
  if (cleanup.leavesPc) {
    const who = cleanup.providerLabel ?? cleanup.provider;
    return { text: cleanup.model ? `${who} (${cleanup.model})` : who, cloud: true };
  }
  if (cleanup.provider === "local") {
    return { text: localName ?? "Local model", cloud: false };
  }
  const who = cleanup.providerLabel ?? cleanup.provider;
  return { text: cleanup.model ? `${who} (${cleanup.model})` : who, cloud: false };
}

export function Home({ go }: { go: (p: PageId, sub?: string) => void }) {
  const b = useBridge();
  const [status] = useLoad((b) => b.status());
  const [input] = useLoad((b) => b.input());
  const [history] = useLoad((b) => b.history());
  const [models, setModels] = useLoad((b) => b.models());
  const [devices] = useLoad((b) => b.devices());
  const [privacy] = useLoad((b) => b.privacy());
  const [pill] = useLoad((b) => b.pill());
  const [autostart, setAutostartState] = useLoad((b) => b.getAutostart());
  const [openId, setOpenId] = useState<string | null>(null);
  const [stopping, setStopping] = useState(false);
  const saveModels = (next: ModelSettings) => { setModels(next); b.setModels(next); };
  // A clean-up choice that isn't set up shows but can't be picked: Cloud needs a provider in Privacy & cloud,
  // This PC needs either the bundled model's file or a local server (e.g. Ollama).
  const localProviders = (privacy?.providers ?? []).filter((p) => p.enabled && !p.leavesPc);
  const cloudProviders = (privacy?.providers ?? []).filter((p) => p.enabled && p.leavesPc);
  // A saved key is not enough: a provider that is switched off resolves to no clean-up at all. An old-style Groq
  // key that is in use is already in `providers`.
  const cloudReady = cloudProviders.length > 0;
  const localReady = models?.cleanup.local.state === "ready" || localProviders.length > 0;
  const activeExt = (privacy?.providers ?? []).find((p) => p.id === models?.cleanup.provider);
  const cleanupBucket: "none" | "local" | "cloud" =
    !models || models.cleanup.provider === "none"
      ? "none"
      : activeExt
        ? (activeExt.leavesPc ? "cloud" : "local")
        : models.cleanup.provider === "local"
          ? "local"
          : "cloud";
  const cleanupSub = cleanupSubText(status?.cleanup ?? { provider: "none" }, models?.cleanup.local.name);
  const hotkey = input?.dictate.keys.map((k) => k.label).join(" + ") ?? "your hotkey";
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
  const [packs] = useLoad((x) => x.packs());
  const issues = status ? issuesOf(status, packs) : [];
  const block = blockingOf(issues);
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
  // paused (models unloaded after idling): the stage's pill shows the hollow ring the tray and the sidebar show
  const paused = status.running && status.speech.state === "sleeping";
  const stagePhase = sim.phase !== "ready" ? sim.phase : loading ? "warming" : block && status.running ? "warning" : paused ? "paused" : "ready";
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
            <Pill variant={direction} theme={pill?.theme} phase={stagePhase} level={sim.level} message={sim.message ?? block?.pill}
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
        <Group label="Setup">
          <Row icon={Mic} title="Microphone"
            sub={status.mic.connected
              ? <span className="ready-tag"><span className="status-dot-ok" aria-hidden />Connected</span>
              : <span className="ready-tag"><TriangleAlert className="size-3.5 shrink-0" weight="bold" aria-hidden />Not connected{status.mic.usingInstead ? `, using ${status.mic.usingInstead}` : ""}</span>}
            control={input && devices && <Choice label="Microphone" width={220} value={input.device} items={micItems(devices, input.device)}
              onChange={(v) => b.setInput("device", v)} />} />
          <Row icon={Gauge} title="Speech to text" sub={speechLine(status, models?.idleUnloadMin)}
            control={models && <Choice label="Speech model" width={220} value={models.speech.chosen}
              items={[
                ...models.speech.options.filter((o) => o.state === "ready" || o.id === models.speech.chosen)
                  .map((o) => ({ value: o.id, label: o.name, detail: modelBrief(o.id) })),
                { value: MORE_MODELS, label: "Get more models…", detail: "On the Models page" },
              ]}
              onChange={(v) => v === MORE_MODELS ? go("models")
                : saveModels({ ...models, speech: { ...models.speech, provider: "local", model: undefined, chosen: v, language: englishOnly(v) ? "en" : models.speech.language } })} />} />
          <Row icon={Sparkles} title="Clean-up"
            sub={cleanupSub.cloud ? <span className="text-cloud">{cleanupSub.text}</span> : cleanupSub.text}
            control={models && <Segmented id="home-cleanup" label="Clean-up" value={cleanupBucket} className="w-[220px]"
              options={[{ value: "none", label: "Off" },
                { value: "local", label: "This PC", disabled: !localReady,
                  name: localReady ? "On this PC" : "Not on this PC: download the clean-up model or connect Ollama" },
                { value: "cloud", label: "Cloud", disabled: !cloudReady,
                  name: cloudReady ? `In the cloud, with ${cloudProviders[0]?.label ?? "your provider"}` : "Cloud isn't set up: add a provider in Privacy & cloud" }]}
              onValueChange={(v) => {
                if (v === "none") {
                  saveModels({ ...models, cleanup: { ...models.cleanup, provider: "none", model: undefined } });
                } else if (v === "local") {
                  const target = models.cleanup.local.state === "ready" ? "local" : (localProviders[0]?.id ?? "local");
                  saveModels({ ...models, cleanup: { ...models.cleanup, provider: target, model: undefined } });
                } else {
                  const target = cloudProviders[0]?.id;
                  if (!target) return;
                  saveModels({ ...models, cleanup: { ...models.cleanup, provider: target, model: undefined } });
                }
              }} />} />
          <Row icon={Memory} title="Memory in use" sub={<MemoryMeters gpu={status.gpu} memory={status.memory} />}
            control={status.speech.state === "sleeping"
              ? <Button variant="outline" size="sm" onClick={() => b.restartSpeech()}>Wake now</Button>
              : loading ? <Button variant="outline" size="sm" disabled>Loading…</Button> : undefined} />
          <Row icon={Power} title="vaak" sub={`Listening for ${hotkey}. Stopping quits vaak and its tray icon, and frees all its memory.`}
            control={<Button variant="outline" size="sm" disabled={stopping} onClick={handleStop}>{stopping ? "Stopping…" : "Stop vaak"}</Button>} />
          {autostart !== undefined && (
            <Row icon={RotateCw} title="Start with Windows" sub="Runs vaak quietly in the system tray when you sign in."
              control={<Switch checked={autostart} onCheckedChange={(v) => { setAutostartState(v); b.setAutostart(v); }} aria-label="Start with Windows" />} />
          )}
        </Group>
      )}

      {decisions.length > 0 && (
        <Group label="Needs a decision">
          {decisions.map((i) => <IssueRow key={i.id} issue={i} status={status} go={go} />)}
        </Group>
      )}

      {history && history.length > 0 && (
        <Group label="Recent dictations"
          action={<button type="button" className="text-btn group-action" onClick={() => go("history")}>All history · {history.length} kept<ChevronRight aria-hidden /></button>}>
          <div className="rows-flush">
            {history.slice(0, 3).map((d) => <DictationRow key={d.id} d={d} open={openId === d.id} onToggle={() => setOpenId(openId === d.id ? null : d.id)} />)}
          </div>
        </Group>
      )}
    </>
  );
}

const MORE_MODELS = "__more";

/** A few words on a speech model for Home's list (Models has the full note). */
function modelBrief(id: string) {
  if (/parakeet/i.test(id)) return "25 European languages · fast on processor";
  if (/indic-conformer/i.test(id)) return "22 Indian languages · processor";
  if (/sense-voice|sensevoice/i.test(id)) return "ZH / EN / JA / KO · ultra-fast";
  const what = /large/.test(id) ? "the most accurate" : /small/.test(id) ? "quicker on the processor" : /base|tiny/.test(id) ? "the quickest" : "";
  return [englishOnly(id) ? "English only" : "Any language", what].filter(Boolean).join(" · ");
}

/** The microphones to pick from; the chosen one stays listed when it is unplugged. */
function micItems(devices: Device[], chosen: string) {
  const items = devices.map((d) => ({ value: d.id, label: d.connected === false ? `${d.name} · not connected` : d.name, detail: d.detail }));
  return items.some((i) => i.value === chosen) ? items : [{ value: chosen, label: `${chosen} · not connected`, detail: undefined }, ...items];
}

/** The speech row's line: where it runs and how fast, or why it isn't loaded. */
function speechLine(s: Status, idleMin?: number) {
  const sp = s.speech, mem = sp.device === "GPU" ? "graphics memory" : "memory";
  if (sp.leavesPc) {
    const who = sp.providerLabel ?? sp.provider ?? "Cloud";
    return <span className="ready-tag"><span className="status-dot-cloud" aria-hidden /><span className="text-cloud">In the cloud · {who} ({sp.model})</span></span>;
  }
  if (sp.state === "ready") {
    return <span className="ready-tag"><span className="status-dot-ok" aria-hidden />{sp.device === "GPU" ? "On the graphics card" : "On the processor"} · {speechValue(s)}</span>;
  }
  if (sp.state === "sleeping") return `Paused${idleMin ? ` after ${idleMin} minutes idle` : ""} to free ${mem}. Your next dictation loads it again.`;
  if (sp.state === "loading") return `Loading into ${mem}…`;
  return speechSub(s);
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
    else if (i.id === "packs") go("modes", "voice");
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
