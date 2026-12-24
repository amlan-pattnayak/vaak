// The window: a sidebar of plain pages and one page beside it. The window itself never scrolls; the page does,
// with a floating bar. The sidebar's foot carries vaak's state (the lamp) and the theme choice.
import { useEffect, useState } from "react";
import { BookA, ChevronRight, Cpu, History, House, Info, Keyboard, Loader2, Monitor, Moon, Palette, PanelLeftClose, PanelLeftOpen, Power, Question, Search, ShieldCheck, Stethoscope, Sun, TriangleAlert, WandSparkles } from "@/components/icons";
import { useCollapsed } from "@/lib/sidebar";
import { Tooltip, TooltipContent, TooltipTrigger } from "./ui/tooltip";
import { useBridge } from "@/data";
import { useLoad } from "@/lib/use";
import { launchVaakWithProgress, useStartup } from "@/lib/startup";
import { triggerStartupUpdateCheck, useUpdater } from "@/lib/updater";
import { blockingOf, issuesOf } from "@/lib/issues";
import { Button } from "./ui/button";
import { FloatingScroll } from "./floating-scroll";
import { Segmented } from "./segmented";
import { Lamp } from "./pill";
import { VaakWordmark } from "./wordmark";
import { QuickJump } from "./quick-jump";
import { useAppearance, type Appearance } from "@/lib/appearance";
import { direction } from "@/lib/direction";
import { setBlock, useSim } from "@/lib/sim";
import { cn } from "@/lib/utils";

export type PageId = "home" | "history" | "modes" | "dictionary" | "input" | "models" | "privacy" | "appearance" | "diagnostics" | "help" | "about";

export const PAGES: { id: PageId; label: string; icon: typeof House; group: string }[] = [
  { id: "home", label: "Home", icon: House, group: "Daily" },
  { id: "history", label: "History", icon: History, group: "Daily" },
  { id: "modes", label: "Modes", icon: WandSparkles, group: "Dictation" },
  { id: "dictionary", label: "Dictionary", icon: BookA, group: "Dictation" },
  { id: "input", label: "Input", icon: Keyboard, group: "Dictation" },
  { id: "models", label: "Models", icon: Cpu, group: "Engine" },
  { id: "privacy", label: "Privacy & cloud", icon: ShieldCheck, group: "Engine" },
  { id: "appearance", label: "Appearance", icon: Palette, group: "App" },
  { id: "diagnostics", label: "Diagnostics", icon: Stethoscope, group: "App" },
  { id: "help", label: "Help & guide", icon: Question, group: "App" },
  { id: "about", label: "About", icon: Info, group: "App" },
];

const NAV_GROUPS = ["Daily", "Dictation", "Engine", "App"] as const;

const THEME: Record<Appearance, { label: string; icon: typeof Sun }> = {
  auto: { label: "Auto", icon: Monitor }, light: { label: "Light", icon: Sun }, dark: { label: "Dark", icon: Moon },
};

export function Wordmark() {
  return direction === "headline"
    ? <span className="wordmark wordmark-h"><span lang="sa" className="wm-deva">वाक्</span><span className="wm-latin">vaak</span></span>
    : <span className="wordmark wordmark-t"><VaakWordmark /></span>;
}

const NEXT_THEME: Record<Appearance, Appearance> = { auto: "light", light: "dark", dark: "auto" };

/** A tooltip only when there's something to say (collapsed labels); otherwise just the child. */
function Tip({ label, side, children }: { label?: string; side?: "right" | "top"; children: React.ReactElement }) {
  if (!label) return children;
  return (
    <Tooltip>
      <TooltipTrigger render={children} />
      <TooltipContent side={side}>{label}</TooltipContent>
    </Tooltip>
  );
}

/** One line: what vaak is doing, or the worst thing wrong. It never says "Ready" while something needs a look, or
 *  while the models are still loading. Collapsed, only its mark shows, so the whole line becomes its tooltip; sleeping
 *  is the grey ring the strips use (a moon read as the theme button below it). */
