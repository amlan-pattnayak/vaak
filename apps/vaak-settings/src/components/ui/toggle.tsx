import { Toggle as TogglePrimitive } from '@base-ui/react/toggle';
import { cva, type VariantProps } from 'class-variance-authority';
import type * as React from 'react';

import { cn } from '@/lib/utils';

// SPEC §1.1b. A two-state button that stays pressed. On = the on fill (bg-pressed-on: at least 12% ink at every press
// depth, DECISIONS #30, so on never reads as off; deeper with the depth),
// full-strength text and the inset elevation (§3.6: nothing more in screen, a crease or a recess in paper and bronze),
// its ring the variant's own (none, or the strong edge). Held, it answers like button: the pressed fill and inset,
// down at once, no size change (decision at the time of build, 2026-10-07). Sizes match button's. shadcn's `default` /
// `outline` variants are kept so its call sites keep working.

const toggleVariants = cva(
  [
    'inline-flex shrink-0 items-center justify-center gap-2 whitespace-nowrap rounded-control text-sm font-medium text-muted-foreground select-none',
    'elev-key hover:bg-key-hover hover:text-foreground',
    // On latches the key down (DECISIONS #31); held moves it as a button does.
    'data-pressed:bg-pressed-on data-pressed:text-foreground data-pressed:key-down data-pressed:hover:bg-pressed-on',
    'active:bg-pressed active:text-foreground active:key-down active:key-held',
    'outline-none focus-visible:outline-2 focus-visible:outline-solid focus-visible:outline-offset-3 focus-visible:outline-ring',
    'data-disabled:pointer-events-none data-disabled:opacity-50 [&_svg]:pointer-events-none [&_svg]:shrink-0',
  ].join(' '),
  {
    variants: {
      // default has no body (a ghost), so it is never a key; outline is a key in a keyed style.
      variant: { default: 'bg-transparent elev-ring-none key-bodiless', outline: 'bg-key-body elev-ring-strong key-face-surface' },
      size: { sm: 'h-8 px-2.5', md: 'h-9 px-3', lg: 'h-10 px-4', icon: 'size-9', default: 'h-9 px-3' },
    },
    defaultVariants: { variant: 'default', size: 'md' },
  },
);

type ToggleVariants = VariantProps<typeof toggleVariants>;

type ToggleProps = Omit<TogglePrimitive.Props, 'className'> & {
  className?: string;
  /**
   * `outline` adds an edge around the toggle.
   * @defaultValue 'default'
   */
  variant?: ToggleVariants['variant'];
  /**
   * Height and padding, matching button's sizes; `icon` is square. shadcn's `default` is accepted as `md`.
   * @defaultValue 'md'
   */
  size?: ToggleVariants['size'];
};

function Toggle({ className, variant, size, ...props }: ToggleProps) {
  return <TogglePrimitive data-slot="toggle" className={cn(toggleVariants({ variant, size }), className)} {...props} />;
}

export { Toggle, toggleVariants };
export type { ToggleProps };
