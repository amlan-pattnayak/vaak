// Modes: an overview (how vaak picks a mode, a row for each list, and the fallback mode) that fits one window, and a
// sub-page per list: your modes (examples, instructions, custom modes), app rules, terminal-command rules, voice
// actions. A sub-page's title carries "Modes /" as the way back; its address is #/modes/<sub>.
import { useEffect, useMemo, useState, type ReactNode } from "react";
import { Confirm } from "@/components/confirm";
import {
  AppWindow,
  ArrowRight,
  Bot,
  ChevronDown,
  Code2,
  Check,
  FileText,
  FolderOpen,
  Globe,
  Lock,
  Mail,
  MessageSquare,
  Music,
  Plus,
  Quote,
  Search,
  Sliders,
  Sparkles,
  SquareTerminal,
  Terminal,
  Trash2,
  TriangleAlert,
  WandSparkles,
  X,
  Zap,
  type LucideIcon,
} from "@/components/icons";
import {
  HOTKEYS,
  modeLabel,
  useBridge,
  type Mode,
  type ModeId,
  type ModeRule,
  type ModesSettings,
  type PluginInfo,
  type TryKey,
  type TryOutcome,
  type TryWindow,
} from "@/data";
import { useLoad } from "@/lib/use";
import { leftOut, packMistakes } from "@/lib/issues";
import { ScrollArea } from "@/components/ui/scroll-area";
import { Group, PageHeader, Row } from "@/components/rows";
import type { PageId } from "@/components/shell";
import { PageSkeleton } from "@/components/skeleton";
import { Choice } from "@/components/choice";
import { KeyChips } from "@/components/hotkey";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Switch } from "@/components/ui/switch";
import { Textarea } from "@/components/ui/field";
import { cn } from "@/lib/utils";
import { Collapse } from "@/components/collapse";

const EXAMPLES: Record<string, { said: string; out: string }> = {
  prose: {
    said: "um hey can we move the standup to uh three thirty actually four pm",
    out: "Hey, can we move the standup to 4:00 PM?",
  },
  raw: {
    said: "uh check koramangala delivery status on vaak",
    out: "Check Koramangala delivery status on vaak.",
  },
  "agent-light": {
    said: "um refactor audio dot rs to uh reopen the stream on error",
    out: "Refactor audio.rs to reopen the stream on error.",
  },
  "agent-structured": {
    said: "we need to add a plugin for youtube search, don't touch comments, only run when browsing",
    out: "Goal: Add YouTube search plugin.\nConstraints: Skip editable focus (comments); trigger only while browsing.",
  },
  "shell-translate": {
    said: "find all rust files modified in the last two days",
    out: "find . -name '*.rs' -mtime -2",
  },
};

const MODE_ICON: Record<string, LucideIcon> = {
  prose: FileText,
  raw: Quote,
  "agent-light": Bot,
  "agent-structured": Sparkles,
  "shell-translate": Terminal,
};

function ruleIcon(r: ModeRule): LucideIcon {
  if (r.kind === "pane") return SquareTerminal;
  const key = `${r.match} ${r.name}`.toLowerCase();
  if (/rex|wezterm|windowsterminal|wt\.exe|ghostty|alacritty|kitty|iterm|powershell|pwsh|cmd|bash|zsh|terminal|herdr|zellij|tmux/.test(key)) return SquareTerminal;
  if (/chrome|edge|firefox|brave|arc|opera|safari|browser/.test(key)) return Globe;
  if (/code|cursor|windsurf|zed|idea|pycharm|nvim|vim|sublime|emacs/.test(key)) return Code2;
  if (/slack|discord|teams|telegram|whatsapp|signal|messages|mail|outlook/.test(key)) return MessageSquare;
  return AppWindow;
}

type ModeFilter = "all" | "active" | "custom";

export type ModesSub = "list" | "apps" | "panes" | "voice";
const SUBS: Record<ModesSub, { title: string; sub: string }> = {
  list: { title: "Your modes", sub: "What each mode does to your words, and the instructions it sends with them. Create your own." },
  apps: { title: "Apps and terminals", sub: "Which mode each app uses." },
  panes: { title: "Inside terminal panes", sub: "Which mode a program running inside a terminal uses, such as claude or nvim. It beats the terminal's own rule." },
  voice: { title: "Voice actions", sub: "Spoken commands, such as “search …” in YouTube." },
};
const count = (n: number, one: string) => `${n} ${n === 1 ? one : `${one}s`}`;

