// Segmented choice (from outing-planner-lab): Gesso's ToggleGroup for behaviour and keyboard, with a selection pill
// that slides between options. Concentric corners: track = container radius, 4 px inset, pill = control radius.
// The slide is a layout move, so it settles without overshoot (bounce 0).
import { motion } from "motion/react";
import { ToggleGroup, ToggleGroupItem } from "@/components/ui/toggle-group";
import { cn } from "@/lib/utils";

/** `disabled`: shown but can't be picked (its `name` says why, as the tooltip). If it is the current value it stays
 *  marked, and the other options still move off it. */
type Option = { value: string; label: React.ReactNode; name?: string; disabled?: boolean };

export function Segmented({ id, options, value, onValueChange, label, className }: {
  id: string; options: Option[]; value: string; onValueChange: (v: string) => void; label?: string; className?: string;
}) {
  return (
    <ToggleGroup aria-label={label} value={[value]} onValueChange={(v: string[]) => { if (v[0] && !options.find((o) => o.value === v[0])?.disabled) onValueChange(v[0]); }}
      className={cn("segmented flex gap-0 rounded-container p-1", className)}>
      {options.map((o) => (
        <ToggleGroupItem key={o.value} value={o.value} aria-label={o.name} title={o.name} disabled={o.disabled}
          className="relative flex-1 data-disabled:pointer-events-auto data-disabled:cursor-not-allowed">
          {o.value === value && (
            <motion.span layoutId={`seg-${id}`} className="segmented-pill" transition={{ type: "spring", visualDuration: 0.24, bounce: 0 }} />
          )}
          <span className="relative flex items-center gap-1.5">{o.label}</span>
        </ToggleGroupItem>
      ))}
    </ToggleGroup>
  );
}
