// One dictation: when, the outcome mark, where it went, the mode, the first line, and a play chip while the audio
// is still kept. Opens in place (the row's colour changes across its full width; no card) to show the whole text,
// why it fell back if it did, and what can be done with it.
import { AppWindow, ChevronDown, Copy, Globe, MessageSquare, Play, RotateCw, SquarePen, SquareTerminal } from "lucide-react";
import { useState } from "react";
import { MODE_LABEL, useBridge, type Dictation } from "@/data";
import { cn } from "@/lib/utils";
import { Collapse } from "./collapse";

const KIND = { terminal: SquareTerminal, editor: SquarePen, browser: Globe, chat: MessageSquare } as const;
const OUTCOME = { pasted: "Pasted", clipboard: "On the clipboard", failed: "Not pasted" } as const;

export const time = (iso: string) => new Date(iso).toLocaleTimeString("en-GB", { hour: "2-digit", minute: "2-digit" });
const secs = (ms: number) => { const t = Math.round(ms / 1000); return `${Math.floor(t / 60)}:${String(t % 60).padStart(2, "0")}`; };

export function OutcomeMark({ outcome }: { outcome: Dictation["outcome"] }) {
  return <span className="outcome" data-outcome={outcome} role="img" aria-label={OUTCOME[outcome]} title={OUTCOME[outcome]} />;
}

/** Long dictations open clamped to a few lines, so one row never pushes the rest off the page; "Show all" opens it fully. */
const LONG_WORDS = 70;

export function DictationRow({ d, open, onToggle }: { d: Dictation; open: boolean; onToggle: () => void }) {
  const bridge = useBridge();
  const [all, setAll] = useState(false);
  const long = d.words > LONG_WORDS;
  const Icon = KIND[d.kind] ?? AppWindow;
  return (
    <div className={cn("drow", open && "drow-open")}>
      <button type="button" className="drow-head" onClick={onToggle} aria-expanded={open}>
        <span className="drow-time">{time(d.at)}</span>
        <OutcomeMark outcome={d.outcome} />
        <span className="drow-target"><Icon className="size-[15px] shrink-0" strokeWidth={1.7} />{d.app}{d.detail && <span className="min-w-0 truncate text-subtle-foreground">· {d.detail}</span>}</span>
        <span className="drow-text">{d.text.split("\n")[0]}</span>
        <span className="mode-chip">{MODE_LABEL[d.mode]}</span>
        {d.audioMs
          ? <span className="play-chip" aria-label={`Audio, ${Math.round(d.audioMs / 1000)} seconds`}><Play className="size-3" strokeWidth={2.4} fill="currentColor" />{secs(d.audioMs)}</span>
          : <span className="play-chip play-chip-none" aria-hidden />}
        <ChevronDown className="row-chevron" strokeWidth={1.8} aria-hidden />
      </button>
      <Collapse open={open}>
        <div className="drow-body">
          <p className={cn("drow-full", d.mode === "shell-translate" && "font-mono text-[13px]", long && !all && "drow-clamp")}>{d.text}</p>
          {long && <button type="button" className="text-btn -ml-2 self-start text-muted-foreground" onClick={() => setAll(!all)}>{all ? "Show less" : `Show all ${d.words} words`}</button>}
          {d.note && <p className="drow-note" data-outcome={d.outcome}><OutcomeMark outcome={d.outcome} />{d.note}</p>}
          <div className="drow-actions">
            <span className="drow-meta">{d.words} words · {MODE_LABEL[d.mode]} · {d.totalMs ? `${(d.totalMs / 1000).toFixed(2)} s` : "—"}</span>
            {d.audioMs && <button type="button" className="text-btn" onClick={() => bridge.replay(d.id)}><Play className="size-3.5" strokeWidth={2} />Play</button>}
            <button type="button" className="text-btn" onClick={() => navigator.clipboard?.writeText(d.text)}><Copy className="size-3.5" strokeWidth={1.9} />Copy</button>
            <button type="button" className="text-btn" onClick={() => bridge.pasteAgain(d.id)}><RotateCw className="size-3.5" strokeWidth={1.9} />Paste again</button>
          </div>
        </div>
      </Collapse>
    </div>
  );
}