export function Modes({ sub: subRoute, go }: { sub?: string; go: (p: PageId, sub?: string) => void }) {
  const b = useBridge();
  const [s, setS] = useLoad((x) => x.modes());
  const [report, setReport] = useLoad((x) => x.packs());
  const [about] = useLoad((x) => x.about());
  const plugins = report?.packs;
  const [status] = useLoad((x) => x.status());
  const [input] = useLoad((x) => x.input());
  const [open, setOpen] = useState<ModeId | null>(null);
  const [openPlugin, setOpenPlugin] = useState<string | null>(null);
  const [query, setQuery] = useState("");
  const [filter, setFilter] = useState<ModeFilter>("all");

  const filteredModes = useMemo(() => {
    if (!s) return [];
    const q = query.trim().toLowerCase();
    return s.modes.filter((m) => {
      const usedCount = s.rules.filter((r) => r.mode === m.id).length;
      const isActive = s.defaultMode === m.id || usedCount > 0 || m.id === "agent-structured";
      if (filter === "active" && !isActive) return false;
      if (filter === "custom" && !m.custom) return false;
      if (!q) return true;
      const lbl = modeLabel(m.id, s.modes).toLowerCase();
      return lbl.includes(q) || m.id.toLowerCase().includes(q) || m.summary.toLowerCase().includes(q);
    });
  }, [s, query, filter]);

  if (!s || !status || !input) return <PageSkeleton title="Modes" groups={[5, 1, 3]} />;

  const modeItems = s.modes.map((m) => ({ value: m.id, label: modeLabel(m.id, s.modes) }));
  const save = (next: ModesSettings) => { setS(next); b.setModes(next); };
  const setRule = (r: ModeRule, mode: ModeId) => save({ ...s, rules: s.rules.map((x) => (x === r ? { ...x, mode } : x)) });
  const removeRule = (r: ModeRule) => save({ ...s, rules: s.rules.filter((x) => x !== r) });
  const addRule = (r: ModeRule) => save({
    ...s,
    rules: [...s.rules.filter((x) => !(x.kind === r.kind && x.match.toLowerCase() === r.match.toLowerCase())), r],
  });
  const addCustomMode = (m: Mode) => {
    save({ ...s, modes: [...s.modes, m] });
    setOpen(m.id);
  };
  const deleteCustomMode = (id: ModeId) => {
    const nextDefault = s.defaultMode === id ? "prose" : s.defaultMode;
    save({
      defaultMode: nextDefault,
      rules: s.rules.map((r) => (r.mode === id ? { ...r, mode: nextDefault } : r)),
      modes: s.modes.filter((m) => m.id !== id),
    });
    if (open === id) setOpen(null);
  };

  const panes = s.rules.filter((r) => r.kind === "pane");
  const apps = s.rules.filter((r) => r.kind === "app");
  const bridgeReady = status.wsl === "connected";

  // A folder holding only files that are not packs still has something to show: why they are not.
  const hasPackFiles = (report?.packs.length ?? 0) + (report?.unread.length ?? 0) > 0;
  const sub = (subRoute && subRoute in SUBS && (subRoute !== "voice" || hasPackFiles) ? subRoute : null) as ModesSub | null;
  const pluginsOn = plugins?.filter((p) => p.enabled).length ?? 0;
  const packProblems = report ? packMistakes(report) : 0;

  if (sub)
    return (
      <>
        <PageHeader title={SUBS[sub].title} parent={{ label: "Modes", onClick: () => go("modes") }} sub={SUBS[sub].sub} />
        {sub === "list" && (
          <Group
            note={
              status.cleanup.provider === "none"
                ? "Clean-up model is currently off in Models — modes still remove fillers and apply your Dictionary, and their instructions take effect as soon as you turn clean-up on."
                : "Click any mode to see an example and edit the instructions sent with your words."
            }
          >
          <div className="filter-bar">
            <div className="relative flex-1 min-w-[180px]">
              <Search className="pointer-events-none absolute left-2.5 top-1/2 size-3.5 -translate-y-1/2 text-subtle-foreground" weight="bold" />
              <Input
                value={query}
                onChange={(e) => setQuery(e.target.value)}
                placeholder="Filter modes…"
                aria-label="Filter modes"
                className="h-8 pl-8 text-[13px]"
              />
            </div>
            {([
              ["all", "All"],
              ["active", "In use"],
              ["custom", "Custom"],
            ] as [ModeFilter, string][]).map(([id, label]) => (
              <button
                key={id}
                type="button"
                className="filter-pill"
                data-active={filter === id || undefined}
                onClick={() => setFilter(id)}
              >
                {label}
              </button>
            ))}
          </div>
          {filteredModes.length === 0 && (
            <div className="row">
              <span className="row-sub">No modes match that filter.</span>
              <button type="button" className="text-btn" onClick={() => { setQuery(""); setFilter("all"); }}>Reset</button>
            </div>
          )}
          {filteredModes.map((m) => (
            <ModeRow
              key={m.id}
              m={m}
              label={modeLabel(m.id, s.modes)}
              open={open === m.id}
              onToggle={() => setOpen(open === m.id ? null : m.id)}
              uses={s.rules.filter((r) => r.mode === m.id).length}
              isDefault={s.defaultMode === m.id}
              how={
                m.id === "agent-structured" ? (
                  <>Hold <KeyChips keys={input.structured.keys} /> to use Structured mode in any app.</>
                ) : undefined
              }
              onChange={(instructions) =>
                save({
                  ...s,
                  modes: s.modes.map((x) => (x.id === m.id ? { ...x, instructions, edited: instructions !== x.original } : x)),
                })
              }
              onDelete={m.custom ? () => deleteCustomMode(m.id) : undefined}
            />
          ))}
          <AddCustomMode existingIds={s.modes.map((m) => m.id)} onAdd={addCustomMode} />
          </Group>
        )}
        {sub === "apps" && (
          <Group note="Matches any desktop app or terminal (Rex, WezTerm, Windows Terminal, Ghostty, Chrome, VS Code, etc.).">
          {apps.map((r) => (
            <RuleRow key={r.match} r={r} modeItems={modeItems} onMode={(m) => setRule(r, m)} onRemove={() => removeRule(r)} />
          ))}
          <AddApp modeItems={modeItems} onAdd={addRule} taken={apps.map((a) => a.match.toLowerCase())} />
          </Group>
        )}
        {sub === "panes" && (
          <Group
            note={
              bridgeReady
                ? "Matches the foreground command running inside your terminal session (e.g. claude, codex, nvim, herdr). Overrides the terminal's rule."
                : undefined
            }
          >
          {!bridgeReady && (
            <Row
              icon={SquareTerminal}
              className="row-issue"
              title="Connect the WSL / Linux bridge to match inner commands"
              sub="Without the bridge, vaak matches the terminal window above instead of the specific tool running inside it."
            />
          )}
          {panes.map((r) => (
            <RuleRow key={r.match} r={r} modeItems={modeItems} disabled={!bridgeReady} onMode={(m) => setRule(r, m)} onRemove={() => removeRule(r)} />
          ))}
          <AddPane modeItems={modeItems} disabled={!bridgeReady} onAdd={addRule} />
          </Group>
        )}
        {sub === "voice" && report && plugins && (
          <>
          <TryCommand packs={plugins} />
          <Group
            label="Packs"
            action={about && (
              <Button variant="ghost" size="sm" className="group-action" onClick={() => b.openFolder(packsFolder(about.configDir))}>
                <FolderOpen weight="bold" />Open folder
              </Button>
            )}
            note="Each pack is a file in the plugins folder. A file you save takes effect at your next key press. When two commands both fit what you said, the longer one wins."
          >
          {plugins.map((p) => (
            <PluginRow
              key={p.id}
              p={p}
              open={openPlugin === p.id}
              onToggleOpen={() => setOpenPlugin(openPlugin === p.id ? null : p.id)}
              onOpenFile={() => b.openPackFile(p.file).catch(() => {})}
              onToggleEnabled={(enabled) => {
                setReport({ ...report, packs: plugins.map((x) => (x.id === p.id ? { ...x, enabled } : x)) });
                b.setPluginEnabled(p.id, enabled);
              }}
            />
          ))}
          {report.unread.map((f) => (
            <Row
              key={f.file}
              icon={TriangleAlert}
              title={<>{f.file}<span className="row-tag">Not a pack yet</span></>}
              sub={<>None of its commands are loaded. {f.why}</>}
              control={<Button variant="ghost" size="sm" onClick={() => b.openPackFile(f.file).catch(() => {})}>Open file</Button>}
            />
          ))}
          </Group>
          </>
        )}
      </>
    );

  return (
    <>
      <PageHeader
        title="Modes"
        sub="A mode controls how vaak shapes your words after speech-to-text. Pick a mode per app or terminal, or create your own."
      />

      <Group label="How vaak picks a mode"
        note={<>
          vaak checks these left to right, and the first match sets the mode. Holding <KeyChips keys={[HOTKEYS.structured.keys[1]]} /> as
          you press <KeyChips keys={[HOTKEYS.structured.keys[0]]} /> always picks <ModeBadge label={modeLabel("agent-structured", s.modes)} />.
        </>}>
        <div className="pipeline-strip" role="list" aria-label="Context to mode resolution order">
          <span className="pipeline-step">
            <SquareTerminal className="size-3.5 text-muted-foreground" weight="bold" />
            <span>1. Terminal command</span>
            <span className="pipeline-val">{panes.length} {panes.length === 1 ? "rule" : "rules"}</span>
          </span>
          <ArrowRight className="size-3.5 text-subtle-foreground" aria-hidden weight="bold" />
          <span className="pipeline-step">
            <AppWindow className="size-3.5 text-muted-foreground" weight="bold" />
            <span>2. App</span>
            <span className="pipeline-val">{apps.length} {apps.length === 1 ? "rule" : "rules"}</span>
          </span>
          <ArrowRight className="size-3.5 text-subtle-foreground" aria-hidden weight="bold" />
          <span className="pipeline-step">
            <FileText className="size-3.5 text-muted-foreground" weight="bold" />
            <span>3. Otherwise</span>
            <span className="pipeline-val">{modeLabel(s.defaultMode, s.modes)}</span>
          </span>
        </div>
      </Group>

      <Group label="Set up">
        <Row icon={WandSparkles} title="Your modes" sub="What each mode writes, and its instructions. Create your own."
          value={count(s.modes.length, "mode")} onOpen={() => go("modes", "list")} />
        <Row icon={AppWindow} title="Apps and terminals" sub="Which mode each app uses."
          value={count(apps.length, "rule")} onOpen={() => go("modes", "apps")} />
        <Row icon={SquareTerminal} title="Inside terminal panes" sub="Which mode claude, nvim or another program in a terminal uses."
          value={bridgeReady ? count(panes.length, "rule") : "Needs the WSL bridge"} onOpen={() => go("modes", "panes")} />
        {plugins && hasPackFiles && (
          <Row icon={Zap} title="Voice actions" sub="Spoken commands, such as “search …” in YouTube."
            value={`${pluginsOn} of ${plugins.length} on${packProblems ? ` · ${count(packProblems, "mistake")}` : ""}`} onOpen={() => go("modes", "voice")} />
        )}
      </Group>

      <Group label="Fallback mode">
        <Row
          title="When no app or command rule matches"
          sub="Used in every app and command without a rule."
          control={
            <Choice
              label="Default mode"
              width={150}
              value={s.defaultMode}
              items={modeItems}
              onChange={(v) => save({ ...s, defaultMode: v as ModeId })}
            />
          }
        />
      </Group>
    </>
  );
}

