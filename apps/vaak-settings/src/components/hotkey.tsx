// Hotkeys: flat key chips ("Right Alt" · hold), never keycaps. They show the keys vaak listens for and are read-only:
// vaak's keyboard hook has its keys fixed, so there is nothing to rebind yet (DESIGN.md, "Hotkeys").
import { TriangleAlert } from "@/components/icons";
import type { Binding, Key } from "@/data";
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

export function ProblemLine({ text }: { text?: string }) {
  if (!text) return null;
  return <p className="row-below" role="alert"><TriangleAlert className="size-3.5 shrink-0" weight="bold" />{text}</p>;
}