function StatusLine({ collapsed }: { collapsed: boolean }) {
  const { phase } = useSim();
  const [status] = useLoad((b) => b.status());
  const [packs] = useLoad((b) => b.packs());
  const startup = useStartup();
  const issues = status ? issuesOf(status, packs) : [];
  const problem = issues.find((i) => i.kind === "problem");
  const busy = phase === "listening" || phase === "processing" || phase === "warming";
  const starting = startup.stage === "launching" || startup.stage === "ipc" || startup.stage === "speech";
  const speech = status?.running ? status.speech.state : undefined;
  const sleeping = !busy && speech === "sleeping";
  const loading = !busy && speech === "loading";

  let mark: React.ReactNode, text: string, detail: string | undefined;
  if (starting) {
    mark = <Loader2 className="size-3.5 shrink-0 animate-spin text-muted-foreground" weight="bold" />;
    text = "Starting…";
  } else if (status && !status.running) {
    mark = <Power className="size-3.5 text-subtle-foreground" weight="bold" />;
    text = "Not running";
  } else if (problem && !busy && !loading) {
    mark = <TriangleAlert className="size-3.5" weight="bold" />;
    text = problem.blocking ? "Can't dictate" : "Needs a look";
  } else {
    text = phase === "listening" ? "Listening"
      : phase === "processing" ? "Writing"
        : phase === "warming" || loading ? "Loading models"
          : sleeping ? "Paused"
            : "Ready";
    detail = sleeping ? "idle" : text === "Ready" ? "on this PC" : undefined; // longer labels would wrap
    mark = sleeping
      ? <span className="status-dot-off" aria-hidden />
      : loading
        ? <Lamp phase="warming" />
        : !busy && status?.running
          ? <span className="status-dot-ok" aria-hidden />
          : <Lamp phase={phase === "done" || phase === "warning" ? "ready" : phase} />;
  }
  return (
    <Tip label={collapsed ? (detail ? `${text} · ${detail}` : text) : undefined} side="right">
      <div className="status-line" data-phase={phase} tabIndex={collapsed ? 0 : undefined}>
        {mark}
        <span className="status-text font-medium text-foreground">{text}</span>
        {detail && <span className="status-text text-subtle-foreground">· {detail}</span>}
      </div>
    </Tip>
  );
}