/** The plugins folder inside vaak's settings folder, with the separator that folder already uses. */
const packsFolder = (configDir: string) => `${configDir}${configDir.includes("\\") ? "\\" : "/"}plugins`;

/** A reason from vaak, as a sentence. */
const sentence = (why: string) => {
  const t = why.trim();
  return t.charAt(0).toUpperCase() + t.slice(1) + (/[.!?]$/.test(t) ? "" : ".");
};

/** The apps a command can be tried in: one for each pack made for an app, and another app. Whether it is a terminal is asked apart, since a pack may be made for one. */
function tryWindows(packs: PluginInfo[]): { value: string; label: string; window: Pick<TryWindow, "process" | "title"> }[] {
  const apps = packs
    .filter((p) => p.processes.length > 0 || p.windowTitles.length > 0)
    .map((p) => ({
      value: p.id,
      label: `In ${p.label}`,
      window: { process: p.processes[0] ?? "", title: p.windowTitles[0] ?? "" },
    }));
  return [...apps, { value: "-other", label: "In another app", window: { process: "another-app.exe", title: "" } }];
}

/** What one key would do with the words. */
function TryResult({ name, keys, result }: { name: string; keys: ReactNode; result?: TryKey }) {
  return (
    <ScrollArea className="h-full min-w-0">
    <div className="flex min-w-0 flex-col gap-1.5 pr-3">
      <div className="flex items-center gap-2 text-[12.5px] font-semibold text-muted-foreground">{keys}<span>{name}</span></div>
      {result?.plan ? (
        <>
          <div className="flex items-center gap-1.5 text-[13.5px] font-medium">
            <Check className="size-3.5 shrink-0 text-level" weight="bold" aria-hidden />
            <span className="truncate">{result.plan.pack} · {result.plan.action}</span>
            {result.plan.reviewFirst && <span className="row-tag ml-0">Review first</span>}
          </div>
          <ol className="list-decimal pl-5 text-[12.5px] text-muted-foreground">
            {result.plan.steps.map((step, i) => <li key={i} className="break-words">{step}</li>)}
          </ol>
        </>
      ) : result ? (
        <>
          <div className="text-[13.5px] font-medium">Runs nothing</div>
          <p className="text-[12.5px] text-muted-foreground">{result.whyNot.join(" ")}</p>
        </>
      ) : null}
    </div>
    </ScrollArea>
  );
}

