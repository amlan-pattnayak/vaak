import type * as React from 'react';

import { cn } from '@/lib/utils';

// SPEC §1.1b. A key or a shortcut, in the mono face (a mono micro-detail, §6.1). KbdGroup sets keys side by side.

type KbdProps = Omit<React.ComponentProps<'kbd'>, 'className'> & { className?: string };

function Kbd({ className, ...props }: KbdProps) {
  return (
    <kbd
      data-slot="kbd"
      className={cn(
        'inline-flex h-5 min-w-5 items-center justify-center rounded-control-inset bg-muted px-1 font-mono text-xs text-muted-foreground edge select-none',
        className,
      )}
      {...props}
    />
  );
}

type KbdGroupProps = Omit<React.ComponentProps<'span'>, 'className'> & { className?: string };

function KbdGroup({ className, ...props }: KbdGroupProps) {
  return <span data-slot="kbd-group" className={cn('inline-flex items-center gap-1', className)} {...props} />;
}

export { Kbd, KbdGroup };
export type { KbdProps, KbdGroupProps };
