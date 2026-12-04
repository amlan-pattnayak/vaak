// Pieces shared by Home and Models: the download bar and the graphics-memory bar.
import type { Status } from "@/data";
import { pct } from "@/lib/issues";

export const gb = (mb: number) => (mb / 1024).toFixed(1);

export function DownloadProgress({ s }: { s: Status["speech"] }) {
  const d = s.download!, left = Math.max(0, (s.sizeMb - d.doneMb) / d.mbPerS);
  return (
    <span className="flex flex-col gap-1.5 pt-1">
      <span className="progress" role="progressbar" aria-valuemin={0} aria-valuemax={100} aria-valuenow={pct(s)} aria-label="Speech model download">
        <span style={{ width: `${pct(s)}%` }} />
      </span>
      <span className="text-xs tabular-nums text-muted-foreground">
        {d.doneMb} of {s.sizeMb} MB · {d.mbPerS.toFixed(1)} MB/s · about {left < 60 ? `${Math.ceil(left / 5) * 5} s` : `${Math.ceil(left / 60)} min`} left
      </span>
    </span>
  );
}

export function GpuBar({ gpu }: { gpu: NonNullable<Status["gpu"]> }) {
  return (
    <span className="flex flex-col gap-1.5 pt-1">
      <span className="gpu-bar" role="img" aria-label={gpu.parts.map((p) => `${p.label} ${gb(p.mb)} GB`).join(", ")}>
        {gpu.parts.map((p, i) => <span key={p.label} className="gpu-seg" data-i={gpu.parts.length === 1 ? 1 : i} style={{ width: `${(p.mb / gpu.totalMb) * 100}%` }} />)}
      </span>
      <span className="flex gap-3 text-xs">
        {gpu.parts.map((p, i) => <span key={p.label} className="flex items-center gap-1.5"><span className="gpu-key" data-i={gpu.parts.length === 1 ? 1 : i} />{p.label} <span className="tabular-nums text-subtle-foreground">{gb(p.mb)} GB</span></span>)}
        <span className="text-subtle-foreground">{gpu.name}</span>
      </span>
    </span>
  );
}