/**
 * Type what you would say and see what each key would do with it, in a window you choose. vaak reads the packs
 * from disk and matches the words as it does when you speak; nothing is sent to any app.
 */
function TryCommand({ packs }: { packs: PluginInfo[] }) {
  const b = useBridge();
  const windows = useMemo(() => tryWindows(packs), [packs]);
  const [words, setWords] = useState("");
  const [where, setWhere] = useState(windows[0].value);
  const [textField, setTextField] = useState(false);
  const [terminal, setTerminal] = useState(false);
  // The answer, with what it is the answer to: while that differs from what is on screen now, it is shown dimmed.
  const [answer, setAnswer] = useState<{ asked: string; typed: string; outcome: TryOutcome }>();
  const chosen = windows.find((w) => w.value === where) ?? windows[0];
  const typed = words.trim();
  const asking = JSON.stringify([typed, chosen.value, textField, terminal]);
  const outcome = typed ? answer?.outcome : undefined;
  const stale = answer?.asked !== asking;
  const matchedDiffers = Boolean(outcome && answer && outcome.matchedWords !== answer.typed);

  useEffect(() => {
    if (!typed) { setAnswer(undefined); return; }
    let live = true;
    // Wait for a pause in typing; `packs` is a dependency so a saved pack is tried again at once.
    const t = setTimeout(() => {
      b.tryCommand(words, { ...chosen.window, textField, terminal })
        .then((o) => live && setAnswer({ asked: asking, typed, outcome: o }), () => live && setAnswer(undefined));
    }, 180);
    return () => { live = false; clearTimeout(t); };
  }, [b, asking, packs]); // eslint-disable-line

  return (
    <Group label="Try a command" note="Nothing is sent to any app. vaak reads the packs as they are on disk now, so save your file and the answer follows.">
      <div className="flex flex-col gap-3 px-3 py-3.5">
        <div className="flex flex-wrap items-center gap-2.5">
          <Input className="min-w-[220px] flex-1 font-mono text-[13px]" value={words} onChange={(e) => setWords(e.target.value)}
            placeholder="Type what you would say, such as: go to line 240" aria-label="Words to try" spellCheck={false} />
          <Choice value={chosen.value} items={windows} onChange={setWhere} label="The app in front" width={210} />
          <label className="flex items-center gap-2 text-[12.5px] text-muted-foreground">
            <Switch checked={textField} onCheckedChange={setTextField} aria-label="The cursor is in a text field" />
            Cursor in a text field
          </label>
          <label className="flex items-center gap-2 text-[12.5px] text-muted-foreground">
            <Switch checked={terminal} onCheckedChange={setTerminal} aria-label="The app is a terminal" />
            A terminal
          </label>
        </div>
        {/* A fixed height, so the page below does not move as the answer changes; a long list of steps scrolls inside it. */}
        <div className={cn("flex h-[150px] flex-col gap-2 border-t border-[var(--gesso-line)] pt-3 transition-opacity", outcome && stale && "opacity-40")} aria-busy={Boolean(outcome && stale)}>
          {outcome ? (
            <>
              {matchedDiffers && (
                <p className="shrink-0 truncate text-[12px] text-muted-foreground">
                  {outcome.matchedWords
                    ? <>Matched as <span className="font-mono text-foreground">“{outcome.matchedWords}”</span></>
                    : "Matched as nothing after clean-up."}
                </p>
              )}
              <div className="grid min-h-0 flex-1 grid-cols-2 grid-rows-[minmax(0,1fr)] gap-5">
                <TryResult name="Command key" keys={<KeyChips keys={HOTKEYS.command.keys} />} result={outcome.commandKey} />
                <TryResult name="Dictation key" keys={<KeyChips keys={HOTKEYS.dictate.keys} />} result={outcome.dictationKey} />
              </div>
            </>
          ) : (
            <p className="text-[12.5px] text-muted-foreground">
              What each key would do with the words appears here: the command, and its steps in order. If nothing would run, it says why.
            </p>
          )}
        </div>
      </div>
    </Group>
  );
}

