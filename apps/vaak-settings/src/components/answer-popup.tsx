import { useEffect, useState } from "react";
import { Check, Copy, Sparkles, X } from "lucide-react";
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { Button } from "@/components/ui/button";

export interface AnswerData {
  title: string;
  body: string;
}

export function AnswerPopup({ data }: { data: AnswerData }) {
  const [copied, setCopied] = useState(false);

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
    <div className="box-border flex h-screen w-screen flex-col border border-border bg-background text-foreground select-none overflow-hidden">
      <div
        data-tauri-drag-region
        onMouseDown={(e) => {
          if (e.button === 0 && !(e.target as HTMLElement).closest("button")) {
            getCurrentWindow().startDragging().catch(() => {});
          }
        }}
        className="flex h-11 shrink-0 cursor-grab active:cursor-grabbing items-center gap-2.5 border-b border-border px-4"
      >
        <Sparkles className="pointer-events-none size-4 shrink-0 text-muted-foreground" strokeWidth={1.8} />
        <span data-tauri-drag-region className="pointer-events-none flex-1 truncate text-[13.5px] font-semibold">
          {data.title}
        </span>
        <button
          type="button"
          className="icon-btn"
          aria-label="Close (Esc)"
          onClick={close}
        >
          <X className="size-4" strokeWidth={1.9} />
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
            {copied ? <Check className="size-3.5 text-[var(--vaak-level)]" strokeWidth={2.2} /> : <Copy className="size-3.5" strokeWidth={1.9} />}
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
