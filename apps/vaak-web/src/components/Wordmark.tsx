// "vaak." drawn as outlines of Anek Latin 600 (Ek Type, OFL), the same wordmark as the settings app; the page
// never loads the face. Letters take the text colour; the dot is the tally-lamp red.
import { WORDMARK } from "./wordmark-outline";

export function Wordmark({ height = 17, dot = "#f2463a", className }: { height?: number; dot?: string; className?: string }) {
  return (
    <svg role="img" aria-label="vaak" className={className} viewBox={WORDMARK.viewBox}
      height={height} width={Math.round(height * WORDMARK.aspect * 10) / 10}>
      <path d={WORDMARK.d} fill="currentColor" />
      <circle cx={WORDMARK.dot.cx} cy={WORDMARK.dot.cy} r={WORDMARK.dot.r} fill={dot} />
    </svg>
  );
}