function pluginIcon(p: PluginInfo): LucideIcon {
  const id = p.id.toLowerCase();
  if (id.includes("edit")) return Sparkles;
  if (id.includes("global")) return Zap;
  if (id.includes("spotify")) return Music;
  if (id.includes("gmail") || id.includes("mail")) return Mail;
  if (id.includes("slack") || id.includes("discord")) return MessageSquare;
  if (id.includes("vscode") || id.includes("cursor")) return Code2;
  return Globe;
}

function PluginRow({
  p,
  open,
  onToggleOpen,
  onOpenFile,
  onToggleEnabled,
}: {
  p: PluginInfo;
  open: boolean;
  onToggleOpen: () => void;
  onOpenFile: () => void;
  onToggleEnabled: (enabled: boolean) => void;
}) {
  const Icon = pluginIcon(p);
  const scope =
    p.windowTitles.length > 0
      ? p.windowTitles.join(" · ")
      : p.processes.length > 0
        ? p.processes.map((x) => x.replace(/\.exe$/i, "")).join(" · ")
        : "Works in any app";

  return (
    <div className={cn("drow", open && "drow-open", !p.enabled && "row-disabled")}>
      <div className="row">
        <button type="button" className="flex min-w-0 flex-1 items-center gap-3.5 text-left" onClick={onToggleOpen} aria-expanded={open}>
          <Icon className="row-icon" aria-hidden />
          <span className="flex min-w-0 flex-1 flex-col gap-0.5">
            <span className="row-title">{p.label}{leftOut(p) > 0 && <span className="row-tag">{count(leftOut(p), "mistake")}</span>}</span>
            <span className="row-sub">
              {scope} · {count(p.actions.length, "action")}
            </span>
          </span>
          <ChevronDown className="row-chevron" aria-hidden />
        </button>
        <Switch checked={p.enabled} onCheckedChange={onToggleEnabled} aria-label={`Enable ${p.label}`} />
      </div>
      <Collapse open={open}>
        <div className="drow-body plugin-body">
          <div className="flex flex-col gap-1.5">
            {p.actions.map((a) => (
              <div key={a.id} className="flex flex-col gap-1">
                <div className="flex flex-wrap items-center gap-2 text-[12.5px]">
                  {a.say && (
                    <>
                      <span className="font-mono text-[12px] text-foreground">“{a.say}”</span>
                      <ArrowRight className="size-3 text-subtle-foreground" aria-hidden weight="bold" />
                    </>
                  )}
                  <span className="text-muted-foreground">{a.label}</span>
                  {!a.say && <span className="row-tag ml-0">Does not run</span>}
                  {a.say && a.reviewFirst && <span className="row-tag ml-0">Review first</span>}
                  {a.also.length > 0 && <span className="font-mono text-[11.5px] text-subtle-foreground">also: {a.also.join(" · ")}</span>}
                </div>
                {a.problems.map((why) => (
                  <p key={why} className="flex items-start gap-1.5 text-[12.5px] text-foreground" role="note">
                    <TriangleAlert className="mt-[3px] size-3.5 shrink-0" weight="bold" aria-hidden />
                    <span>{sentence(why)}</span>
                  </p>
                ))}
              </div>
            ))}
            <div className="flex items-center gap-2 text-[12px] text-subtle-foreground">
              <span className="font-mono">{p.file}</span>
              <Button variant="ghost" size="sm" onClick={onOpenFile}>Open file</Button>
            </div>
          </div>
        </div>
      </Collapse>
    </div>
  );
}

