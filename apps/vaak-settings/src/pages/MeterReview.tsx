// Review sheet (mock-up only, ?view=meter): the Tally pill's level meter, five ways, all fed the same live voice.
// "Quiet" and "Pause" show how each one behaves for a soft speaker and how it falls back when you stop.
import { useEffect, useState } from "react";
import { bridge } from "@/data";
import { Pill } from "@/components/pill";
import { Segmented } from "@/components/segmented";
import type { MeterKind } from "@/components/meters";

const CANDIDATES: { kind: MeterKind; name: string; idea: string; rune: string }[] = [
  { kind: "peak", name: "Chosen · A + peak", idea: "The bar with studio ballistics, plus the ladder's held peak: a lit segment that waits 0.7 s, then falls; white when you're loud.", rune: "WidthFrac + Offset/Fill, enter/leave animations" },
  { kind: "bar", name: "Before", idea: "The single level bar, following the raw level.", rune: "WidthFrac (proven in the spike)" },
  { kind: "ladder", name: "B · Ladder", idea: "A 14-segment studio meter; the last two segments run white when you're loud; the peak segment stays lit.", rune: "14 × live Fill" },
  { kind: "bloom", name: "C · Bloom", idea: "No meter: the tally lamp's halo breathes with your voice. The pill gets shorter.", rune: "Scale + Opacity on one halo" },
  { kind: "beads", name: "D · Beads", idea: "Each syllable leaves a dot that drifts back and fades: the rhythm of your speech, not its loudness.", rune: "pool of 8 dots: Offset + Opacity + Scale" },
];

export function MeterReview() {
  const [voice, setVoice] = useState("normal");
  const [level, setLevel] = useState(0);
  useEffect(() => bridge.onLevel((v) => setLevel(v)), []);
  const shown = voice === "pause" ? 0 : voice === "quiet" ? level * 0.4 : level;
  return (
    <div className="h-dvh overflow-auto bg-background p-10 text-foreground">
      <div className="mx-auto flex max-w-[980px] flex-col gap-8">
        <header className="flex items-end gap-6">
          <div className="flex-1">
            <h1 className="text-xl font-semibold">Tally pill · level meter</h1>
            <p className="text-sm text-muted-foreground">Five meters fed the same voice. All four new ones rise in 12 ms and fall over 300 ms, like a studio meter.</p>
          </div>
          <Segmented id="voice" label="Voice" value={voice} onValueChange={setVoice} className="w-[260px]"
            options={[{ value: "normal", label: "Normal" }, { value: "quiet", label: "Quiet" }, { value: "pause", label: "Pause" }]} />
        </header>
        <div className="review-wall" data-wall="dark">
          {CANDIDATES.map((c) => (
            <div key={c.kind} className="grid grid-cols-[150px_360px_1fr] items-center gap-6 py-2">
              <span className="text-sm font-semibold">{c.name}</span>
              <span><Pill variant="tally" phase="listening" meter={c.kind} level={shown} target="claude" mode="AGENT" /></span>
              <span className="flex flex-col gap-1 text-xs"><span className="review-label">{c.idea}</span><span className="opacity-55">Rune: {c.rune}</span></span>
            </div>
          ))}
        </div>
        <div className="review-wall" data-wall="light">
          {CANDIDATES.map((c) => (
            <div key={c.kind} className="grid grid-cols-[150px_360px_1fr] items-center gap-6 py-1">
              <span className="text-sm font-semibold">{c.name}</span>
              <span><Pill variant="tally" phase="listening" meter={c.kind} level={shown} target="claude" mode="AGENT" /></span>
              <span />
            </div>
          ))}
        </div>
      </div>
    </div>
  );
}
