// Settings rows on hairlines (doc 05 §5): a title and one grey line of detail on the left, the control or a summary
// value on the right. Groups are a sentence-case heading over rows — no card around them. A row that opens a page
// shows its summary value and a chevron (summary first, detail on request). In Headline the group heading hangs from
// a full-width rule, the way letters hang from the शिरोरेखा.
import { ChevronRight } from "lucide-react";
import { cn } from "@/lib/utils";

export function PageHeader({ title, sub, action }: { title: string; sub?: React.ReactNode; action?: React.ReactNode }) {
  return (
    <header className="page-header flex items-end gap-4 pb-5">
      <div className="flex min-w-0 flex-1 flex-col gap-1">
        <h1 className="page-title">{title}</h1>
        {sub && <p className="text-sm text-muted-foreground">{sub}</p>}
      </div>
      {action}
    </header>
  );
}

export function Group({ label, note, children, className }: { label?: string; note?: React.ReactNode; children: React.ReactNode; className?: string }) {
  return (
    <section className={cn("group-block", className)}>
      {label && <h2 className="group-label">{label}</h2>}
      <div className="rows">{children}</div>
      {note && <p className="group-note">{note}</p>}
    </section>
  );
}

type RowProps = {
  title: React.ReactNode;
  sub?: React.ReactNode;
  icon?: React.ComponentType<{ className?: string; strokeWidth?: number }>;
  value?: React.ReactNode;
  control?: React.ReactNode;
  onOpen?: () => void;
  disabled?: boolean;
  below?: React.ReactNode; // a line under the row (conflicts, caveats)
  className?: string;
};

export function Row({ title, sub, icon: Icon, value, control, onOpen, disabled, below, className }: RowProps) {
  const body = (
    <>
      {Icon && <Icon className="row-icon size-[18px] shrink-0 text-muted-foreground" strokeWidth={1.7} />}
      <span className="flex min-w-0 flex-1 flex-col gap-0.5 text-left">
        <span className="row-title">{title}</span>
        {sub && <span className="row-sub">{sub}</span>}
      </span>
      {value && <span className="row-value shrink-0">{value}</span>}
      {control}
      {onOpen && <ChevronRight className="size-4 shrink-0 text-subtle-foreground" strokeWidth={1.8} />}
    </>
  );
  const cls = cn("row", disabled && "row-disabled", className);
  return (
    <div className="row-wrap">
      {onOpen && !disabled
        ? <button type="button" onClick={onOpen} className={cn(cls, "row-button w-full")}>{body}</button>
        : <div className={cls}>{body}</div>}
      {below}
    </div>
  );
}