function RuleRow({
  r,
  modeItems,
  disabled,
  onMode,
  onRemove,
}: {
  r: ModeRule;
  modeItems: { value: string; label: string }[];
  disabled?: boolean;
  onMode: (m: ModeId) => void;
  onRemove: () => void;
}) {
  const Icon = ruleIcon(r);
  return (
    <Row
      icon={Icon}
      disabled={disabled}
      title={r.name}
      sub={r.kind === "app" || r.name.toLowerCase() !== r.match ? r.match : undefined}
      control={
        <span className="flex items-center gap-1">
          <Choice label={`Mode for ${r.name}`} width={140} value={r.mode} items={modeItems} onChange={(v) => onMode(v as ModeId)} disabled={disabled} />
          <Confirm trigger={<button type="button" className="icon-btn" aria-label={`Remove ${r.name}`} disabled={disabled} />}
            action="Remove" title={`Remove the rule for ${r.name}?`}
            body={r.kind === "app"
              ? `${r.name} goes back to your fallback mode.`
              : `In a terminal running ${r.match}, vaak goes back to the app's rule, then your fallback mode.`}
            onConfirm={onRemove}>
            <X className="size-4" />
          </Confirm>
        </span>
      }
    />
  );
}

function AddApp({
  modeItems,
  onAdd,
  taken,
}: {
  modeItems: { value: string; label: string }[];
  onAdd: (r: ModeRule) => void;
  taken: string[];
}) {
  const [apps] = useLoad((x) => x.runningApps());
  const [adding, setAdding] = useState(false);
  const [exe, setExe] = useState("");
  const [customExe, setCustomExe] = useState("");
  const [mode, setMode] = useState<ModeId>("prose");
  const free = (apps ?? []).filter((a) => !taken.includes(a.exe.toLowerCase()));

  if (!adding) {
    return (
      <AddButton
        label="Add an app or terminal"
        onClick={() => {
          setExe(free[0]?.exe ?? "__custom");
          setCustomExe("");
          setAdding(true);
        }}
      />
    );
  }

  const isCustom = exe === "__custom" || free.length === 0;
  const targetExe = isCustom ? customExe.trim() : exe;
  const targetName = isCustom
    ? targetExe.replace(/\.exe$/i, "")
    : free.find((x) => x.exe === exe)?.name ?? targetExe;

  return (
    <div className="row add-row flex-wrap">
      {free.length > 0 && (
        <Choice
          label="App"
          width={210}
          value={exe}
          onChange={setExe}
          items={[
            ...free.map((a) => ({ value: a.exe, label: a.name, detail: a.exe })),
            { value: "__custom", label: "Other process…", detail: "Type .exe name" },
          ]}
        />
      )}
      {isCustom && (
        <Input
          autoFocus
          value={customExe}
          onChange={(e) => setCustomExe(e.target.value)}
          placeholder="e.g. rex.exe"
          aria-label="Process name"
          className="w-[180px] font-mono"
        />
      )}
      <Choice label="Mode" width={140} value={mode} items={modeItems} onChange={(v) => setMode(v as ModeId)} />
      <span className="flex-1" />
      <Button variant="ghost" size="sm" onClick={() => setAdding(false)}>Cancel</Button>
      <Button
        size="sm"
        disabled={!targetExe}
        onClick={() => {
          onAdd({ kind: "app", match: targetExe, name: targetName || targetExe, mode });
          setAdding(false);
        }}
      >
        Add
      </Button>
    </div>
  );
}

