// Input: the hotkeys (shown, not yet changeable), the microphone, and what happens after pasting. Every change saves at once.
import { useEffect, useState } from "react";
import { CircleX, CornerDownLeft, Keyboard, Lock, Mic, Power, Repeat, Sparkles, Volume2, Zap } from "@/components/icons";
import { useBridge, type HotkeyName, type InputSettings } from "@/data";
import { useLoad } from "@/lib/use";
import { Group, PageHeader, Row } from "@/components/rows";
import { PageSkeleton } from "@/components/skeleton";
import { KeyChips, ProblemLine } from "@/components/hotkey";
import { Switch } from "@/components/ui/switch";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";

/** A small live level next to the microphone picker, so you can see it hears you. */
function MiniLevel() {
  const bridge = useBridge();
  const [v, setV] = useState(0);
  useEffect(() => bridge.onLevel(setV), [bridge]);
  return <span className="mini-level" aria-hidden><span style={{ transform: `scaleX(${Math.max(0.03, v)})` }} /></span>;
}

export function Input() {
  const bridge = useBridge();
  const [s, setS] = useLoad((b) => b.input());
  const [devices] = useLoad((b) => b.devices());
  const [status] = useLoad((b) => b.status());
  if (!s || !status) return <PageSkeleton title="Input" groups={[5, 2, 2]} />;
  const off = !status.running;
  const chosen = devices?.find((d) => d.id === s.device);

  const save = <K extends Exclude<keyof InputSettings, HotkeyName>>(k: K, v: InputSettings[K]) => { setS({ ...s, [k]: v }); bridge.setInput(k, v); };
  // Read-only: the keys vaak listens for, dimmed while vaak isn't running to hear them.
  const hotkey = (k: Exclude<HotkeyName, "handsFree">) => (
    <KeyChips keys={s[k].keys} gesture={s[k].gesture} className={off ? "opacity-50" : undefined} />
  );

  return (
    <>
      <PageHeader title="Input" sub="Changes save as you make them." />

      <Group label="Hotkeys" note={off
        ? "These keys do nothing until vaak starts. Changing them isn't supported yet."
        : "Changing these keys isn't supported yet. They don't reach windows running as administrator unless vaak runs as administrator too."}>
        <Row icon={Keyboard} title="Dictate" sub="Primary hotkey. Hold to talk, let go to paste." control={hotkey("dictate")} />
        <Row icon={Repeat} title="Hands-free" sub={<>Tap <KeyChips keys={s.dictate.keys} /> twice, quickly, to keep listening; tap again to stop.</>}
          control={
            <Select items={[200, 300, 400, 500].map((ms) => ({ value: String(ms), label: `Within ${ms} ms` }))} value={String(s.doubleTapMs)} onValueChange={(v) => save("doubleTapMs", Number(v))}>
              <SelectTrigger className="w-[140px]" aria-label="Time allowed between the two taps"><SelectValue /></SelectTrigger>
              <SelectContent>
                {[200, 300, 400, 500].map((ms) => <SelectItem key={ms} value={String(ms)}>Within {ms} ms</SelectItem>)}
              </SelectContent>
            </Select>
          } />
        <Row icon={Sparkles} title="Structured dictation" sub="Turns rambling into a goal and a list, for coding agents." control={hotkey("structured")} />
        <Row icon={Zap} title="Voice command" sub="Hold Ctrl first. Runs a command such as “pause” or “google …”. Nothing is typed unless a command matches." control={hotkey("command")} />
        <Row icon={CircleX} title="Cancel" sub="Stops listening and throws the recording away." control={hotkey("cancel")} />
      </Group>

      <Group label="Microphone">
        <Row icon={Mic} title="Microphone"
          sub={off ? "The level shows while vaak is running." : <span className="flex items-center gap-2">Level <MiniLevel /></span>}
          below={!status.mic.connected && chosen && <ProblemLine text={`${chosen.name} isn't connected. vaak is using ${status.mic.usingInstead} until it's back, then switches back by itself.`} />}
          control={devices && (
            <Select items={devices.map((d) => ({ value: d.id, label: d.connected === false ? `${d.name} · not connected` : d.name }))} value={s.device} onValueChange={(v) => save("device", v as string)}>
              <SelectTrigger className="w-[260px]" aria-label="Microphone"><SelectValue /></SelectTrigger>
              <SelectContent>
                {devices.map((d) => (
                  // a two-line item grows past the list's 32 px row, with the detail tucked under the name
                  <SelectItem key={d.id} value={d.id} className={d.connected === false || d.detail ? "h-auto py-1.5" : undefined}>
                    <span className="flex flex-col gap-px leading-tight"><span>{d.name}</span>{(d.connected === false || d.detail) && <span className="text-xs text-muted-foreground">{d.connected === false ? "Not connected" : d.detail}</span>}</span>
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          )} />
        <Row icon={Power} title="Open the microphone only while dictating" sub="The Windows microphone light stays off in between. Starting takes a moment longer."
          control={<Switch checked={s.lazyOpen} onCheckedChange={(v) => save("lazyOpen", v)} aria-label="Open the microphone only while dictating" />} />
        <Row icon={Volume2} title="Sounds" sub="A soft click when listening starts and stops."
          control={<Switch checked={s.sounds} onCheckedChange={(v) => { save("sounds", v); if (v) bridge.playSoundPreview().catch(() => {}); }} aria-label="Sounds" />} />
      </Group>

      <Group label="After pasting">
        <Row
          icon={CornerDownLeft}
          title="Press Enter after pasting"
          sub={
            <span className="flex flex-col gap-1">
              <span>Sends a chat message or submits a prompt in one go.</span>
              <span className="lock-line">
                <Lock className="size-3" weight="bold" />
                Shell mode is always locked off — commands are never auto-run.
              </span>
            </span>
          }
          control={<Switch checked={s.dictateAndSend} onCheckedChange={(v) => save("dictateAndSend", v)} aria-label="Press Enter after pasting" />}
        />
      </Group>
    </>
  );
}
