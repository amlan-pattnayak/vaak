'use client';

import { Field as FieldPrimitive } from '@base-ui/react/field';
import { Input as InputPrimitive } from '@base-ui/react/input';
import { createContext, useContext } from 'react';
import type * as React from 'react';

import { cn } from '@/lib/utils';

// SPEC §6.1–6.2. One labelled control: label above, description below, and the error replacing the
// description when the field is invalid. Control metrics are shared with select and button (md = 36px), so
// controlClass is exported for select's trigger. Label also works outside a Field (shadcn call sites use it
// standalone), so Field marks its subtree and Label picks Base UI's Field.Label only inside one.

const InField = createContext(false);

const controlClass = [
  'w-full min-w-0 rounded-control bg-transparent px-3 text-sm text-foreground edge',
  'placeholder:text-subtle-foreground',
  'transition duration-fast ease-settle',
  'outline-none focus-visible:outline-2 focus-visible:outline-solid focus-visible:outline-offset-3 focus-visible:outline-ring',
  'data-invalid:edge-danger',
  'data-disabled:pointer-events-none data-disabled:opacity-50',
].join(' ');

type FieldProps = Omit<FieldPrimitive.Root.Props, 'className'> & { className?: string };

function Field({ className, ...props }: FieldProps) {
  return (
    <InField.Provider value>
      <FieldPrimitive.Root data-slot="field" className={cn('flex flex-col gap-1.5', className)} {...props} />
    </InField.Provider>
  );
}

type LabelProps = Omit<FieldPrimitive.Label.Props, 'className'> & { className?: string };

const labelClass = 'text-sm font-medium text-foreground select-none data-disabled:opacity-50';

function Label({ className, ...props }: LabelProps) {
  if (!useContext(InField)) {
    return <label data-slot="label" className={cn(labelClass, className)} {...(props as React.ComponentProps<'label'>)} />;
  }
  return <FieldPrimitive.Label data-slot="label" className={cn(labelClass, className)} {...props} />;
}

type InputProps = Omit<InputPrimitive.Props, 'className' | 'size'> & { className?: string };

function Input({ className, ...props }: InputProps) {
  return <InputPrimitive data-slot="input" className={cn(controlClass, 'h-9', className)} {...props} />;
}

type TextareaProps = Omit<React.ComponentProps<'textarea'>, 'className'> & { className?: string };

function Textarea({ className, ...props }: TextareaProps) {
  return (
    <FieldPrimitive.Control
      data-slot="textarea"
      render={<textarea />}
      className={cn(controlClass, 'min-h-20 py-2 leading-relaxed', className)}
      {...(props as FieldPrimitive.Control.Props)}
    />
  );
}

type DescriptionProps = Omit<FieldPrimitive.Description.Props, 'className'> & { className?: string };

function Description({ className, ...props }: DescriptionProps) {
  return (
    <FieldPrimitive.Description
      data-slot="field-description"
      className={cn('text-xs text-muted-foreground data-invalid:hidden', className)}
      {...props}
    />
  );
}

type ErrorTextProps = Omit<FieldPrimitive.Error.Props, 'className'> & { className?: string };

/** Shown while the field is invalid. Pass `match` to tie it to one validity state; `match` true always shows it. */
function ErrorText({ className, ...props }: ErrorTextProps) {
  return <FieldPrimitive.Error data-slot="field-error" className={cn('text-xs text-destructive', className)} {...props} />;
}

export { Field, Label, Input, Textarea, Description, ErrorText, controlClass };
export type { FieldProps, LabelProps, InputProps, TextareaProps, DescriptionProps, ErrorTextProps };