function AddPane({
  modeItems,
  onAdd,
  disabled,
}: {
  modeItems: { value: string; label: string }[];
  onAdd: (r: ModeRule) => void;
  disabled?: boolean;
}) {
  const [adding, setAdding] = useState(false);
  const [cmd, setCmd] = useState("");
  const [mode, setMode] = useState<ModeId>("agent-light");
  if (!adding) return <AddButton label="Add a command rule" onClick={() => setAdding(true)} disabled={disabled} />;
  const ok = /^[\w.-]+$/.test(cmd.trim());
  const submit = () => {
    if (!ok) return;
    onAdd({ kind: "pane", match: cmd.trim(), name: cmd.trim(), mode });
    setCmd("");
    setAdding(false);
  };
  return (
    <form className="row add-row" onSubmit={(e) => { e.preventDefault(); submit(); }}>
      <Input autoFocus value={cmd} onChange={(e) => setCmd(e.target.value)} placeholder="Command, e.g. claude, nvim, herdr" aria-label="Command in the pane" className="w-[240px] font-mono" />
      <Choice label="Mode" width={140} value={mode} items={modeItems} onChange={(v) => setMode(v as ModeId)} />
      <span className="flex-1" />
      <Button type="button" variant="ghost" size="sm" onClick={() => setAdding(false)}>Cancel</Button>
      <Button type="submit" size="sm" disabled={!ok}>Add</Button>
    </form>
  );
}

function AddCustomMode({ existingIds, onAdd }: { existingIds: string[]; onAdd: (m: Mode) => void }) {
  const [adding, setAdding] = useState(false);
  const [name, setName] = useState("");
  const [instructions, setInstructions] = useState("");
  const [tier, setTier] = useState<Mode["tier"]>("default");

  if (!adding) return <AddButton label="Create a custom mode" onClick={() => setAdding(true)} />;

  const slug = name
    .trim()
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-|-$/g, "");
  const conflict = !!slug && existingIds.includes(slug);
  const valid = slug.length >= 2 && !conflict && (tier === "none" || instructions.trim().length > 0);

  const create = () => {
    if (!valid) return;
    const cleanName = name.trim();
    const sys = instructions.trim();
    onAdd({
      id: slug,
      label: cleanName,
      custom: true,
      summary: tier === "none" ? "Verbatim transcript with dictionary fixes only." : `Custom clean-up mode (${cleanName}).`,
      tier,
      neverEnter: false,
      instructions: sys,
      edited: false,
      original: sys,
    });
    setName("");
    setInstructions("");
    setTier("default");
    setAdding(false);
  };

  return (
    <div className="drow drow-open">
      {/* the vertical inset lives here: `.drow`'s own padding (unlayered CSS) overrides a py- utility on it */}
      <div className="flex flex-col gap-3 pt-3 pb-3.5">
        <div className="flex flex-wrap items-center gap-2">
          <Input
            autoFocus
            value={name}
            onChange={(e) => setName(e.target.value)}
            placeholder="Mode name, e.g. Concise Email"
            aria-label="Custom mode name"
            className="w-[220px]"
          />
          <Choice
            label="Clean-up tier"
            width={170}
            value={tier}
            onChange={(v) => setTier(v as Mode["tier"])}
            items={[
              { value: "default", label: "Standard clean-up" },
              { value: "none", label: "No LLM (raw)" },
              { value: "byok", label: "Cloud (Groq)" },
            ]}
          />
          {conflict && <span className="text-xs text-muted-foreground">A mode named “{slug}” already exists.</span>}
        </div>
        {tier !== "none" && (
          <Textarea
            value={instructions}
            onChange={(e) => setInstructions(e.target.value)}
            placeholder="Instructions for how vaak should rewrite your dictated text (e.g. Rewrite as a crisp 2-sentence Slack message without fluff)."
            rows={3}
            className="text-[13px] leading-relaxed"
          />
        )}
        <div className="flex items-center justify-end gap-2">
          <Button type="button" variant="ghost" size="sm" onClick={() => setAdding(false)}>Cancel</Button>
          <Button type="button" size="sm" disabled={!valid} onClick={create}>Create mode</Button>
        </div>
      </div>
    </div>
  );
}

