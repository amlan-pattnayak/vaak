// One dictation: when, the outcome mark, where it went, the mode, the first line, and a play chip while the audio
// is still kept. Opens in place (the row's colour changes across its full width; no card) to show the whole text,
// why it fell back if it did, and what can be done with it.
import { AppWindow, ChevronDown, Copy, Globe, MessageSquare, Play, RotateCw, SquarePen, SquareTerminal } from "lucide-react";
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { MODE_LABEL, useBridge, type Dictation } from "@/data";
import { cn } from "@/lib/utils";
import { Collapse } from "./collapse";

const KIND = { terminal: SquareTerminal, editor: SquarePen, browser: Globe, chat: MessageSquare } as const;
const OUTCOME = { pasted: "Pasted", clipboard: "On the clipboard", failed: "Not pasted" } as const;

export const time = (iso: string) => new Date(iso).toLocaleTimeString("en-GB", { hour: "2-digit", minute: "2-digit" });
/** "Paste elsewhere" and "Play" copy the text rather than paste it: the window in front is this one. */
const COPIED = "Copied — press Ctrl+V where you want it";

const secs = (ms: number) => { const t = Math.round(ms / 1000); return `${Math.floor(t / 60)}:${String(t % 60).padStart(2, "0")}`; };

export function OutcomeMark({ outcome }: { outcome: Dictation["outcome"] }) {
  return <span className="outcome" data-outcome={outcome} role="img" aria-label={OUTCOME[outcome]} title={OUTCOME[outcome]} />;
}

/** Long dictations open clamped to 6 lines (~9.3em at 1.55 line-height), so one row never pushes the rest off the page;
 *  "Show all" expands to the measured scrollHeight on the same --spring curve as row collapse. */
const LONG_WORDS = 70;
const CLAMP_PX = Math.round(14 * 1.55 * 6); // 6 lines of 14px / 1.55

export function DictationRow({ d, open, onToggle }: { d: Dictation; open: boolean; onToggle: () => void }) {
  const bridge = useBridge();
  const [all, setAll] = useState(false);
  const textRef = useRef<HTMLParagraphElement>(null);
  const [fullHeight, setFullHeight] = useState<number>(CLAMP_PX);
  const long = d.words > LONG_WORDS;
  const Icon = KIND[d.kind] ?? AppWindow;
  // A short line in place of the row's meta, after Paste elsewhere / Play.
  const [flash, setFlash] = useState<string | null>(null);
  const flashTimer = useRef<number | undefined>(undefined);
  const say = (msg: string, ms: number | null = 2800) => {
    window.clearTimeout(flashTimer.current);
    setFlash(msg);
    if (ms !== null) flashTimer.current = window.setTimeout(() => setFlash(null), ms);
  };
  useEffect(() => () => window.clearTimeout(flashTimer.current), []);

  const pasteAgain = () => {
    bridge.pasteAgain(d.id).then(() => say(COPIED), () => say("Couldn't copy it — use Copy instead"));
  };
  // Replay transcribes the audio again, which can outlast the Settings→vaak request timeout;
  // vaak still copies it then, and its pill says so.
  const replay = () => {
    say("Transcribing again…", null);
    bridge.replay(d.id).then(
      () => say(COPIED),
      (e) => say(String(e).includes("timed out") ? "Still working — vaak's pill says when it's copied" : "Couldn't transcribe it again — Paste elsewhere copies the saved text"),
    );
  };

  const measure = () => {
    if (textRef.current) setFullHeight(Math.max(CLAMP_PX, textRef.current.scrollHeight));
  };
  useLayoutEffect(() => {
    if (open && long) measure();
  }, [open, all, long, d.text]);
  useEffect(() => {
    if (!open || !long || !textRef.current) return;
    const ro = new ResizeObserver(measure);
    ro.observe(textRef.current);
    return () => ro.disconnect();
  }, [open, long]);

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
          {long ? (
            <div className="drow-expand" data-expanded={all || undefined} style={{ height: all ? `${fullHeight}px` : `${CLAMP_PX}px` }}>
              <p ref={textRef} className={cn("drow-full", d.mode === "shell-translate" && "font-mono text-[13px]")}>{d.text}</p>
            </div>
          ) : (
            <p className={cn("drow-full", d.mode === "shell-translate" && "font-mono text-[13px]")}>{d.text}</p>
          )}
          {long && (
            <button type="button" className="text-btn -ml-2 self-start text-muted-foreground" onClick={() => { measure(); setAll(!all); }}>
              {all ? "Show less" : `Show all ${d.words} words`}
            </button>
          )}
          {d.note && <p className="drow-note" data-outcome={d.outcome}><OutcomeMark outcome={d.outcome} />{d.note}</p>}
          <div className="drow-actions">
            <span className="drow-meta" aria-live="polite">{flash ?? <>{d.words} words · {MODE_LABEL[d.mode]} · {d.totalMs ? `${(d.totalMs / 1000).toFixed(2)} s` : "—"}</>}</span>
            {d.audioMs && <button type="button" className="text-btn" title="Transcribe the audio again in its mode and copy the result" onClick={replay}><Play className="size-3.5" strokeWidth={2} />Play</button>}
            <button type="button" className="text-btn" onClick={() => navigator.clipboard?.writeText(d.text)}><Copy className="size-3.5" strokeWidth={1.9} />Copy</button>
            <button type="button" className="text-btn" title="Copy it, then press Ctrl+V where you want it" onClick={pasteAgain}><RotateCw className="size-3.5" strokeWidth={1.9} />Paste elsewhere</button>
          </div>
        </div>
      </Collapse>
    </div>
  );
}
