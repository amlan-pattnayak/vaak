import { Radio as RadioPrimitive } from '@base-ui/react/radio';
import { RadioGroup as RadioGroupPrimitive } from '@base-ui/react/radio-group';
import { cva, type VariantProps } from 'class-variance-authority';
import type * as React from 'react';

import { cn } from '@/lib/utils';

// SPEC §1.1b. Exactly one of a few visible options. Part names follow shadcn's (RadioGroup, RadioGroupItem).
// The selected mark is drawn on the radio itself, never as a separate child, so it stays centred at any screen
// scaling (a separate dot can snap a device pixel away from its ring). Two looks (Amlan, 2026-10-04):
// - `filled` (default): round; selected = the accent ring 5px deep around an on-accent centre.
// - `shape`: the theme's small-control radius (a 4px rounded square in the default theme, square in the others); selected = a
//   1px accent edge and a concentric filled block, the background clipped to the content box. Never a check mark,
//   so it never reads as a checkbox once selected.

const radioVariants = cva(
  [
    'inline-flex size-4 shrink-0 cursor-pointer box-border bg-transparent edge-control',
    'transition duration-fast ease-settle data-invalid:edge-danger',
    'outline-none focus-visible:outline-2 focus-visible:outline-solid focus-visible:outline-offset-2 focus-visible:outline-ring',
    'data-disabled:pointer-events-none data-disabled:opacity-50',
  ].join(' '),
  {
    variants: {
      variant: {
        filled: 'rounded-full data-checked:bg-primary-foreground data-checked:inset-ring-5 data-checked:inset-ring-primary',
        shape: 'rounded-control-inset data-checked:bg-brand-text data-checked:bg-clip-content data-checked:p-1 data-checked:inset-ring-1 data-checked:inset-ring-brand-text',
      },
    },
    defaultVariants: { variant: 'filled' },
  },
);

type RadioGroupProps = Omit<RadioGroupPrimitive.Props, 'className'> & { className?: string };

function RadioGroup({ className, ...props }: RadioGroupProps) {
  return <RadioGroupPrimitive data-slot="radio-group" className={cn('flex flex-col gap-3', className)} {...props} />;
}

type RadioGroupItemProps = Omit<RadioPrimitive.Root.Props, 'className'> & {
  className?: string;
  /**
   * `filled`: round, with an accent ring around an on-accent centre. `shape`: the theme's small-control radius with a filled block.
   * @defaultValue 'filled'
   */
  variant?: VariantProps<typeof radioVariants>['variant'];
};

function RadioGroupItem({ className, variant, ...props }: RadioGroupItemProps) {
  return <RadioPrimitive.Root data-slot="radio-group-item" data-variant={variant ?? 'filled'} className={cn(radioVariants({ variant }), className)} {...props} />;
}

export { RadioGroup, RadioGroupItem, radioVariants };
export type { RadioGroupProps, RadioGroupItemProps };
