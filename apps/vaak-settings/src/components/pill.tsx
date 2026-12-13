// The pill, drawn in HTML for the mock-up. The shipped pill is drawn by Rune in the vaak process; this one exists so
// both directions can be judged as a whole (window + pill) and so the settings window can preview it.
// Two directions:
//   Tally    — a lamp (grey warming, red live, a check when done, an amber ring when the cloud is in use), one
//              level bar, the state in words, then where the words go and the mode.
//   Headline — वाक् whose headstroke runs on as a rule; the level hangs from that rule as bars, and the words hang
//              from it too, the way Devanagari letters hang from the शिरोरेखा.
// Motion: width changes on a critically damped 240 ms spring (no overshoot); appearing is fade + scale .96→1.
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { AppWindow, Check, TriangleAlert, WandSparkles } from "@/components/icons";
import type { Phase } from "@/lib/sim";
import { BeadTrail, BloomLamp, LadderMeter, PeakMeter, useBallistics, type MeterKind } from "./meters";
import { cn } from "@/lib/utils";

export type PillTheme = "dark" | "light";

export type PillProps = {
  variant: "tally" | "headline";
  theme?: PillTheme;
  shape?: "capsule" | "r16";
  /** "paused": the models are unloaded after idling (the stage only; the tray shows the same hollow ring). */
  phase: Phase | "paused";
  level?: number;
  target?: string;
  mode?: string;
  cloud?: boolean;
  /** Tally only: which level meter (see meters.tsx). */
  meter?: MeterKind;
  words?: number;
  message?: string;
  className?: string;
};

const STATE_WORD: Record<PillProps["phase"], string> = {
  ready: "Ready", paused: "Paused", warming: "Loading models", listening: "Listening", processing: "Writing", done: "Pasted", warning: "",
};

/** Tracks the inner content's width so the outer shell can spring to it. */
function useWidth() {
  const ref = useRef<HTMLDivElement>(null);
  const [w, setW] = useState<number>();
  useLayoutEffect(() => {
    const el = ref.current; if (!el) return;
    const ro = new ResizeObserver(() => setW(el.offsetWidth));
    ro.observe(el); setW(el.offsetWidth);
    return () => ro.disconnect();
  }, []);
  return [ref, w] as const;
}

export function Lamp({ phase, cloud, className }: { phase: PillProps["phase"]; cloud?: boolean; className?: string }) {
  if (phase === "done") return <Check className={cn("lamp-icon", className)} weight="bold" aria-hidden />;
  if (phase === "warning") return <TriangleAlert className={cn("lamp-icon", className)} weight="bold" aria-hidden />;
  return <span aria-hidden className={cn("lamp", className)} data-phase={phase} data-cloud={cloud || undefined} />;
}

function Badges({ target, mode, cloud }: { target?: string; mode?: string; cloud?: boolean }) {
  return (
    <span className="pill-badges">
      {target && <span className="pill-badge pill-target" aria-label={`App: ${target}`}><AppWindow className="pill-badge-icon" weight="bold" aria-hidden />{target}</span>}
      {mode && <span className="pill-badge pill-mode" aria-label={`Mode: ${mode}`}><WandSparkles className="pill-badge-icon" weight="bold" aria-hidden />{mode}</span>}
      {cloud && <span className="pill-badge pill-cloud">Cloud</span>}
    </span>
  );
}

