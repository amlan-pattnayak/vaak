// Pages for a long list whose order stays put (the Dictionary, A–Z): where you are ("26–50 of 500"), previous and
// next, and page numbers (the first, the last, and the ones beside the current page). A newest-first log uses
// "Show more" instead, because each new entry would shift every page.
import { ChevronLeft, ChevronRight } from "@/components/icons";

export const PAGE_SIZE = 25;

export function Pager({ total, page, onPage, size = PAGE_SIZE, label }: { total: number; page: number; onPage: (p: number) => void; size?: number; label: string }) {
  const pages = Math.ceil(total / size);
  if (pages <= 1) return null;
  const at = Math.min(Math.max(1, page), pages);
  const shown = [...new Set([1, at - 1, at, at + 1, pages])].filter((p) => p >= 1 && p <= pages).sort((a, b) => a - b);
  const nums: React.ReactNode[] = [];
  shown.forEach((p, i) => {
    if (i > 0 && p - shown[i - 1] > 1) nums.push(<span key={`gap${p}`} className="pager-gap" aria-hidden>…</span>);
    nums.push(
      <button key={p} type="button" className="filter-pill pager-num" data-active={p === at || undefined} aria-current={p === at ? "page" : undefined}
        aria-label={`Page ${p}`} onClick={() => onPage(p)}>{p}</button>,
    );
  });
  return (
    <nav className="pager" aria-label={label}>
      <span className="pager-count">{(at - 1) * size + 1}–{Math.min(at * size, total)} of {total}</span>
      <span className="pager-pages">
        <button type="button" className="icon-btn" aria-label="Previous page" disabled={at === 1} onClick={() => onPage(at - 1)}><ChevronLeft className="size-3.5" weight="bold" /></button>
        {nums}
        <button type="button" className="icon-btn" aria-label="Next page" disabled={at === pages} onClick={() => onPage(at + 1)}><ChevronRight className="size-3.5" weight="bold" /></button>
      </span>
    </nav>
  );
}

/** "Show 25 more · 40 older" / "Show less": batch reveal and collapse for a newest-first list. */
export function ShowMore({
  left,
  onMore,
  canShowLess = false,
  onLess,
  size = PAGE_SIZE,
  noun = "older",
}: {
  left: number;
  onMore: () => void;
  canShowLess?: boolean;
  onLess?: () => void;
  size?: number;
  noun?: string;
}) {
  const hasMore = left > 0;
  const hasLess = Boolean(canShowLess && onLess);
  if (!hasMore && !hasLess) return null;
  if (hasMore && hasLess) {
    return (
      <div className="more-bar">
        <button type="button" className="more-btn" onClick={onMore}>
          Show {Math.min(size, left)} more<span className="more-btn-left">· {left} {noun}</span>
        </button>
        <button type="button" className="more-btn more-btn-less" onClick={onLess}>
          Show less
        </button>
      </div>
    );
  }
  if (hasMore) {
    return (
      <button type="button" className="more-btn" onClick={onMore}>
        Show {Math.min(size, left)} more<span className="more-btn-left">· {left} {noun}</span>
      </button>
    );
  }
  return (
    <button type="button" className="more-btn" onClick={onLess}>
      Show less<span className="more-btn-left">· first {size}</span>
    </button>
  );
}
