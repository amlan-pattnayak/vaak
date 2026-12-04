import { ScrollArea as ScrollAreaPrimitive } from '@base-ui/react/scroll-area';
import type * as React from 'react';

import { cn } from '@/lib/utils';

// SPEC §1.1b. A scroll container with quiet scrollbars. The native bars are hidden; Gesso's are a 6px text-3 thumb in
// a transparent rail that fades in while the area is hovered or scrolling, and darkens under the pointer. Part names
// follow shadcn's (ScrollArea renders a vertical bar; add <ScrollBar orientation="horizontal" /> for the other axis).

type ScrollAreaProps = Omit<ScrollAreaPrimitive.Root.Props, 'className'> & {
  className?: string;
  /**
   * Adds a horizontal scrollbar as well as the vertical one.
   * @defaultValue false
   */
  horizontal?: boolean;
};

function ScrollArea({ className, children, horizontal = false, ...props }: ScrollAreaProps) {
  return (
    <ScrollAreaPrimitive.Root data-slot="scroll-area" className={cn('relative overflow-hidden', className)} {...props}>
      <ScrollAreaPrimitive.Viewport
        data-slot="scroll-area-viewport"
        className="size-full overscroll-contain rounded-container outline-none focus-visible:outline-2 focus-visible:outline-solid focus-visible:-outline-offset-2 focus-visible:outline-ring"
      >
        {children}
      </ScrollAreaPrimitive.Viewport>
      <ScrollBar />
      {horizontal && <ScrollBar orientation="horizontal" />}
      <ScrollAreaPrimitive.Corner />
    </ScrollAreaPrimitive.Root>
  );
}

type ScrollBarProps = Omit<ScrollAreaPrimitive.Scrollbar.Props, 'className'> & { className?: string };

function ScrollBar({ className, orientation = 'vertical', ...props }: ScrollBarProps) {
  return (
    <ScrollAreaPrimitive.Scrollbar
      data-slot="scroll-area-scrollbar"
      orientation={orientation}
      className={cn(
        'flex touch-none p-0.5 select-none opacity-0 transition-opacity duration-base ease-settle data-hovering:opacity-100 data-scrolling:opacity-100',
        orientation === 'vertical' ? 'w-2.5' : 'h-2.5 flex-col',
        className,
      )}
      {...props}
    >
      <ScrollAreaPrimitive.Thumb data-slot="scroll-area-thumb" className="flex-1 rounded-full bg-subtle-foreground/45 transition-colors duration-fast ease-settle hover:bg-subtle-foreground/75" />
    </ScrollAreaPrimitive.Scrollbar>
  );
}

export { ScrollArea, ScrollBar };
export type { ScrollAreaProps, ScrollBarProps };
