// A dropdown for a short list of plain choices (Gesso Select, never a native one). `items` is passed through so the
// trigger shows the label, not the raw value.
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";

export type ChoiceItem = { value: string; label: string; detail?: string; disabled?: boolean };

export function Choice({ value, items, onChange, label, width = 160, disabled }: {
  value: string; items: ChoiceItem[]; onChange: (v: string) => void; label: string; width?: number; disabled?: boolean;
}) {
  return (
    <Select items={items.map((i) => ({ value: i.value, label: i.label }))} value={value} onValueChange={(v) => onChange(v as string)} disabled={disabled}>
      <SelectTrigger style={{ width }} aria-label={label}><SelectValue /></SelectTrigger>
      <SelectContent>
        {items.map((i) => (
          // a two-line item grows past the list's 32 px row (as Input's microphone list does)
          <SelectItem key={i.value} value={i.value} disabled={i.disabled} className={i.detail ? "h-auto py-1.5" : undefined}>
            {i.detail ? <span className="flex flex-col gap-px leading-tight"><span>{i.label}</span><span className="text-xs text-muted-foreground">{i.detail}</span></span> : i.label}
          </SelectItem>
        ))}
      </SelectContent>
    </Select>
  );
}
