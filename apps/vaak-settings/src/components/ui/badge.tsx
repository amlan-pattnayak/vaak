import { cva } from 'class-variance-authority';
import type * as React from 'react';

import { cn } from '@/lib/utils';

// SPEC §6.1–6.2. Two kinds. `status`: a dot plus a mono uppercase label in a pill, the only pill in the grammar.
// `tag`: control radius on --gesso-fill. Colour comes from the kind and status, never from className (lint
// denies colour overrides on Badge).

type Status = 'live' | 'active' | 'idle' | 'error';

const dot: Record<Status, string> = {
  live: 'bg-success',
  active: 'bg-brand',
  idle: 'bg-subtle-foreground',
  error: 'bg-destructive',
};

const badgeVariants = cva('inline-flex max-w-full shrink-0 items-center gap-1.5 whitespace-nowrap select-none', {
  variants: {
    kind: {
      status: 'h-6 rounded-full bg-muted px-2.5 mono-label text-muted-foreground',
      tag: 'h-6 rounded-control bg-muted px-2 text-xs text-muted-foreground',
    },
  },
  defaultVariants: { kind: 'tag' },
});

type BadgeProps = Omit<React.ComponentProps<'span'>, 'className'> & { className?: string } & (
    | {
        /**
         * `status`: a dot and a mono label in a pill. `tag`: a label at the control radius.
         * @defaultValue 'tag'
         */
        kind: 'status';
        /**
         * The dot's colour: live, active, idle or error. Required when `kind` is `status`.
         */
        status: 'live' | 'active' | 'idle' | 'error';
      }
    | { kind?: 'tag'; status?: never }
  );

function Badge({ className, kind = 'tag', status, children, ...props }: BadgeProps) {
  return (
    <span data-slot="badge" data-kind={kind} data-status={status} className={cn(badgeVariants({ kind }), className)} {...props}>
      {kind === 'status' && status && <span data-slot="badge-dot" aria-hidden="true" className={cn('size-1.5 shrink-0 rounded-full', dot[status])} />}
      {children}
    </span>
  );
}

export { Badge, badgeVariants };
export type { BadgeProps, Status as BadgeStatus };
