import { Meter as MeterPrimitive } from '@base-ui/react/meter';
import type * as React from 'react';

import { cn } from '@/lib/utils';

// SPEC §1.1b. A value within a known range (storage used, a score): not progress over time. Same anatomy as
// progress; the fill is the brand text colour so a meter never reads as a task in flight.

type MeterProps = Omit<MeterPrimitive.Root.Props, 'className'> & {
  className?: string;
  /**
   * A heading row above the track, labelling the control.
   */
  label?: React.ReactNode;
  /**
   * Shows the current value in mono at the end of the heading row.
   * @defaultValue true
   */
  showValue?: boolean;
};

function Meter({ className, label, showValue = true, ...props }: MeterProps) {
  return (
    <MeterPrimitive.Root data-slot="meter" className={cn('flex w-full flex-col gap-1.5', className)} {...props}>
      {(label || showValue) && (
        <div className="flex items-baseline justify-between gap-3">
          {label && <MeterPrimitive.Label className="text-sm text-foreground">{label}</MeterPrimitive.Label>}
          {showValue && <MeterPrimitive.Value className="font-mono text-xs text-muted-foreground tabular-nums" />}
        </div>
      )}
      <MeterPrimitive.Track data-slot="meter-track" className="h-1.5 overflow-hidden rounded-control-inset bg-muted">
        <MeterPrimitive.Indicator data-slot="meter-indicator" className="block h-full bg-brand-text" />
      </MeterPrimitive.Track>
    </MeterPrimitive.Root>
  );
}

export { Meter };
export type { MeterProps };
