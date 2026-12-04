// Hotkeys: flat key chips ("Right Alt" · hold), never keycaps. Clicking a binding makes the row listen in place:
// the keys show as they are pressed, and letting go saves (no Save button). Esc cancels. A clash with another
// binding is said on a line under the row and is not saved.
// Keys come from vaak's own keyboard hook (bridge.listenKeys), because only the hook sees Right Alt pressed alone;
// a browser or Rune shortcut field cannot record a modifier on its own.
import { useEffect, useRef, useState } from "react";
import { Check, RotateCcw, TriangleAlert } from "lucide-react";
import { useBridge, type Binding, type Key } from "@/data";
import { setRecorderActive } from "@/lib/sim";
import { cn } from "@/lib/utils";

const GESTURE: Record<Binding["gesture"], string> = { hold: "hold", "double-tap": "double-tap", press: "press" };

/** pressed: the keys are held right now (the chip fills, flat; never a keycap). */
export function KeyChips({ keys, gesture, className, pressed }: { keys: Key[]; gesture?: Binding["gesture"]; className?: string; pressed?: boolean }) {
  return (
    <span className={cn("inline-flex items-center gap-1", className)}>
      {keys.map((k, i) => (
        <span key={k.code} className="inline-flex items-center gap-1">
          {i > 0 && <span className="text-subtle-foreground text-xs">+</span>}
          <span className="key-chip" data-pressed={pressed || undefined}>{k.label}</span>
        </span>
      ))}
      {gesture && <span className="key-gesture">· {GESTURE[gesture]}</span>}
    </span>
  );
}

export function HotkeyControl({ value, defaultValue, onChange, conflictWith, onProblem, disabled }: {
  value: Binding;
  defaultValue: Binding;
  onChange: (b: Binding) => void;
  /** Returns the name of another binding these keys are already used for, if any. */
  conflictWith: (keys: Key[]) => string | undefined;
  /** The row shows this on a line under itself. */
  onProblem: (text?: string) => void;
  /** vaak isn't running, so nothing can hear the keys. */
  disabled?: boolean;
}) {
  const bridge = useBridge();
  const [listening, setListening] = useState(false);
  const [held, setHeld] = useState<Key[]>([]);
  const [problem, setProblem] = useState<string>();
  const [saved, setSaved] = useState(false);
  const peak = useRef<Key[]>([]);
  useEffect(() => { onProblem(problem); }, [problem]); // eslint-disable-line

  useEffect(() => {
    if (!listening) return;
    setRecorderActive(true);
    const down = new Map<string, Key>();
    const stop = bridge.listenKeys(({ key, down: isDown }) => {
      if (isDown && key.code === "Escape" && down.size === 0) { setListening(false); return; }
      if (isDown) { down.set(key.code, key); if (down.size >= peak.current.length) peak.current = [...down.values()]; }
      else down.delete(key.code);
      setHeld([...down.values()]);
      if (!isDown && down.size === 0 && peak.current.length) {
        const keys = peak.current; peak.current = [];
        const clash = conflictWith(keys);
        if (clash) { setProblem(`${keys.map((k) => k.label).join(" + ")} is already used for ${clash}. Try another key.`); return; }
        setProblem(undefined); onChange({ ...value, keys }); setListening(false);
        setSaved(true); window.setTimeout(() => setSaved(false), 1400);
      }
    });
    return () => { stop(); setRecorderActive(false); setHeld([]); peak.current = []; };
  }, [listening]); // eslint-disable-line

  const isDefault = value.keys.map((k) => k.code).join() === defaultValue.keys.map((k) => k.code).join();
  return (
    <span className="flex items-center gap-1.5">
      {saved && <Check className="size-4 text-success" strokeWidth={2.2} aria-label="Saved" />}
      {!isDefault && !listening && !disabled && (
        <button type="button" className="icon-btn" aria-label="Back to the default" title="Back to the default" onClick={() => onChange(defaultValue)}>
          <RotateCcw className="size-3.5" strokeWidth={1.9} />
        </button>
      )}
      <button type="button" disabled={disabled} onClick={() => { setProblem(undefined); setListening((l) => !l); }}
        className={cn("binding", listening && "binding-listening")} aria-pressed={listening}
        aria-label={listening ? "Listening for keys. Press Esc to cancel." : `Change: ${value.keys.map((k) => k.label).join(" + ")}, ${value.gesture}`}>
        {listening
          ? (held.length ? <KeyChips keys={held} /> : <span className="binding-hint">Press the keys…</span>)
          : <KeyChips keys={value.keys} gesture={value.gesture} />}
      </button>
    </span>
  );
}

export function ProblemLine({ text }: { text?: string }) {
  if (!text) return null;
  return <p className="row-below" role="alert"><TriangleAlert className="size-3.5 shrink-0" strokeWidth={2} />{text}</p>;
}
