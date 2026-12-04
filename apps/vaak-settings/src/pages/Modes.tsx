// Modes: vaak picks a mode from where you're dictating. Rules first (tmux panes, then Windows apps: a pane's rule wins
// over its terminal's), then the modes themselves, each opening in place to show the instructions it sends with your
// words. Shell's "never presses Enter" is shown, locked: it is a safety rule, not a setting. Rules are added in place.
import { useState } from "react";
import { AppWindow, ChevronDown, Lock, Plus, SquareTerminal, X } from "lucide-react";
import { MODE_LABEL, useBridge, type Mode, type ModeId, type ModeRule, type ModesSettings } from "@/data";
import { useLoad } from "@/lib/use";
import { Group, PageHeader, Row } from "@/components/rows";
import { Choice } from "@/components/choice";
import { KeyChips } from "@/components/hotkey";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Textarea } from "@/components/ui/field";
import { cn } from "@/lib/utils";
import { Collapse } from "@/components/collapse";

const MODE_ITEMS = (Object.keys(MODE_LABEL) as ModeId[]).map((id) => ({ value: id, label: MODE_LABEL[id] }));

export function Modes() {
  const b = useBridge();
  const [s, setS] = useLoad((x) => x.modes());
  const [status] = useLoad((x) => x.status());
  const [input] = useLoad((x) => x.input());
  const [open, setOpen] = useState<ModeId | null>(null);
  if (!s || !status || !input) return null;
  const save = (next: ModesSettings) => { setS(next); b.setModes(next); };
  const setRule = (r: ModeRule, mode: ModeId) => save({ ...s, rules: s.rules.map((x) => (x === r ? { ...x, mode } : x)) });
  const remove = (r: ModeRule) => save({ ...s, rules: s.rules.filter((x) => x !== r) });
  const add = (r: ModeRule) => save({ ...s, rules: [...s.rules.filter((x) => !(x.kind === r.kind && x.match.toLowerCase() === r.match.toLowerCase())), r] });
  const panes = s.rules.filter((r) => r.kind === "pane"), apps = s.rules.filter((r) => r.kind === "app");
  const wsl = status.wsl === "connected";

  return (
    <>
      <PageHeader title="Modes" sub="vaak picks a mode from where you're dictating, and each mode tidies your words its own way." />

      <Group>
        <Row title="When no rule matches" sub="Used everywhere not listed below."
          control={<Choice label="Default mode" width={150} value={s.defaultMode} items={MODE_ITEMS} onChange={(v) => save({ ...s, defaultMode: v as ModeId })} />} />
      </Group>

      <Group label="In tmux panes" note={wsl ? "Read from the command running in the pane. A pane's rule wins over its terminal's." : undefined}>
        {!wsl && (
          <Row icon={SquareTerminal} className="row-issue" title="Set up WSL to use these"
            sub="Without it vaak only sees the terminal window, so the terminal's rule below decides. Setting up installs a small helper in your WSL distribution."
            control={<Button size="sm">Set up</Button>} />
        )}
        {panes.map((r) => <RuleRow key={r.match} r={r} disabled={!wsl} onMode={(m) => setRule(r, m)} onRemove={() => remove(r)} />)}
        <AddPane disabled={!wsl} onAdd={add} />
      </Group>

      <Group label="In Windows apps">
        {apps.map((r) => <RuleRow key={r.match} r={r} onMode={(m) => setRule(r, m)} onRemove={() => remove(r)} />)}
        <AddApp onAdd={add} taken={apps.map((a) => a.match.toLowerCase())} />
      </Group>

      <Group label="The modes" note={status.cleanup.provider === "none"
        ? "Each mode's instructions go to the clean-up model with your words. Clean-up is off in Models, so for now every mode just removes filler words."
        : "Each mode's instructions go to the clean-up model with your words."}>
        {s.modes.map((m) => (
          <ModeRow key={m.id} m={m} open={open === m.id} onToggle={() => setOpen(open === m.id ? null : m.id)}
            uses={s.rules.filter((r) => r.mode === m.id).length} isDefault={s.defaultMode === m.id}
            how={m.id === "agent-structured" ? <>Hold <KeyChips keys={input.structured.keys} /> to use it anywhere.</> : undefined}
            onChange={(instructions) => save({ ...s, modes: s.modes.map((x) => (x.id === m.id ? { ...x, instructions, edited: instructions !== x.original } : x)) })} />
        ))}
      </Group>
    </>
  );
}

function RuleRow({ r, disabled, onMode, onRemove }: { r: ModeRule; disabled?: boolean; onMode: (m: ModeId) => void; onRemove: () => void }) {
  const Icon = r.kind === "pane" ? SquareTerminal : AppWindow;
  return (
    <Row icon={Icon} disabled={disabled} title={r.name} sub={r.kind === "app" || r.name.toLowerCase() !== r.match ? r.match : undefined}
      control={
        <span className="flex items-center gap-1">
          <Choice label={`Mode for ${r.name}`} width={140} value={r.mode} items={MODE_ITEMS} onChange={(v) => onMode(v as ModeId)} disabled={disabled} />
          <button type="button" className="icon-btn" aria-label={`Remove ${r.name}`} onClick={onRemove} disabled={disabled}><X className="size-4" strokeWidth={1.8} /></button>
        </span>
      } />
  );
}

