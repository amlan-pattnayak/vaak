// Settings rows on hairlines (doc 05 §5): a title and one grey line of detail on the left, the control or a summary
// value on the right. Groups are a sentence-case heading over rows — no card around them. A row that opens a page
// shows its summary value and a chevron (summary first, detail on request). In Headline the group heading hangs from
// a full-width rule, the way letters hang from the शिरोरेखा.
import { ChevronRight, type LucideIcon } from "@/components/icons";
import { cn } from "@/lib/utils";

/** `parent`: a sub-page's title reads "Modes / Apps and terminals", and "Modes" goes back. It stays on the title's
 *  line, so the title still hangs from the headline rule. */
export function PageHeader({ title, sub, action, parent }: { title: string; sub?: React.ReactNode; action?: React.ReactNode; parent?: { label: string; onClick: () => void } }) {
  return (
    <header className="page-header flex items-end gap-4 pb-5">
      <div className="flex min-w-0 flex-1 flex-col gap-1">
        <h1 className="page-title">
          {parent && <><button type="button" className="page-crumb" onClick={parent.onClick} aria-label={`Back to ${parent.label}`}>{parent.label}</button><span className="page-crumb-sep" aria-hidden>/</span></>}
          {title}
        </h1>
        {sub && <p className="text-sm text-muted-foreground">{sub}</p>}
      </div>
      {action}
    </header>
  );
}

export function Group({ label, note, action, children, className }: {
  label?: string; note?: React.ReactNode; children: React.ReactNode; className?: string;
  /** a quiet link on the label's line, such as "All history" */
  action?: React.ReactNode;
}) {
  return (
    <section className={cn("group-block", className)}>
      {label && (action ? <div className="group-head"><h2 className="group-label">{label}</h2>{action}</div> : <h2 className="group-label">{label}</h2>)}
      <div className="rows">{children}</div>
      {note && <p className="group-note">{note}</p>}
    </section>
  );
}

type RowProps = {
  title: React.ReactNode;
  sub?: React.ReactNode;
  icon?: LucideIcon;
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
      {Icon && <Icon className="row-icon size-[18px] shrink-0 text-muted-foreground" />}
      <span className="flex min-w-0 flex-1 flex-col gap-0.5 text-left">
        <span className="row-title">{title}</span>
        {sub && <span className="row-sub">{sub}</span>}
      </span>
      {value && <span className="row-value shrink-0">{value}</span>}
      {control}
      {onOpen && <ChevronRight className="size-4 shrink-0 text-subtle-foreground" />}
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
