import { Button as ButtonPrimitive } from '@base-ui/react/button';
import { cva, type VariantProps } from 'class-variance-authority';
import type * as React from 'react';

import { cn } from '@/lib/utils';

// SPEC §6.1–6.2. Variants and sizes are Gesso's; shadcn's names are accepted as aliases (fix pass M13) so
// stock components that call buttonVariants({ variant: 'default' | 'destructive', size: 'xs' | 'icon-sm' … })
// keep working. `danger` is a tinted outline: no text token sits on a danger fill (step 8).
// Held (decision at the time of build, 2026-10-07): every variant but link answers the press at once, in colour only (no size change): it
// takes the pressed fill (a step above hover; primary dims instead), as deep as the press depth says (DECISIONS #30:
// the material's default, or a data-gesso-press region; never set per button), and sinks to the inset level, which the material draws (nothing more in
// screen; a recess in paper and bronze). It goes down instantly and comes back on the base transition. Each variant
// names its own inset ring, so holding a ghost button doesn't draw an edge and danger keeps its red one.
// Held = key-down (its lift goes to inset; a key travels) and key-held (abyss's move). elev-key draws the button as the
// product's button style says (DECISIONS #31): flat, today's button, unless a data-gesso-buttons region says crisp, soft,
// cast or mechanical. Each variant names its ring, its key face and what its fills sit on.
const press = 'active:key-down active:key-held';
const variant = {
  // Held, primary dims (a press sinks): its hover colour is brighter in dark mode, and a bright flash on release read
  // as the button popping bigger.
  primary: `bg-primary text-primary-foreground hover:bg-brand-hover active:pressed-dim elev-ring-none key-face-primary ${press}`,
  secondary: `bg-key-secondary text-secondary-foreground hover:bg-pressed active:bg-pressed elev-ring-none key-face-secondary ${press}`,
  // A ghost has no body, so it is never a key.
  ghost: `hover:bg-accent hover:text-accent-foreground active:bg-pressed elev-ring-none key-bodiless ${press}`,
  outline: `bg-key-body hover:bg-key-hover active:bg-pressed elev-ring-strong key-face-surface ${press}`,
  danger: `bg-key-body text-destructive hover:bg-key-hover active:bg-pressed elev-ring-danger key-face-danger ${press}`,
  link: 'text-brand-text underline-offset-4 hover:underline elev-ring-none key-bodiless',
};

const size = {
  sm: 'h-8 gap-1.5 px-3 text-xs',
  md: 'h-9 px-4 text-sm',
  lg: 'h-10 px-6 text-sm',
  icon: 'size-9',
  'icon-xs': 'size-6',
  'icon-sm': 'size-8',
  'icon-lg': 'size-10',
};

const buttonVariants = cva(
  [
    'inline-flex shrink-0 items-center justify-center gap-2 whitespace-nowrap rounded-control font-medium select-none',
    'elev-key',
    'outline-none focus-visible:outline-2 focus-visible:outline-solid focus-visible:outline-offset-3 focus-visible:outline-ring',
    'data-disabled:pointer-events-none data-disabled:opacity-50',
    '[&_svg]:pointer-events-none [&_svg]:shrink-0',
  ].join(' '),
  {
    variants: {
      variant: { ...variant, default: variant.primary, destructive: variant.danger },
      size: { ...size, default: size.md, xs: size.sm },
    },
    defaultVariants: { variant: 'primary', size: 'md' },
  },
);

type ButtonVariants = VariantProps<typeof buttonVariants>;

type ButtonProps = Omit<ButtonPrimitive.Props, 'className'> & {
  className?: string;
  /**
   * The look. shadcn's `default` and `destructive` are accepted as `primary` and `danger`.
   * @defaultValue 'primary'
   */
  variant?: ButtonVariants['variant'];
  /**
   * Height and padding; the `icon` sizes are square. shadcn's `default` and `xs` are accepted as `md` and `sm`.
   * @defaultValue 'md'
   */
  size?: ButtonVariants['size'];
  /**
   * The button's keyboard shortcut, printed after its label (on the key, in the mechanical style) and announced through
   * `aria-keyshortcuts`: "⌘S", "⇧⌘P", "Ctrl+S". It only says what the shortcut is; the product binds the keys.
   */
  shortcut?: string;
  ref?: React.Ref<HTMLElement>;
};

/** Mac glyphs and the usual words, as aria-keyshortcuts names its keys. */
const KEY_NAMES: Record<string, string> = {
  '⌘': 'Meta', '⌃': 'Control', '⌥': 'Alt', '⇧': 'Shift', '↵': 'Enter', '⏎': 'Enter', '⌫': 'Backspace', '⌦': 'Delete', '⎋': 'Escape', '⇥': 'Tab',
  cmd: 'Meta', command: 'Meta', meta: 'Meta', ctrl: 'Control', control: 'Control', alt: 'Alt', opt: 'Alt', option: 'Alt', shift: 'Shift',
  enter: 'Enter', return: 'Enter', esc: 'Escape', escape: 'Escape', del: 'Delete', delete: 'Delete', backspace: 'Backspace', space: 'Space', tab: 'Tab',
};

/** "⇧⌘P" → "Shift+Meta+P"; "Ctrl+S" → "Control+S". */
function keyShortcuts(shortcut: string): string {
  const parts = shortcut.includes('+') ? shortcut.split('+') : (shortcut.match(/[⌘⌃⌥⇧↵⏎⌫⌦⎋⇥]|[^⌘⌃⌥⇧↵⏎⌫⌦⎋⇥]+/gu) ?? []);
  return parts
    .map((p) => p.trim())
    .filter(Boolean)
    .map((p) => KEY_NAMES[p] ?? KEY_NAMES[p.toLowerCase()] ?? (p.length === 1 ? p.toUpperCase() : p))
    .join('+');
}

function Button({ className, variant = 'primary', size = 'md', shortcut, children, ...props }: ButtonProps) {
  const icon = String(size).startsWith('icon');
  return (
    <ButtonPrimitive
      data-slot="button"
      data-variant={variant}
      data-size={size}
      aria-keyshortcuts={shortcut ? keyShortcuts(shortcut) : undefined}
      className={cn(buttonVariants({ variant, size }), className)}
      {...props}
    >
      {children}
      {/* An icon button has no room for it; aria-keyshortcuts still says it. */}
      {shortcut && !icon && (
        <kbd data-slot="button-shortcut" aria-hidden="true" className="font-mono text-xs font-normal opacity-60">
          {shortcut}
        </kbd>
      )}
    </ButtonPrimitive>
  );
}

export { Button, buttonVariants, keyShortcuts, type ButtonProps };