/** Adding happens in the list: the last row turns into the form. */
function AddApp({ onAdd, taken }: { onAdd: (r: ModeRule) => void; taken: string[] }) {
  const [apps] = useLoad((x) => x.runningApps());
  const [adding, setAdding] = useState(false);
  const [exe, setExe] = useState(""), [mode, setMode] = useState<ModeId>("prose");
  const free = (apps ?? []).filter((a) => !taken.includes(a.exe.toLowerCase()));
  if (!adding) return <AddButton label="Add an app" onClick={() => { setExe(free[0]?.exe ?? ""); setAdding(true); }} />;
  return (
    <div className="row add-row">
      <Choice label="App" width={240} value={exe} onChange={setExe}
        items={free.map((a) => ({ value: a.exe, label: a.name, detail: a.exe }))} />
      <Choice label="Mode" width={140} value={mode} items={MODE_ITEMS} onChange={(v) => setMode(v as ModeId)} />
      <span className="flex-1" />
      <Button variant="ghost" size="sm" onClick={() => setAdding(false)}>Cancel</Button>
      <Button size="sm" disabled={!exe} onClick={() => { const a = free.find((x) => x.exe === exe)!; onAdd({ kind: "app", match: a.exe, name: a.name, mode }); setAdding(false); }}>Add</Button>
    </div>
  );
}

function AddPane({ onAdd, disabled }: { onAdd: (r: ModeRule) => void; disabled?: boolean }) {
  const [adding, setAdding] = useState(false);
  const [cmd, setCmd] = useState(""), [mode, setMode] = useState<ModeId>("agent-light");
  if (!adding) return <AddButton label="Add a pane command" onClick={() => setAdding(true)} disabled={disabled} />;
  const ok = /^[\w.-]+$/.test(cmd.trim());
  const submit = () => { if (!ok) return; onAdd({ kind: "pane", match: cmd.trim(), name: cmd.trim(), mode }); setCmd(""); setAdding(false); };
  return (
    <form className="row add-row" onSubmit={(e) => { e.preventDefault(); submit(); }}>
      <Input autoFocus value={cmd} onChange={(e) => setCmd(e.target.value)} placeholder="Command, e.g. gemini" aria-label="Command in the pane" className="w-[240px] font-mono" />
      <Choice label="Mode" width={140} value={mode} items={MODE_ITEMS} onChange={(v) => setMode(v as ModeId)} />
      <span className="flex-1" />
      <Button type="button" variant="ghost" size="sm" onClick={() => setAdding(false)}>Cancel</Button>
      <Button type="submit" size="sm" disabled={!ok}>Add</Button>
    </form>
  );
}

function AddButton({ label, onClick, disabled }: { label: string; onClick: () => void; disabled?: boolean }) {
  return (
    <div className="row-wrap">
      <button type="button" className="add-btn" onClick={onClick} disabled={disabled}><Plus className="size-4" strokeWidth={2} />{label}</button>
    </div>
  );
}

function ModeRow({ m, open, onToggle, uses, isDefault, how, onChange }: {
  m: Mode; open: boolean; onToggle: () => void; uses: number; isDefault: boolean; how?: React.ReactNode; onChange: (instructions: string) => void;
}) {
  const [draft, setDraft] = useState(m.instructions);
  const used = isDefault ? "Default" : uses ? `${uses} ${uses === 1 ? "rule" : "rules"}` : how ? "By hotkey" : "Not used";
  return (
    <div className={cn("drow mode-row", open && "drow-open")}>
      <button type="button" className="row mode-head" onClick={onToggle} aria-expanded={open}>
        <span className="mode-chip mode-chip-lg">{MODE_LABEL[m.id]}</span>
        <span className="flex min-w-0 flex-1 flex-col gap-0.5 text-left">
          <span className="row-sub">{m.summary}</span>
          {m.neverEnter && <span className="lock-line"><Lock className="size-3" strokeWidth={2.2} />Never presses Enter. You read the command and run it yourself.</span>}
        </span>
        {m.edited && <span className="row-tag">Your wording</span>}
        <span className="row-value">{used}</span>
        <ChevronDown className="row-chevron" strokeWidth={1.8} aria-hidden />
      </button>
      <Collapse open={open}>
        <div className="drow-body">
          {how && <p className="text-sm text-muted-foreground">{how}</p>}
          {m.tier === "none"
            ? <p className="text-sm text-muted-foreground">Raw sends nothing to clean-up: you get exactly what Whisper wrote, after your dictionary's corrections.</p>
            : <>
                <label className="text-xs font-medium text-muted-foreground" htmlFor={`ins-${m.id}`}>Instructions sent with your words</label>
                <Textarea id={`ins-${m.id}`} value={draft} onChange={(e) => setDraft(e.target.value)} onBlur={() => draft !== m.instructions && onChange(draft)} rows={4} className="text-[13px] leading-relaxed" />
                <div className="drow-actions">
                  <span className="drow-meta">Saved when you click away.</span>
                  {m.edited && <button type="button" className="text-btn" onClick={() => { setDraft(m.original); onChange(m.original); }}>Back to vaak's wording</button>}
                </div>
              </>}
        </div>
      </Collapse>
    </div>
  );
}
