// Review sheet (mock-up only, ?view=pill): every pill state in both directions, as a capsule and with 16 px corners,
// on a light and a dark wallpaper. Not part of the product.
import { Pill, type PillProps } from "@/components/pill";

const STATES: { name: string; p: Partial<PillProps> }[] = [
  { name: "Loading models", p: { phase: "warming", target: "claude", mode: "AGENT" } },
  { name: "Listening", p: { phase: "listening", level: 0.62, target: "claude", mode: "AGENT" } },
  { name: "Listening · cloud", p: { phase: "listening", level: 0.48, target: "Slack", mode: "PROSE", cloud: true } },
  { name: "Writing", p: { phase: "processing", target: "claude", mode: "AGENT" } },
  { name: "Pasted", p: { phase: "done", target: "claude", words: 17 } },
  { name: "Warning", p: { phase: "warning", message: "Admin window: can't paste here. It's on the clipboard." } },
];

function Column({ variant, shape }: { variant: PillProps["variant"]; shape: PillProps["shape"] }) {
  return (
    <div className="flex flex-col gap-2">
      <h2 className="text-sm font-semibold">{variant === "tally" ? "Tally" : "Headline"} · {shape === "capsule" ? "capsule" : "16 px corners"}</h2>
      {(["light", "dark"] as const).map((wall) => (
        <div key={wall} className="review-wall" data-wall={wall}>
          {STATES.map((s) => (
            <div key={s.name} className="flex items-center gap-4">
              <span className="w-28 shrink-0 text-xs review-label">{s.name}</span>
              <Pill variant={variant} shape={shape} phase="ready" {...s.p} />
            </div>
          ))}
        </div>
      ))}
    </div>
  );
}

export function PillReview() {
  return (
    <div className="h-dvh overflow-auto bg-background p-8 text-foreground">
      <h1 className="mb-1 text-xl font-semibold">vaak pill · every state</h1>
      <p className="mb-6 text-sm text-muted-foreground">Drawn in HTML for review; the shipped pill is drawn by Rune. Motion isn't shown here.</p>
      <div className="grid grid-cols-2 gap-x-10 gap-y-8">
        <Column variant="tally" shape="capsule" />
        <Column variant="tally" shape="r16" />
        <Column variant="headline" shape="capsule" />
        <Column variant="headline" shape="r16" />
      </div>
    </div>
  );
}
