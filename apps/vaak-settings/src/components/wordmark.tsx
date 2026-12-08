// "vaak." drawn as outlines of Anek Latin 600 (Ek Type, OFL), so the app never loads the face. The letters take
// the text colour; the dot is the tally lamp, the same --vaak-live red as the pill's lamp (DESIGN.md §3, §4).
import { WORDMARK } from "./wordmark-outline";

export function VaakWordmark({ height = 16, className }: { height?: number; className?: string }) {
  return (
    <svg role="img" aria-label="vaak" className={className} viewBox={WORDMARK.viewBox}
      height={height} width={Math.round(height * WORDMARK.aspect * 10) / 10}>
      <path d={WORDMARK.d} fill="currentColor" />
      <circle cx={WORDMARK.dot.cx} cy={WORDMARK.dot.cy} r={WORDMARK.dot.r} style={{ fill: "var(--vaak-live)" }} />
    </svg>
  );
}
