// Home: can vaak dictate right now? The stage shows the pill as it will appear; if something blocks dictation, the
// headline says so, the pill shows what you'd see, and the fix sits directly below. Then the status rows (each opens
// its page), then decisions, then the last dictation. Problems are never tucked away on another page.
import { useEffect, useRef, useState } from "react";
import { ArrowRight, Cpu, Download, Gauge, Info, Mic, RotateCw, ShieldCheck, Sparkles, SquareTerminal, TriangleAlert } from "lucide-react";
import { MODE_LABEL, useBridge, type Status } from "@/data";
import { useLoad } from "@/lib/use";
import { direction } from "@/lib/direction";
import { blockingOf, issuesOf, pct, type Issue } from "@/lib/issues";
import { startDictation, stopDictation, useSim } from "@/lib/sim";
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

export function Home({ go }: { go: (p: PageId) => void }) {
  const b = useBridge();
  const [status] = useLoad((b) => b.status());
  const [input] = useLoad((b) => b.input());
  const [history] = useLoad((b) => b.history());
  const [open, setOpen] = useState(false);
  const sim = useSim();
  const issues = status ? issuesOf(status) : [];
  const block = blockingOf(issues);
  const last = history?.[0];
  const held = sim.phase === "warming" || sim.phase === "listening";
  if (!status) return <PageSkeleton stage groups={[3, 2]} />;

  const headline = !status.running ? "vaak isn't running" : block?.id === "downloading" ? "Almost ready" : block ? "Not ready to dictate" : "Ready to dictate";
  const stagePhase = sim.phase !== "ready" ? sim.phase : block && status.running ? "warning" : "ready";
  const problems = issues.filter((i) => i.kind === "problem" && i.id !== "not-running"); // vaak off: the stage says it
  const decisions = issues.filter((i) => i.kind === "decision");

  return (
    <>
      <section className="stage" aria-label="Try vaak" data-blocked={block ? "" : undefined} data-off={!status.running || undefined}>
        <div className="stage-copy">
          <h1 className="page-title">{headline}</h1>
          <p className="text-sm text-muted-foreground">
            {!status.running
              ? "Your hotkey does nothing until vaak starts. You can still change settings."
              : block
                ? block.lead
                : <>Hold {input ? <KeyChips keys={input.dictate.keys} pressed={held} /> : "Right Alt"} in any app, speak, and let go.<br />The words land where your cursor is.</>}
          </p>
          {!status.running && (
            <div className="mt-3"><Button size="sm" onClick={() => b.startVaak()}>Start vaak</Button></div>
          )}
        </div>
        {status.running && !block && <LandingLine keyLabel={input?.dictate.keys.map((k) => k.label).join(" + ") ?? "Right Alt"} />}
        {status.running && (
          <div className="stage-floor">
            <Pill variant={direction} phase={stagePhase} level={sim.level} message={sim.message ?? block?.pill}
              target="settings" mode={MODE_LABEL.prose.toUpperCase()} words={SAMPLE.split(" ").length} className="stage-pill" />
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
                : <TriangleAlert className="size-3.5 shrink-0 text-foreground" strokeWidth={2} aria-hidden />}
              <Mic className="size-3.5 shrink-0 text-muted-foreground" strokeWidth={1.8} />
              <span className="pipeline-val truncate max-w-[115px]">{status.mic.chosen}</span>
            </button>
            <ArrowRight className="size-3 shrink-0 text-subtle-foreground" strokeWidth={1.8} aria-hidden />
            <button type="button" className="pipeline-step" onClick={() => go("models")} title={status.speech.model}>
              {status.speech.state === "ready" && <span className="status-dot-ok" aria-hidden />}
              <Gauge className="size-3.5 shrink-0 text-muted-foreground" strokeWidth={1.8} />
              <span className="pipeline-val truncate max-w-[140px]">{status.speech.model.replace(/^ggml-|\.bin$/g, "")}</span>
              <span className="hw-chip shrink-0">{status.speech.device}</span>
            </button>
            <ArrowRight className="size-3 shrink-0 text-subtle-foreground" strokeWidth={1.8} aria-hidden />
            <button type="button" className="pipeline-step" onClick={() => go("models")}>
              {status.cleanup.provider === "groq" && <span className="status-dot-cloud" aria-hidden />}
              <Sparkles className="size-3.5 shrink-0 text-muted-foreground" strokeWidth={1.8} />
              <span className="pipeline-val">
                {status.cleanup.provider === "none" ? "Clean-up off" : status.cleanup.provider === "groq" ? <span className="text-cloud">Groq</span> : "Local LLM"}
              </span>
            </button>
            <ArrowRight className="size-3 shrink-0 text-subtle-foreground" strokeWidth={1.8} aria-hidden />
            <button type="button" className="pipeline-step" onClick={() => go("privacy")}>
              <span className={status.cloud ? "status-dot-cloud" : "status-dot-ok"} aria-hidden />
              <ShieldCheck className="size-3.5 shrink-0 text-muted-foreground" strokeWidth={1.8} />
              <span className="pipeline-val">{status.cloud ? <span className="text-cloud">Cloud</span> : "Local"}</span>
            </button>
          </div>
          <Row icon={Gauge} title="Speech to text" sub={speechSub(status)}
            value={<span className="ready-tag">{status.speech.state === "ready" && <span className="status-dot-ok" aria-hidden />}{speechValue(status)}</span>}
            onOpen={() => go("models")} />
          <Row icon={Sparkles} title="Clean-up" sub={CLEANUP_SUB[status.cleanup.provider]}
            value={status.cleanup.provider === "none" ? "Off" : status.cleanup.provider === "local" ? status.cleanup.model : <span className="text-cloud">Groq</span>} onOpen={() => go("models")} />
          <Row icon={ShieldCheck} title="Privacy" sub={status.cloud ? "Some dictations go to Groq, with your key. Audio and text are not kept there." : "Audio and text never leave this PC."}
            value={status.cloud ? <span className="text-cloud">Uses the cloud</span> : <span className="ready-tag"><span className="status-dot-ok" aria-hidden />Local only</span>} onOpen={() => go("privacy")} />
          {status.gpu
            ? <Row icon={Cpu} title="Graphics memory" sub={<GpuBar gpu={status.gpu} />} value={`${gb(status.gpu.parts.reduce((a, p) => a + p.mb, 0))} of ${gb(status.gpu.totalMb)} GB`} onOpen={() => go("models")} />
            : <Row icon={Cpu} title="Graphics memory" sub="No NVIDIA graphics card found, so vaak doesn't use one." value="Not used" disabled />}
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

function speechSub(s: Status) {
  const sp = s.speech;
  if (sp.state === "missing") return `${sp.model} · not downloaded`;
  if (sp.state === "downloading") return `${sp.model} · downloading`;
  if (sp.state === "stopped") return `${sp.model} · stopped`;
  return `${sp.model} · on the ${sp.device === "GPU" ? "graphics card" : "processor"}`;
}
function speechValue(s: Status) {
  const sp = s.speech;
  if (sp.state === "downloading") return `${pct(sp)}%`;
  if (sp.state !== "ready") return "—";
  return sp.typicalMs ? `${(sp.typicalMs[0] / 1000).toFixed(2)}–${(sp.typicalMs[1] / 1000).toFixed(2)} s` : "Not measured yet";
}

function IssueRow({ issue: i, status, go }: { issue: Issue; status: Status; go: (p: PageId) => void }) {
  const b = useBridge();
  const Icon = ICON[i.id];
  const act = () => {
    if (i.id === "not-running") b.startVaak();
    else if (i.id === "model-missing") b.downloadModel();
    else if (i.id === "speech-stopped") b.restartSpeech();
    else if (i.id === "mic-missing") go("input");
    else if (i.id === "no-gpu") go("models");
    else if (i.id === "wsl") go("modes");
  };
  const ActIcon = i.id === "speech-stopped" ? RotateCw : null;
  return (
    <Row icon={Icon} className={i.blocking ? "row-issue" : undefined} title={i.title}
      sub={i.id === "downloading" ? <DownloadProgress s={status.speech} /> : i.sub}
      control={i.action && (
        <span className="flex shrink-0 items-center gap-2">
          {i.id === "no-gpu" && <Button variant="ghost" size="sm" onClick={() => go("privacy")}>Use Groq</Button>}
          <Button variant={i.blocking && i.id !== "downloading" ? "primary" : "outline"} size="sm" onClick={act}>
            {ActIcon && <ActIcon className="size-3.5" strokeWidth={2} />}{i.action}
          </Button>
        </span>
      )} />
  );
}

/** What a pretend dictation pastes. vaak pastes the whole text at once (clipboard), so it appears whole, never typed. */
const SAMPLE = "Testing vaak: these words landed where the cursor was.";

/** The line where the words land: a caret in an empty field, as in any app. Holding it (or the key) tries vaak;
 *  on "done" the sample appears whole after the caret, stays a moment, then the line empties again. */
function LandingLine({ keyLabel }: { keyLabel: string }) {
  const { phase } = useSim();
  const [text, setText] = useState<string | null>(null);
  const [leaving, setLeaving] = useState(false);
  const t = useRef<number[]>([]);
  useEffect(() => {
    if (phase === "warming") { t.current.forEach(clearTimeout); setText(null); setLeaving(false); }
    if (phase !== "done") return;
    t.current.forEach(clearTimeout);
    setText(SAMPLE); setLeaving(false);
    t.current = [window.setTimeout(() => setLeaving(true), 3800), window.setTimeout(() => { setText(null); setLeaving(false); }, 4100)];
  }, [phase]);
  useEffect(() => () => t.current.forEach(clearTimeout), []);
  const active = phase === "warming" || phase === "listening" || phase === "processing";
  return (
    <button type="button" className="landing" data-active={active || undefined} aria-label={`Hold to try dictating here, or hold ${keyLabel}`}
      onPointerDown={(e) => { e.currentTarget.setPointerCapture(e.pointerId); startDictation(); }}
      onPointerUp={stopDictation} onPointerCancel={stopDictation}>
      {text
        ? <span className="landing-text" data-leaving={leaving || undefined}>{text}</span>
        : null}
      <span className="caret" aria-hidden />
      {!text && (active
        ? <span className="landing-hint">Listening…</span>
        : <span className="landing-hint"><span className="hint-key">Try it here: hold {keyLabel} and speak</span><span className="hint-mouse">Or press and hold this line, and speak</span></span>)}
    </button>
  );
}