/** On every page while vaak is off: settings still save, and say so. */
function OffBand() {
  const b = useBridge();
  const [status] = useLoad((x) => x.status());
  const startup = useStartup();
  const starting = startup.stage === "launching" || startup.stage === "ipc" || startup.stage === "speech";
  if (!status || status.running) return null;
  return (
    <div className="off-band" role="status">
      {starting
        ? <Loader2 className="size-4 shrink-0 animate-spin text-muted-foreground" />
        : <Power className="size-4 shrink-0" />}
      <span className="flex-1">
        {starting
          ? <><b className="font-semibold">Starting vaak…</b> Launching daemon and warming up the speech engine.</>
          : <><b className="font-semibold">vaak isn't running.</b> Changes save now and apply when it starts.</>}
      </span>
      <Button size="sm" disabled={starting} onClick={() => launchVaakWithProgress(b)}>
        {starting ? "Starting…" : "Start vaak"}
      </Button>
    </div>
  );
}

export function Shell({ page, route = page, onPage, children }: { page: PageId; route?: string; onPage: (p: PageId, sub?: string) => void; children: React.ReactNode }) {
  const b = useBridge();
  const [a, setA] = useAppearance();
  const [collapsed, setCollapsed] = useCollapsed();
  const [jumpOpen, setJumpOpen] = useState(false);
  const upd = useUpdater();
  const hasUpdate = Boolean(upd.result?.updateAvailable && upd.result.latest);
  // whichever page is open, a pretend dictation must hit the same wall the real one would
  const [status] = useLoad((x) => x.status());
  const blockPill = status ? blockingOf(issuesOf(status))?.pill ?? null : null;
  useEffect(() => { if (status) setBlock(!status.running ? "off" : blockPill); }, [status, blockPill]);
  useEffect(() => { triggerStartupUpdateCheck(b); }, [b]);
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        setJumpOpen((v) => !v);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);
  return (
    <div className="shell" data-collapsed={collapsed || undefined}>
      {/* Headline: one rule across the whole window; the wordmark and each page title hang from it */}
      {direction === "headline" && <div className="h-topline" aria-hidden />}
      <nav aria-label="Pages" className="sidebar">
        <div className="sidebar-head">
          <span className="sidebar-wordmark"><Wordmark /></span>
          <Tip label={collapsed ? "Expand the sidebar · Ctrl+B" : "Collapse the sidebar · Ctrl+B"} side="right">
            <button type="button" className="icon-btn sidebar-toggle" aria-label={collapsed ? "Expand the sidebar" : "Collapse the sidebar"} aria-expanded={!collapsed}
              onClick={() => setCollapsed(!collapsed)}>
              {collapsed ? <PanelLeftOpen className="size-[18px]" /> : <PanelLeftClose className="size-[18px]" />}
            </button>
          </Tip>
        </div>
        <Tip label={collapsed ? "Quick jump · Ctrl+K" : undefined} side="right">
          <button type="button" className="nav-jump" onClick={() => setJumpOpen(true)} aria-label="Quick jump (Ctrl+K)">
            <Search className="size-[15px] shrink-0 text-subtle-foreground" />
            {!collapsed && <span className="nav-label flex-1 truncate text-left">Jump to…</span>}
            {!collapsed && <span className="nav-jump-kbd">Ctrl K</span>}
          </button>
        </Tip>
        <div className="sidebar-nav flex min-h-0 flex-1 flex-col overflow-y-auto py-1">
          {NAV_GROUPS.map((group, gi) => (
            <div key={group} className={cn("flex flex-col gap-0.5", gi > 0 && "mt-2.5")}>
              {!collapsed
                ? <span className="nav-group-label">{group}</span>
                : gi > 0 && <span className="nav-group-sep" aria-hidden />}
              {PAGES.filter((p) => p.group === group).map((p) => {
                const Icon = p.icon, here = p.id === page;
                const showUpdBadge = p.id === "about" && hasUpdate;
                return (
                  <Tip key={p.id} label={collapsed ? (showUpdBadge ? `${p.label} · Update available` : p.label) : undefined} side="right">
                    <button type="button" onClick={() => onPage(p.id)} aria-current={here ? "page" : undefined} aria-label={collapsed ? p.label : undefined}
                      className={cn("nav-item", here && "nav-here")}>
                      <Icon className="size-[17px] shrink-0" />
                      <span className="nav-label truncate">{p.label}</span>
                      {!collapsed && showUpdBadge && <span className="nav-badge-dot">Update</span>}
                    </button>
                  </Tip>
                );
              })}
            </div>
          ))}
        </div>
        <div className="sidebar-foot">
          {!collapsed && hasUpdate && upd.result?.latest && page !== "about" && (
            <button type="button" className="sidebar-update-cue" onClick={() => onPage("about")}>
              <span className="flex items-center gap-1.5 min-w-0">
                <span className="status-dot-ok" aria-hidden />
                <span className="truncate"><strong className="font-medium">{upd.result.latest.tag}</strong> available</span>
              </span>
              <ChevronRight className="size-3 shrink-0 text-subtle-foreground" weight="bold" />
            </button>
          )}
          <StatusLine collapsed={collapsed} />
          {collapsed
            ? <Tip label={`${THEME[a].label} theme · click to change`} side="right">
                <button type="button" className="icon-btn theme-cycle" aria-label={`Theme: ${THEME[a].label}. Change`}
                  onClick={() => setA(NEXT_THEME[a])}>{(() => { const I = THEME[a].icon; return <I className="size-4" />; })()}</button>
              </Tip>
            : <Segmented id="theme" label="Theme" value={a} onValueChange={(v) => setA(v as Appearance)}
                options={(Object.keys(THEME) as Appearance[]).map((k) => { const I = THEME[k].icon; return { value: k, name: `${THEME[k].label} theme`, label: <I className="size-4" /> }; })} />}
        </div>
      </nav>
      <main className="page-pane">
        <FloatingScroll className="h-full" resetKey={route}>
          {/* Home says it in its own headline, with the Start button there; every other page gets the band */}
          <div className="page-col">{page !== "home" && <OffBand />}{children}</div>
        </FloatingScroll>
      </main>
      <QuickJump open={jumpOpen} onClose={() => setJumpOpen(false)} onSelect={onPage} />
    </div>
  );
}