function AddButton({ label, onClick, disabled }: { label: string; onClick: () => void; disabled?: boolean }) {
  return (
    <div className="row-wrap">
      <button type="button" className="add-btn" onClick={onClick} disabled={disabled}>
        <Plus className="size-4" />{label}
      </button>
    </div>
  );
}

function ModeRow({
  m,
  label,
  open,
  onToggle,
  uses,
  isDefault,
  how,
  onChange,
  onDelete,
}: {
  m: Mode;
  label: string;
  open: boolean;
  onToggle: () => void;
  uses: number;
  isDefault: boolean;
  how?: React.ReactNode;
  onChange: (instructions: string) => void;
  onDelete?: () => void;
}) {
  const [draft, setDraft] = useState(m.instructions);
  const ex = EXAMPLES[m.id];
  const Icon = MODE_ICON[m.id] ?? Sliders;
  const used = isDefault ? "Default" : uses ? `${uses} ${uses === 1 ? "rule" : "rules"}` : how ? "By hotkey" : "Unused";

  return (
    <div className={cn("drow mode-row", open && "drow-open")}>
      <button type="button" className="row mode-head" onClick={onToggle} aria-expanded={open}>
        <Icon className="row-icon" aria-hidden />
        <span className="mode-chip mode-chip-lg">{label}</span>
        <span className="flex min-w-0 flex-1 flex-col gap-0.5 text-left">
          <span className="row-sub">{m.summary}</span>
          {m.neverEnter && (
            <span className="lock-line">
              <Lock className="size-3" weight="bold" />Never presses Enter — you review the command first.
            </span>
          )}
        </span>
        {m.custom && <span className="row-tag">Custom</span>}
        {!m.custom && m.edited && <span className="row-tag">Edited</span>}
        <span className="row-value">{used}</span>
        <ChevronDown className="row-chevron" aria-hidden />
      </button>
      <Collapse open={open}>
        <div className="drow-body">
          {how && <p className="text-sm text-muted-foreground">{how}</p>}
          {ex && (
            <div className="mode-example">
              <div>
                <span className="mode-example-label">You say</span>
                <span className="mode-example-said">“{ex.said}”</span>
              </div>
              <ArrowRight className="mt-4 size-4 text-subtle-foreground" />
              <div>
                <span className="mode-example-label">vaak writes</span>
                <span className={cn("mode-example-out whitespace-pre-line", m.id === "shell-translate" && "font-mono text-[12px]")}>{ex.out}</span>
              </div>
            </div>
          )}
          {m.tier === "none" ? (
            <p className="text-sm text-muted-foreground">
              Skips the clean-up model completely — outputs what Whisper heard with your Dictionary corrections applied.
            </p>
          ) : (
            <>
              <label className="text-xs font-medium text-muted-foreground" htmlFor={`ins-${m.id}`}>
                Instructions sent to clean-up model
              </label>
              <Textarea
                id={`ins-${m.id}`}
                value={draft}
                onChange={(e) => setDraft(e.target.value)}
                onBlur={() => draft !== m.instructions && onChange(draft)}
                rows={4}
                className="text-[13px] leading-relaxed"
              />
            </>
          )}
          {(m.tier !== "none" || onDelete) && (
            <div className="drow-actions">
              {m.tier !== "none" && <span className="drow-meta">Saved automatically when you click away.</span>}
              {m.tier !== "none" && m.edited && !m.custom && (
                <button type="button" className="text-btn" onClick={() => { setDraft(m.original); onChange(m.original); }}>
                  Back to vaak's wording
                </button>
              )}
              {onDelete && (
                <Confirm trigger={<button type="button" className="text-btn" />} action="Delete mode"
                  title={`Delete the ${label} mode?`}
                  body="Its instructions are deleted, and apps and commands that used it switch to your fallback mode. This can't be undone."
                  onConfirm={onDelete}>
                  <Trash2 className="size-3.5" weight="bold" />Delete mode
                </Confirm>
              )}
            </div>
          )}
        </div>
      </Collapse>
    </div>
  );
}

/** A mode as the pill shows it: the wand glyph and the name in capitals (the pill's mode badge, on the page's ground). */
function ModeBadge({ label }: { label: string }) {
  return <span className="mode-badge"><WandSparkles className="size-3" weight="bold" aria-hidden />{label}</span>;
}
