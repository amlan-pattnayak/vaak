import { AlertDialog as AlertDialogPrimitive } from '@base-ui/react/alert-dialog';
import type * as React from 'react';

import { cn } from '@/lib/utils';
import { buttonVariants } from './button';

// SPEC §1.1b. A modal that asks to confirm a consequential action. Same surface and motion as dialog, no close icon:
// the user answers with Cancel or the action. AlertDialogAction takes a button `variant` (use `danger` for a
// destructive action). Part names follow shadcn's.

const AlertDialog = AlertDialogPrimitive.Root;
const AlertDialogTrigger = AlertDialogPrimitive.Trigger;
const AlertDialogPortal = AlertDialogPrimitive.Portal;

type AlertDialogContentProps = Omit<AlertDialogPrimitive.Popup.Props, 'className'> & { className?: string };

function AlertDialogContent({ className, ...props }: AlertDialogContentProps) {
  return (
    <AlertDialogPortal>
      <AlertDialogPrimitive.Backdrop
        data-slot="alert-dialog-overlay"
        className="fixed inset-0 z-50 bg-(--gesso-shade)/45 transition-opacity duration-base ease-settle data-starting-style:opacity-0 data-ending-style:opacity-0"
      />
      <AlertDialogPrimitive.Popup
        data-slot="alert-dialog-content"
        className={cn(
          'fixed inset-x-4 top-1/2 z-50 mx-auto flex max-w-sm -translate-y-1/2 flex-col gap-4 rounded-container bg-popover p-6 text-popover-foreground elev-floating outline-none',
          'transition duration-base ease-settle data-starting-style:opacity-0 data-ending-style:opacity-0',
          'motion-safe:data-starting-style:scale-95 motion-safe:data-ending-style:scale-95',
          className,
        )}
        {...props}
      />
    </AlertDialogPortal>
  );
}

type DivProps = Omit<React.ComponentProps<'div'>, 'className'> & { className?: string };

function AlertDialogHeader({ className, ...props }: DivProps) {
  return <div data-slot="alert-dialog-header" className={cn('flex flex-col gap-1.5', className)} {...props} />;
}

function AlertDialogFooter({ className, ...props }: DivProps) {
  return <div data-slot="alert-dialog-footer" className={cn('flex flex-col-reverse gap-2 sm:flex-row sm:justify-end', className)} {...props} />;
}

type AlertDialogTitleProps = Omit<AlertDialogPrimitive.Title.Props, 'className'> & { className?: string };

function AlertDialogTitle({ className, ...props }: AlertDialogTitleProps) {
  return <AlertDialogPrimitive.Title data-slot="alert-dialog-title" className={cn('font-display text-lg leading-snug font-semibold text-foreground', className)} {...props} />;
}

type AlertDialogDescriptionProps = Omit<AlertDialogPrimitive.Description.Props, 'className'> & { className?: string };

function AlertDialogDescription({ className, ...props }: AlertDialogDescriptionProps) {
  return <AlertDialogPrimitive.Description data-slot="alert-dialog-description" className={cn('text-sm text-muted-foreground', className)} {...props} />;
}

type AlertDialogCancelProps = Omit<AlertDialogPrimitive.Close.Props, 'className'> & { className?: string };

function AlertDialogCancel({ className, ...props }: AlertDialogCancelProps) {
  return <AlertDialogPrimitive.Close data-slot="alert-dialog-cancel" className={cn(buttonVariants({ variant: 'outline' }), className)} {...props} />;
}

type AlertDialogActionProps = Omit<React.ComponentProps<'button'>, 'className'> & {
  className?: string;
  /**
   * `danger` for an action that destroys or can't be undone.
   * @defaultValue 'primary'
   */
  variant?: 'primary' | 'danger';
};

function AlertDialogAction({ className, variant = 'primary', ...props }: AlertDialogActionProps) {
  return <button type="button" data-slot="alert-dialog-action" className={cn(buttonVariants({ variant }), className)} {...props} />;
}

export {
  AlertDialog, AlertDialogTrigger, AlertDialogPortal, AlertDialogContent, AlertDialogHeader, AlertDialogFooter,
  AlertDialogTitle, AlertDialogDescription, AlertDialogCancel, AlertDialogAction,
};
export type { AlertDialogContentProps, AlertDialogActionProps };
