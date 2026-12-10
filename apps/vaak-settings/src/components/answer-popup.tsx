import { useEffect, useState } from "react";
import { Check, Copy, Sparkles, X } from "@/components/icons";
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { Button } from "@/components/ui/button";
import { cn } from "@/lib/utils";

export interface AnswerData {
  title: string;
  body: string;
}

/** The page's border colour as plain RGB: the token composited over the background on a 1×1 canvas, since the
 *  window border takes no alpha and the token may be translucent or oklch. */
function borderRgb(): [number, number, number] | null {
  // a probe with the border and background tokens (the popup's own border goes transparent once Windows draws one)
  const probe = document.createElement("span");
  probe.className = "border border-border bg-background";
  probe.style.position = "fixed";
  document.body.appendChild(probe);
  const cs = getComputedStyle(probe);
  const [bg, line] = [cs.backgroundColor, cs.borderTopColor];
  probe.remove();
  const ctx = document.createElement("canvas").getContext("2d");
  if (!ctx) return null;
  ctx.canvas.width = ctx.canvas.height = 1;
  ctx.fillStyle = bg;
  ctx.fillRect(0, 0, 1, 1);
  ctx.fillStyle = line;
  ctx.fillRect(0, 0, 1, 1);
  const [r, g, b] = ctx.getImageData(0, 0, 1, 1).data;
  return [r, g, b];
}

export function AnswerPopup({ data }: { data: AnswerData }) {
  const [copied, setCopied] = useState(false);
  // Windows 11 rounds the window and draws a 1 px border along the curve; given the page's colour, that border is
  // the one edge, the same weight all round. A CSS border would be cut at the corners and look faded there. Where
  // Windows can't (Windows 10, other systems) the page keeps its own border.
  const [nativeBorder, setNativeBorder] = useState(false);
  useEffect(() => {
    const apply = () => {
      const rgb = borderRgb();
      if (!rgb) return;
      invoke<boolean>("set_window_border", { r: rgb[0], g: rgb[1], b: rgb[2] }).then(setNativeBorder).catch(() => setNativeBorder(false));
    };
    apply();
    const dark = window.matchMedia("(prefers-color-scheme: dark)");
    const seen = new MutationObserver(apply);
    seen.observe(document.documentElement, { attributes: true, attributeFilter: ["class", "style", "data-theme"] });
    dark.addEventListener("change", apply);
    return () => { seen.disconnect(); dark.removeEventListener("change", apply); };
  }, []);

  const close = () => {
    invoke("close_window").catch(() => window.close());
  };

  const copy = async () => {
    try {
      await navigator.clipboard.writeText(data.body);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1400);
    } catch {
      // Fallback: already copied by vaak daemon.
    }
  };

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        close();
      } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "c" && !window.getSelection()?.toString()) {
        e.preventDefault();
        copy();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [data.body]);

  return (
    <div className={cn("box-border flex h-screen w-screen flex-col border border-border bg-background text-foreground select-none overflow-hidden", nativeBorder && "border-transparent")}>
      <div
        data-tauri-drag-region
        onMouseDown={(e) => {
          if (e.button === 0 && !(e.target as HTMLElement).closest("button")) {
            getCurrentWindow().startDragging().catch(() => {});
          }
        }}
        className="flex h-11 shrink-0 cursor-grab active:cursor-grabbing items-center gap-2.5 border-b border-border px-4"
      >
        <Sparkles className="pointer-events-none size-4 shrink-0 text-muted-foreground" />
        <span data-tauri-drag-region className="pointer-events-none flex-1 truncate text-[13.5px] font-semibold">
          {data.title}
        </span>
        <button
          type="button"
          className="icon-btn"
          aria-label="Close (Esc)"
          onClick={close}
        >
          <X className="size-4" />
        </button>
      </div>

      <div className="min-h-0 flex-1 overflow-y-auto px-4 py-3.5 select-text">
        <p className="whitespace-pre-wrap text-[13.5px] leading-relaxed text-foreground">
          {data.body}
        </p>
      </div>

      <div className="flex h-12 shrink-0 items-center justify-between gap-2 border-t border-border bg-card/50 px-4">
        <span className="inline-flex items-center gap-1.5 text-xs text-muted-foreground">
          <span className="status-dot-ok" aria-hidden />
          Copied to clipboard
        </span>
        <div className="flex items-center gap-2">
          <Button variant="outline" size="sm" onClick={copy}>
            {copied ? <Check className="size-3.5 text-[var(--vaak-level)]" weight="bold" /> : <Copy className="size-3.5" weight="bold" />}
            {copied ? "Copied" : "Copy"}
          </Button>
          <Button variant="primary" size="sm" onClick={close}>
            Done <span className="ml-1 font-mono text-[10.5px] opacity-75">Esc</span>
          </Button>
        </div>
      </div>
    </div>
  );
}
