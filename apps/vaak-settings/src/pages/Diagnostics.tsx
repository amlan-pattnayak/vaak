// Diagnostics: the checks `vaak doctor` runs, plus the ones only the running app can do, as one list read from the
// same status as Home (so the two never disagree). A failed check says why and offers the fix in its row; its log
// opens in place. Then what to send when asking for help, then About. Clearing and resetting sit apart, last, and
// each asks once before it acts.
import { useRef, useState } from "react";
import { Check as CheckIcon, Circle, Copy, FolderOpen, Loader2, Minus, RotateCw, TriangleAlert } from "@/components/icons";
import { useBridge, type Check } from "@/data";
import { useLoad } from "@/lib/use";
import { Group, PageHeader, Row } from "@/components/rows";
import { PageSkeleton } from "@/components/skeleton";
import { Button } from "@/components/ui/button";
import { Collapse } from "@/components/collapse";
import { Confirm } from "@/components/confirm";

const ICON = { pass: CheckIcon, warn: TriangleAlert, fail: TriangleAlert, skip: Minus } as const;

export function Diagnostics() {
  const b = useBridge();
  const [checks, setChecks] = useLoad((x) => x.checks());
  const [about] = useLoad((x) => x.about());
  const [running, setRunning] = useState(false);
  const [liveIndex, setLiveIndex] = useState<number | null>(null);
  const [copied, setCopied] = useState(false);
  const runSeq = useRef(0);
  if (!checks || !about) return <PageSkeleton title="Diagnostics" groups={[6, 2]} />;

  const fails = checks.filter((c) => c.state === "fail").length, warns = checks.filter((c) => c.state === "warn").length;
  const passed = checks.filter((c) => c.state === "pass").length;
  const summary = fails ? `${fails === 1 ? "1 check failed" : `${fails} checks failed`}${warns ? `, ${warns} to look at` : ""}`
    : warns ? `${passed} passed, ${warns} to look at` : `All ${passed} checks passed`;

  const rerun = async () => {
    const seq = ++runSeq.current;
    setRunning(true);
    setLiveIndex(0);
    const freshPromise = b.checks();
    const fresh = await freshPromise;
    if (runSeq.current !== seq) return;
    setChecks(fresh);
    for (let i = 0; i < fresh.length; i++) {
      if (runSeq.current !== seq) return;
      setLiveIndex(i);
      await new Promise((r) => setTimeout(r, 240));
    }
    if (runSeq.current !== seq) return;
    setLiveIndex(null);
    setRunning(false);
  };

  return (
    <>
      <PageHeader
        title="Diagnostics"
        sub={running && liveIndex !== null ? `Checking ${Math.min(liveIndex + 1, checks.length)} of ${checks.length}…` : summary}
        action={
          <Button variant="outline" size="sm" onClick={rerun} disabled={running}>
            <RotateCw className={running ? "size-3.5 animate-spin" : "size-3.5"} weight="bold" />
            {running ? "Checking…" : "Check again"}
          </Button>
        }
      />

      <Group label="Checks">
        {checks.map((c, idx) => {
          const live: LivePhase =
            !running || liveIndex === null
              ? "done"
              : idx < liveIndex
                ? "done"
                : idx === liveIndex
                  ? "checking"
                  : "pending";
          return <CheckRow key={c.id} c={c} live={live} />;
        })}
      </Group>

      <Group label="Asking for help" note="The report has versions, these checks and the last 200 lines of the log. Never your dictations or audio.">
        <Row title="Copy a report" sub="Paste it into an issue or a message."
          control={<Button variant="outline" size="sm" onClick={async () => { const log = await b.logTail(200).catch(() => []); navigator.clipboard?.writeText(report(checks, about, log)); setCopied(true); setTimeout(() => setCopied(false), 1600); }}>
            {copied ? <CheckIcon className="size-3.5" weight="bold" /> : <Copy className="size-3.5" weight="bold" />}{copied ? "Copied" : "Copy"}</Button>} />
        <Row title="Log files" sub={<span className="font-mono text-xs">{about.logDir}</span>}
          control={<Button variant="ghost" size="sm" onClick={() => b.openFolder(about.logDir)}><FolderOpen className="size-3.5" weight="bold" />Open</Button>} />
        <Row title="Settings folder" sub={<span className="font-mono text-xs">{about.configDir}</span>}
          control={<Button variant="ghost" size="sm" onClick={() => b.openFolder(about.configDir)}><FolderOpen className="size-3.5" weight="bold" />Open</Button>} />
      </Group>

      <Group label="Start over" className="group-apart">
        <Row title="Clear history" sub="Deletes every kept dictation and its audio, now."
          control={<Confirm trigger={<Button variant="outline" size="sm" />} action="Clear history" title="Clear your history?" body="Every kept dictation and its audio is deleted from this PC. This can't be undone." onConfirm={() => b.clearHistory()}>Clear history</Confirm>} />
        <Row title="Reset settings" sub="Hotkeys, modes, dictionary and the pill go back to vaak's own. Your models, API keys and history stay."
          control={<Confirm trigger={<Button variant="outline" size="sm" />} action="Reset settings" title="Reset your settings?" body="Hotkeys, modes, the dictionary and the pill go back to how vaak first came. Your models, API keys and history are kept." onConfirm={() => b.resetSettings()}>Reset settings</Confirm>} />
      </Group>
    </>
  );
}

type LivePhase = "pending" | "checking" | "done";

function CheckRow({ c, live }: { c: Check; live: LivePhase }) {
  const b = useBridge();
  const [open, setOpen] = useState(false);
  const Icon = live === "checking" ? Loader2 : live === "pending" ? Circle : ICON[c.state];
  return (
    <div className="row-wrap check-row" data-state={live === "done" ? c.state : live} data-live={live}>
      <div className="row">
        <Icon
          className={`check-icon size-[18px] shrink-0${live === "checking" ? " animate-spin" : ""}`}
          aria-label={live === "done" ? c.state : live}
        />
        <span className="flex min-w-0 flex-1 flex-col gap-0.5">
          <span className="row-title">{c.label}</span>
          <span className="row-sub">
            {live === "checking" ? "Running check…" : live === "pending" ? "Queued…" : c.detail}
          </span>
        </span>
        {live === "done" && c.log && <button type="button" className="text-btn" aria-expanded={open} onClick={() => setOpen(!open)}>{open ? "Hide log" : "Show log"}</button>}
        {live === "done" && c.id === "speech" && c.state === "fail" && <Button size="sm" onClick={() => b.restartSpeech()}><RotateCw className="size-3.5" weight="bold" />Restart</Button>}
      </div>
      {live === "done" && c.log && <Collapse open={open}><pre className="log-lines">{c.log.join("\n")}</pre></Collapse>}
    </div>
  );
}

function report(checks: Check[], about: { version: string; build: string }, logLines: string[]) {
  const parts = [
    `vaak ${about.version} (${about.build})`,
    ...checks.map((c) => `[${c.state.toUpperCase()}] ${c.label}: ${c.detail}`),
  ];
  if (logLines.length > 0) {
    parts.push("", `--- daemon.log (last ${logLines.length} lines, dictations redacted) ---`, ...logLines);
  }
  return parts.join("\n");
}
