// Level meters for the Tally pill. All four use broadcast-meter ballistics: they rise almost at once (12 ms) and fall
// slowly (300 ms), and a peak mark holds for 0.7 s before it falls. That is how studio meters (PPMs) move, and why
// they read as calm rather than twitchy. Each design maps onto Rune's live bindings (no view rebuild per frame):
//   ladder — 14 segments, each a Live opacity/fill;     peak — WidthFrac + an Offset tick
//   bloom  — Scale on a halo behind the lamp;            beads — a pool of 8 dots, each Live Offset + Opacity + Scale
// Rune's bindings take separate `enter` and `leave` animations, which is exactly fast-attack / slow-release.
import { useEffect, useRef, useState } from "react";

export type MeterKind = "bar" | "peak" | "ladder" | "bloom" | "beads";

/** Fast attack, slow release, and a held peak. Runs per animation frame off the latest level. */
export function useBallistics(level: number, live: boolean) {
  const target = useRef(level);
  target.current = level;
  const [v, setV] = useState({ lvl: 0, peak: 0, t: 0 });
  useEffect(() => {
    if (!live) { setV({ lvl: 0, peak: 0, t: 0 }); return; }
    let raf = 0, last = performance.now(), lvl = 0, peak = 0, held = 0;
    const tick = (t: number) => {
      const dt = Math.min(0.05, (t - last) / 1000); last = t;
      const x = target.current;
      lvl += (x - lvl) * Math.min(1, dt / (x > lvl ? 0.012 : 0.3));
      if (lvl >= peak) { peak = lvl; held = 0; } else { held += dt; if (held > 0.7) peak = Math.max(lvl, peak - dt * 0.8); }
      setV({ lvl, peak, t });
      raf = requestAnimationFrame(tick);
    };
    raf = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(raf);
  }, [live]);
  return v;
}

/** Peak (chosen, 2026-12-05): the single bar with ballistics, and the ladder's held peak — a lit 3 px segment that
 *  stays where your last peak was for 0.7 s, then falls. It turns white in the top seventh, as the ladder's hot
 *  segments do. Rune: WidthFrac for the bar, Offset (+ Fill for hot) for the segment. */
export function PeakMeter({ lvl, peak }: { lvl: number; peak: number }) {
  const W = 56, SEG = 3, x = Math.max(0, Math.min(W - SEG, peak * W - SEG));
  return (
    <span className="m-peak">
      <span className="m-peak-fill" style={{ transform: `scaleX(${Math.max(0.03, lvl)})` }} />
      <span className="m-peak-seg" data-hot={peak > 6 / 7 || undefined} style={{ transform: `translateX(${x}px)`, opacity: peak > 0.06 ? 1 : 0 }} />
    </span>
  );
}

/** Ladder: a 14-segment studio meter; the last two segments are "hot" (white), the held peak stays lit. */
export function LadderMeter({ lvl, peak }: { lvl: number; peak: number }) {
  const N = 14, lit = Math.round(lvl * N), pk = Math.max(0, Math.round(peak * N) - 1);
  return (
    <span className="m-ladder" aria-hidden>
      {Array.from({ length: N }, (_, i) => (
        <span key={i} className="m-seg" data-hot={i >= N - 2 || undefined} data-on={i < lit || (i === pk && peak > 0.08) || undefined} />
      ))}
    </span>
  );
}

/** Bloom: no meter at all — the tally lamp's halo breathes with your voice. */
export function BloomLamp({ lvl }: { lvl: number }) {
  return (
    <span className="m-bloom" aria-hidden>
      <span className="m-bloom-halo" style={{ transform: `scale(${1 + lvl * 1.5})`, opacity: 0.2 + lvl * 0.35 }} />
      <span className="m-bloom-core" />
    </span>
  );
}

/** Beads: each syllable leaves a dot that drifts left and fades — the rhythm of speech, not its loudness. */
export function BeadTrail({ level, live }: { level: number; live: boolean }) {
  const [beads, setBeads] = useState<{ id: number; born: number; size: number }[]>([]);
  const [now, setNow] = useState(0);
  const prev = useRef(0), armed = useRef(true), id = useRef(0);
  useEffect(() => {
    if (!live) { setBeads([]); return; }
    // an onset: the level rises past 0.35 after dipping below 0.25 (the gap between syllables)
    if (level < 0.25) armed.current = true;
    if (armed.current && level > 0.35 && level > prev.current) {
      armed.current = false;
      const t = performance.now();
      setBeads((b) => [...b.filter((x) => t - x.born < 2000).slice(-7), { id: id.current++, born: t, size: level }]);
    }
    prev.current = level;
  }, [level, live]);
  useEffect(() => {
    if (!live) return;
    let raf = 0; const f = (t: number) => { setNow(t); raf = requestAnimationFrame(f); }; raf = requestAnimationFrame(f);
    return () => cancelAnimationFrame(raf);
  }, [live]);
  return (
    <span className="m-beads" aria-hidden>
      {beads.map((b) => {
        const age = (now - b.born) / 1000;
        if (age > 2 || age < 0) return null;
        const d = 3 + b.size * 4;
        return <span key={b.id} className="m-bead" style={{ width: d, height: d, transform: `translateX(${-age * 30}px)`, opacity: 1 - age / 2 }} />;
      })}
    </span>
  );
}
