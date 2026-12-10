'use client';

import { ScrollArea as ScrollAreaPrimitive } from '@base-ui/react/scroll-area';
import { Select as SelectPrimitive } from '@base-ui/react/select';
import { createContext, useContext } from 'react';
import type * as React from 'react';

import { cn } from '@/lib/utils';
import { controlClass } from './field';
import { ScrollBar } from './scroll-area';

// SPEC §6.1–6.2. Single select. The trigger has Input's metrics; the popup is --gesso-panel with the edge ring
// and a shadow mixed from --gesso-shade (elev-floating). Part names follow shadcn's so its call sites keep working.

const Select = SelectPrimitive.Root;
// SelectLabel works inside or outside a group (Base UI's GroupLabel throws outside one): SelectGroup marks its subtree.
const InGroup = createContext(false);

function SelectGroup(props: SelectPrimitive.Group.Props) {
  return <InGroup.Provider value><SelectPrimitive.Group data-slot="select-group" {...props} /></InGroup.Provider>;
}

type SelectTriggerProps = Omit<SelectPrimitive.Trigger.Props, 'className'> & { className?: string };

function SelectTrigger({ className, children, ...props }: SelectTriggerProps) {
  return (
    <SelectPrimitive.Trigger
      data-slot="select-trigger"
      className={cn(controlClass, 'flex h-9 items-center justify-between gap-2 text-left select-none data-popup-open:edge-strong', className)}
      {...props}
    >
      {children}
      <SelectPrimitive.Icon data-slot="select-icon" className="shrink-0 text-subtle-foreground">
        <svg width="12" height="12" viewBox="0 0 12 12" fill="none" aria-hidden="true">
          <path d="M3.5 4.75 6 2.25l2.5 2.5M3.5 7.25 6 9.75l2.5-2.5" stroke="currentColor" strokeWidth="1.25" strokeLinecap="round" strokeLinejoin="round" />
        </svg>
      </SelectPrimitive.Icon>
    </SelectPrimitive.Trigger>
  );
}

type SelectValueProps = Omit<SelectPrimitive.Value.Props, 'className'> & { className?: string };

function SelectValue({ className, ...props }: SelectValueProps) {
  return (
    <SelectPrimitive.Value
      data-slot="select-value"
      className={cn('min-w-0 truncate data-placeholder:text-subtle-foreground', className)}
      {...props}
    />
  );
}

type SelectContentProps = Omit<SelectPrimitive.Popup.Props, 'className'> & {
  className?: string;
  /**
   * Gap between the trigger and the popup, in px.
   * @defaultValue 4
   */
  sideOffset?: number;
  /**
   * How the popup lines up with the trigger along that side.
   * @defaultValue 'start'
   */
  align?: SelectPrimitive.Positioner.Props['align'];
  /**
   * Where the popup portals to.
   * @defaultValue document.body
   */
  container?: SelectPrimitive.Portal.Props['container'];
};

/** Portal + positioner + popup + list in one, as shadcn's SelectContent. */
function SelectContent({ className, children, sideOffset = 4, align = 'start', container, ...props }: SelectContentProps) {
  return (
    <SelectPrimitive.Portal container={container}>
      <SelectPrimitive.Positioner data-slot="select-positioner" sideOffset={sideOffset} align={align} className="z-50 outline-none">
        <SelectPrimitive.Popup
          data-slot="select-content"
          className={cn(
            'min-w-(--anchor-width) origin-(--transform-origin) rounded-control bg-popover p-1 text-popover-foreground elev-floating outline-none',
            'transition-opacity duration-base ease-settle data-starting-style:opacity-0 data-ending-style:opacity-0',
            className,
          )}
          {...props}
        >
          {/* The list is the scroll area's viewport (Base UI still scrolls it to the chosen item), so a long list
              scrolls under Gesso's floating bar, not the native one.
              vaak (local change, keep after re-vendoring): the root takes the popup's height. When the popup opens over
              its field, Base UI fixes the popup's height and caps the list at 100% of its parent; without a height
              here that cap did nothing, so the list never scrolled and each wheel turn grew the popup instead. */}
          <ScrollAreaPrimitive.Root className="relative h-full overflow-hidden">
            <SelectPrimitive.List
              data-slot="select-list"
              render={<ScrollAreaPrimitive.Viewport className="max-h-(--available-height) overscroll-contain outline-none" />}
            >
              {children}
            </SelectPrimitive.List>
            <ScrollBar />
          </ScrollAreaPrimitive.Root>
        </SelectPrimitive.Popup>
      </SelectPrimitive.Positioner>
    </SelectPrimitive.Portal>
  );
}

type SelectItemProps = Omit<SelectPrimitive.Item.Props, 'className'> & { className?: string };

function SelectItem({ className, children, ...props }: SelectItemProps) {
  return (
    <SelectPrimitive.Item
      data-slot="select-item"
      className={cn(
        'relative flex h-8 cursor-default items-center gap-2 rounded-control-inset pr-8 pl-2.5 text-sm text-foreground outline-none select-none',
        'data-highlighted:bg-accent data-disabled:pointer-events-none data-disabled:opacity-50',
        className,
      )}
      {...props}
    >
      <SelectPrimitive.ItemText className="min-w-0 truncate">{children}</SelectPrimitive.ItemText>
      <SelectPrimitive.ItemIndicator data-slot="select-item-indicator" className="absolute right-2.5 text-brand-text">
        <svg width="12" height="12" viewBox="0 0 12 12" fill="none" aria-hidden="true">
          <path d="m2.5 6.25 2.25 2.25 4.75-5" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" />
        </svg>
      </SelectPrimitive.ItemIndicator>
    </SelectPrimitive.Item>
  );
}

type SelectLabelProps = Omit<SelectPrimitive.GroupLabel.Props, 'className'> & { className?: string };

function SelectLabel({ className, ...props }: SelectLabelProps) {
  const labelClass = cn('px-2.5 pt-2 pb-1 mono-label text-subtle-foreground', className);
  if (!useContext(InGroup)) return <div data-slot="select-label" className={labelClass} {...(props as React.ComponentProps<'div'>)} />;
  return <SelectPrimitive.GroupLabel data-slot="select-label" className={labelClass} {...props} />;
}

type SelectSeparatorProps = Omit<SelectPrimitive.Separator.Props, 'className'> & { className?: string };

function SelectSeparator({ className, ...props }: SelectSeparatorProps) {
  return <SelectPrimitive.Separator data-slot="select-separator" className={cn('my-1 h-px hairline-b', className)} {...props} />;
}

export { Select, SelectGroup, SelectTrigger, SelectValue, SelectContent, SelectItem, SelectLabel, SelectSeparator };
export type { SelectTriggerProps, SelectValueProps, SelectContentProps, SelectItemProps, SelectLabelProps, SelectSeparatorProps };
export type SelectProps = React.ComponentProps<typeof Select>;
