// History: the dictations vaak keeps (up to 50), newest first, grouped by day. Audio is kept for the newest few, so
// only those rows have a play chip. A row opens in place. The newest 25 show, then "Show more" adds the next 25 below
// (not pages: each new dictation would shift every page). Empty has two meanings and two states: nothing yet, or
// history turned off.
import { useMemo, useState } from "react";
import { History as HistoryIcon, Search } from "@/components/icons";
import { type Dictation } from "@/data";
import { useLoad } from "@/lib/use";
import { direction } from "@/lib/direction";
import { PageHeader } from "@/components/rows";
import { PageSkeleton } from "@/components/skeleton";
import { DictationRow } from "@/components/dictation-row";
import { Pill } from "@/components/pill";
import { KeyChips } from "@/components/hotkey";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { PAGE_SIZE, ShowMore } from "@/components/pager";
import type { PageId } from "@/components/shell";

type HistoryFilter = "all" | "audio" | "pasted" | "clipboard";

function dayLabel(iso: string) {
  const d = new Date(iso), now = new Date();
  const day = (x: Date) => new Date(x.getFullYear(), x.getMonth(), x.getDate()).getTime();
  const diff = Math.round((day(now) - day(d)) / 86_400_000);
  return diff === 0 ? "Today" : diff === 1 ? "Yesterday" : d.toLocaleDateString("en-GB", { weekday: "long", day: "numeric", month: "long" });
}

export function History({ go, initialOpen = "d8" }: { go: (p: PageId) => void; initialOpen?: string }) {
  const [items] = useLoad((b) => b.history());
  const [limits] = useLoad((b) => b.keepLimits());
  const [input] = useLoad((b) => b.input());
  const [pill] = useLoad((b) => b.pill());
  const [open, setOpen] = useState<string | null>(initialOpen);
  const [query, setQuery] = useState("");
  const [filter, setFilter] = useState<HistoryFilter>("all");
  const [shown, setShown] = useState(PAGE_SIZE);
  const [revealInitial, setRevealInitial] = useState(true);

  const filtered = useMemo(() => {
    if (!items) return [];
    const q = query.trim().toLowerCase();
    return items.filter((d) => {
      if (filter === "audio" && !d.audioMs) return false;
      if (filter === "pasted" && d.outcome !== "pasted") return false;
      if (filter === "clipboard" && d.outcome !== "clipboard") return false;
      if (!q) return true;
      return (
        d.text.toLowerCase().includes(q) ||
        d.app.toLowerCase().includes(q) ||
        (d.detail?.toLowerCase().includes(q) ?? false) ||
        d.mode.toLowerCase().includes(q)
      );
    });
  }, [items, query, filter]);

  if (!items || !limits) return <PageSkeleton title="History" groups={[5]} />;
  // a dictation opened from elsewhere (Home) is always within what shows until the user collapses
  const initialMin = revealInitial ? filtered.findIndex((d) => d.id === initialOpen) + 1 : 0;
  const limit = Math.max(shown, initialMin);
  const visibleCount = Math.min(limit, filtered.length);
  const days = new Map<string, Dictation[]>();
  filtered.slice(0, limit).forEach((d) => { const k = dayLabel(d.at); days.set(k, [...(days.get(k) ?? []), d]); });

  if (limits.text === 0)
    return (
      <>
        <PageHeader title="History" />
        <div className="empty">
          <HistoryIcon className="size-6 text-subtle-foreground" />
          <h2 className="empty-title">History is off</h2>
          <p className="empty-sub">vaak doesn't keep anything you dictate, so there's nothing to replay or copy. You can turn it on in Privacy &amp; cloud.</p>
          <Button variant="outline" size="sm" onClick={() => go("privacy")}>Open Privacy &amp; cloud</Button>
        </div>
      </>
    );

  return (
    <>
      <PageHeader title="History" sub={`vaak keeps your last ${limits.text} dictations, and the audio for the last ${limits.audio}.`} />
      {items.length > 0 && (
        <div className="filter-bar">
          <div className="filter-search">
            <Search className="filter-search-icon size-3.5" weight="bold" />
            <Input
              value={query}
              onChange={(e) => { setQuery(e.target.value); setShown(PAGE_SIZE); }}
              placeholder="Filter by text, app, or mode…"
              aria-label="Filter history"
            />
          </div>
          <div className="filter-pills" role="group" aria-label="Filter dictations">
            {(
              [
                ["all", "All"],
                ["audio", "With audio"],
                ["pasted", "Pasted"],
                ["clipboard", "Clipboard"],
              ] as const
            ).map(([id, label]) => (
              <button
                key={id}
                type="button"
                className="filter-pill"
                data-active={filter === id ? "" : undefined}
                onClick={() => { setFilter(id); setShown(PAGE_SIZE); }}
              >
                {label}
              </button>
            ))}
          </div>
        </div>
      )}
      {items.length > 0 && filtered.length === 0 && (
        <p className="py-8 text-center text-sm text-muted-foreground">No dictations match your filter.</p>
      )}
      {items.length === 0 && (
        <div className="empty">
          <Pill variant={direction} theme={pill?.theme} phase="done" target="notepad" words={12} />
          <h2 className="empty-title">Nothing here yet</h2>
          <p className="empty-sub">
            Hold {input ? <KeyChips keys={input.dictate.keys} /> : "Right Alt"} in any app and speak. Each dictation shows up here, newest first,
            so you can read it again, replay it or copy it.
          </p>
        </div>
      )}
      {[...days].map(([label, list]) => (
        <section key={label} className="group-block">
          <h2 className="group-label">{label}</h2>
          <div className="rows rows-flush">
            {list.map((d) => <DictationRow key={d.id} d={d} open={open === d.id} onToggle={() => setOpen(open === d.id ? null : d.id)} />)}
          </div>
        </section>
      ))}
      <ShowMore
        left={filtered.length - limit}
        onMore={() => setShown(limit + PAGE_SIZE)}
        canShowLess={visibleCount > PAGE_SIZE}
        onLess={() => {
          setRevealInitial(false);
          setShown(PAGE_SIZE);
        }}
      />
    </>
  );
}
