import { ToggleGroup as ToggleGroupPrimitive } from '@base-ui/react/toggle-group';
import type * as React from 'react';

import { cn } from '@/lib/utils';
import { Toggle, type ToggleProps } from './toggle';

// SPEC §1.1b. A set of toggles: one value (`multiple` off) or several. Items are Toggle, so they look the same alone
// or grouped; the group adds a shared edge when `variant="outline"`.

type ToggleGroupProps = Omit<ToggleGroupPrimitive.Props, 'className'> & {
  className?: string;
  /**
   * `outline` draws one edge around the whole group.
   * @defaultValue 'default'
   */
  variant?: 'default' | 'outline';
};

function ToggleGroup({ className, variant = 'default', ...props }: ToggleGroupProps) {
  return (
    <ToggleGroupPrimitive
      data-slot="toggle-group"
      data-variant={variant}
      className={cn('inline-flex items-center gap-1 rounded-control', variant === 'outline' && 'p-0.5 edge-strong', className)}
      {...props}
    />
  );
}

function ToggleGroupItem({ size = 'sm', ...props }: ToggleProps) {
  return <Toggle data-slot="toggle-group-item" size={size} {...props} />;
}

export { ToggleGroup, ToggleGroupItem };
export type { ToggleGroupProps };
export type ToggleGroupItemProps = React.ComponentProps<typeof ToggleGroupItem>;
