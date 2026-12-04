import { Switch as SwitchPrimitive } from '@base-ui/react/switch';
import type * as React from 'react';

import { cn } from '@/lib/utils';

// SPEC §1.1b. A setting that takes effect at once. Two looks (Amlan, 2026-10-04):
// - `rail` (default): a 4px rail with a full-size knob riding on it, like a fader. Off: a text-3 rail and an
//   outlined knob on the ground colour; on: an accent rail and a solid accent knob.
// - `raised`: a filled track with a knob lifted by a shade rim; the knob's radius is concentric with the track.
// The look is one inline SVG: track and knob share a coordinate system and are anti-aliased where the geometry puts
// them, so the knob stays centred at any screen scaling. As two boxes they were each rounded to device pixels on
// their own, and at 125% / 150% the 2px gaps (2.5 / 3 device px) split unevenly (found in review). Off-state edges
// are text-3, which holds 3:1 on every surface (WCAG 1.4.11). The knob moves with ease-spring under motion-safe only.

const knobMotion = 'motion-safe:transition-transform motion-safe:duration-fast motion-safe:ease-spring';
const trackRadius = { rx: 'var(--gesso-radius-control)' } as React.CSSProperties;
const knobRadius = { rx: 'max(0px, calc(var(--gesso-radius-control) - 2px))' } as React.CSSProperties;

function Rail() {
  return (
    <svg viewBox="0 0 36 20" width="36" height="20" aria-hidden="true" className="block overflow-visible">
      <rect x="0" y="8" width="36" height="4" rx="2" className="fill-subtle-foreground/55 transition-colors duration-fast ease-settle group-data-checked/switch:fill-primary" />
      <rect
        x="0.5"
        y="2.5"
        width="15"
        height="15"
        style={knobRadius}
        strokeWidth="1"
        className={cn('fill-background stroke-subtle-foreground group-data-checked/switch:translate-x-5 group-data-checked/switch:fill-primary group-data-checked/switch:stroke-primary', knobMotion)}
      />
    </svg>
  );
}

function Raised() {
  return (
    <svg viewBox="0 0 36 20" width="36" height="20" aria-hidden="true" className="block overflow-visible">
      <rect x="0" y="0" width="36" height="20" style={trackRadius} className="fill-subtle-foreground/45 transition-colors duration-fast ease-settle group-data-checked/switch:fill-primary" />
      <g className={cn('group-data-checked/switch:translate-x-4', knobMotion)}>
        {/* The lift: an even rim mixed from the shade colour, the same on every side. */}
        <rect x="1.25" y="1.25" width="17.5" height="17.5" style={{ rx: 'max(0px, calc(var(--gesso-radius-control) - 1.25px))' } as React.CSSProperties} className="fill-(--gesso-shade) opacity-15" />
        <rect x="2" y="2" width="16" height="16" style={knobRadius} className="fill-card" />
      </g>
    </svg>
  );
}

type SwitchProps = Omit<SwitchPrimitive.Root.Props, 'className'> & {
  className?: string;
  /**
   * `rail`: a full-size knob riding a 4px rail. `raised`: a knob lifted inside a filled track.
   * @defaultValue 'rail'
   */
  variant?: 'rail' | 'raised';
};

function Switch({ className, variant = 'rail', ...props }: SwitchProps) {
  return (
    <SwitchPrimitive.Root
      data-slot="switch"
      data-variant={variant}
      className={cn(
        'group/switch inline-flex h-5 w-9 shrink-0 cursor-pointer',
        'outline-none focus-visible:outline-2 focus-visible:outline-solid focus-visible:outline-offset-3 focus-visible:outline-ring',
        'data-disabled:pointer-events-none data-disabled:opacity-50',
        className,
      )}
      {...props}
    >
      {variant === 'raised' ? <Raised /> : <Rail />}
    </SwitchPrimitive.Root>
  );
}

export { Switch };
export type { SwitchProps };
