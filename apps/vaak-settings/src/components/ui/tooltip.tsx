import { Tooltip as TooltipPrimitive } from '@base-ui/react/tooltip';
import type * as React from 'react';

import { cn } from '@/lib/utils';

// SPEC §1.1b. A short label on hover or focus. Inverted (text-1 ground, ground text) so it reads as a label, not a
// panel; small-control radius; fades with --gesso-dur-fast. Wrap the app (or a region) in TooltipProvider so
// neighbouring tooltips open without a second delay. Part names follow shadcn's.

const TooltipProvider = TooltipPrimitive.Provider;
const Tooltip = TooltipPrimitive.Root;
const TooltipTrigger = TooltipPrimitive.Trigger;

type TooltipContentProps = Omit<TooltipPrimitive.Popup.Props, 'className'> & {
  className?: string;
  /**
   * Which side of the trigger the popup opens on; it flips when there isn't room.
   * @defaultValue 'top'
   */
  side?: TooltipPrimitive.Positioner.Props['side'];
  /**
   * Gap between the trigger and the popup, in px.
   * @defaultValue 6
   */
  sideOffset?: number;
};

function TooltipContent({ className, side = 'top', sideOffset = 6, ...props }: TooltipContentProps) {
  return (
    <TooltipPrimitive.Portal>
      <TooltipPrimitive.Positioner data-slot="tooltip-positioner" side={side} sideOffset={sideOffset} className="z-50">
        <TooltipPrimitive.Popup
          data-slot="tooltip-content"
          className={cn(
            'max-w-64 origin-(--transform-origin) rounded-control-inset bg-foreground px-2 py-1 text-xs text-background',
            'transition-opacity duration-fast ease-settle data-starting-style:opacity-0 data-ending-style:opacity-0',
            className,
          )}
          {...props}
        />
      </TooltipPrimitive.Positioner>
    </TooltipPrimitive.Portal>
  );
}

export { TooltipProvider, Tooltip, TooltipTrigger, TooltipContent };
export type { TooltipContentProps };