function TallyBody(p: PillProps) {
  const { phase, level = 0 } = p;
  const meter = p.meter ?? "peak";
  const listening = phase === "listening";
  const b = useBallistics(level, listening);
  const lamp = listening && meter === "bloom"
    ? <BloomLamp lvl={b.lvl} />
    : <Lamp phase={phase} cloud={p.cloud && listening} />;
  let gauge: React.ReactNode = null;
  if (listening && meter === "peak") gauge = <PeakMeter lvl={b.lvl} peak={b.peak} />;
  else if (listening && meter === "ladder") gauge = <LadderMeter lvl={b.lvl} peak={b.peak} />;
  else if (listening && meter === "beads") gauge = <BeadTrail level={level} live />;
  else if (listening && meter === "bloom") gauge = null;
  else if (phase === "warming" || listening || (phase === "processing" && meter !== "bloom"))
    gauge = (
      <span className="t-meter" data-phase={phase}>
        <span className="t-meter-fill" style={{ transform: `scaleX(${listening ? Math.max(0.04, level) : 0})` }} />
      </span>
    );
  return (
    <>
      {lamp}
      {gauge}
      {phase === "warning"
        ? <span className="pill-text pill-warn">{p.message}</span>
        : <span className="pill-text">{STATE_WORD[phase]}{phase === "done" && p.words != null && <span className="pill-muted"> · {p.words} words</span>}{phase === "paused" && <span className="pill-muted"> · wakes when you dictate</span>}</span>}
      {phase !== "warning" && phase !== "ready" && <Badges target={p.target} mode={phase === "done" ? undefined : p.mode} cloud={p.cloud && phase !== "done"} />}
    </>
  );
}

/** Keeps the last few levels so the bars read as a short trace, newest on the right. */
const SHAPE = [0.35, 0.6, 0.45, 0.8, 1, 0.7, 0.5, 0.85, 0.6, 0.4, 0.75, 0.55];
function useTrace(level: number, live: boolean, n = 12) {
  // starts from a speech-like shape at the given level, so a still pill (the review sheet) shows the device fully
  const [trace, setTrace] = useState<number[]>(() => SHAPE.slice(0, n).map((v) => (live ? v * level : 0)));
  useEffect(() => { if (live) setTrace((t) => [...t.slice(1), level]); }, [level, live]);
  useEffect(() => { if (!live) setTrace(Array(n).fill(0)); }, [live, n]);
  // a live pill starts from silence rather than the still shape
  useEffect(() => { if (live && level === 0) setTrace(Array(n).fill(0)); }, [live]); // eslint-disable-line
  return trace;
}

function HeadlineBody(p: PillProps) {
  const { phase, level = 0 } = p;
  const trace = useTrace(level, phase === "listening");
  return (
    <>
      <span className="h-word" lang="sa">वाक्</span>
      <span className="h-hang">
        {(phase === "listening" || phase === "warming" || phase === "processing") && (
          <span className="h-bars" data-phase={phase} aria-hidden>
            {trace.map((v, i) => <span key={i} className="h-bar" style={{ height: phase === "listening" ? `${2 + v * 15}px` : "2px" }} />)}
          </span>
        )}
        {phase === "done" && <Check className="h-check" weight="bold" aria-hidden />}
        {phase === "warning" && <TriangleAlert className="h-check" weight="bold" aria-hidden />}
        {phase === "warning"
          ? <span className="pill-text pill-warn">{p.message}</span>
          : <span className="pill-text">{STATE_WORD[phase]}{phase === "done" && p.words != null && <span className="pill-muted"> · {p.words} words</span>}{phase === "paused" && <span className="pill-muted"> · wakes when you dictate</span>}</span>}
        {phase !== "warning" && phase !== "ready" && <Badges target={p.target} mode={phase === "done" ? undefined : p.mode} cloud={p.cloud && phase !== "done"} />}
      </span>
    </>
  );
}

export function Pill(p: PillProps) {
  const [ref, w] = useWidth();
  return (
    <div className={cn("pill", p.className)} data-v={p.variant} data-pill-theme={p.theme ?? "dark"} data-shape={p.shape ?? "capsule"} data-phase={p.phase} data-cloud={p.cloud || undefined}
      style={{ width: w }} role="status" aria-live="polite">
      <div ref={ref} className="pill-inner">
        {p.variant === "tally" ? <TallyBody {...p} /> : <HeadlineBody {...p} />}
      </div>
    </div>
  );
}
