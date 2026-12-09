// Pieces shared by Home and Models: the download bar and the memory meters.
import { useEffect } from "react";
import { motion, useReducedMotion, useSpring, useTransform } from "motion/react";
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



/** "Memory in use" (Home and Models): the graphics card, one figure as Windows gives it, and this PC's memory with
 *  vaak's share shaded apart. New readings glide on one spring rather than jump. */
export function MemoryMeters({ gpu, memory }: { gpu: Status["gpu"]; memory: Status["memory"] }) {
  return (
    <span className="mem-meters">
      {gpu && (
        <Meter label="Graphics card" total={gpu.totalMb} parts={[{ mb: gpu.parts.reduce((a, p) => a + p.mb, 0), i: 0 }]}
          below={<span>{gpu.name}</span>} />
      )}
      {memory && memory.totalMb > 0 && (
        <Meter label="Memory" total={memory.totalMb}
          parts={[{ mb: memory.vaakMb, i: 0 }, { mb: Math.max(0, memory.inUseMb - memory.vaakMb), i: 1 }]}
          below={<>
            <span className="flex items-center gap-1.5"><span className="gpu-key" data-i={0} />vaak <Figure mb={memory.vaakMb} /></span>
            <span className="flex items-center gap-1.5"><span className="gpu-key" data-i={1} />Other apps <Figure mb={Math.max(0, memory.inUseMb - memory.vaakMb)} /></span>
          </>} />
      )}
      {!gpu && <span className="mem-note">No NVIDIA graphics card, so the models run on the processor and use memory instead.</span>}
    </span>
  );
}

// The one spring (critically damped, so it never overshoots), long enough that readings a second apart blend into
// one movement. Under reduced motion a reading lands at once.
const GLIDE = { visualDuration: 0.8, bounce: 0 };
const fmt = (mb: number) => (mb > 0 && mb < 100 ? "<0.1" : (mb / 1024).toFixed(1));

function useGlide(target: number) {
  const reduce = useReducedMotion();
  const v = useSpring(target, GLIDE);
  useEffect(() => { if (reduce) v.jump(target); else v.set(target); }, [target, reduce, v]);
  return v;
}

function Figure({ mb, unit = true }: { mb: number; unit?: boolean }) {
  const text = useTransform(useGlide(mb), (x) => `${fmt(x)}${unit ? " GB" : ""}`);
  return <motion.span className="tabular-nums">{text}</motion.span>;
}

function Seg({ mb, total, i }: { mb: number; total: number; i: number }) {
  const width = useTransform(useGlide(mb), (x) => `${Math.max(0, Math.min(100, (x / total) * 100))}%`);
  return <motion.span className="gpu-seg" data-i={i} style={{ width }} />;
}

function Meter({ label, total, parts, below }: { label: string; total: number; parts: { mb: number; i: number }[]; below: React.ReactNode }) {
  const used = parts.reduce((a, p) => a + p.mb, 0);
  return (
    <span className="mem-meter">
      <span>{label}</span>
      <span className="gpu-bar" role="img" aria-label={`${label}: ${fmt(used)} of ${gb(total)} GB in use`}>
        {parts.map((p) => <Seg key={p.i} mb={p.mb} total={total} i={p.i} />)}
      </span>
      <span className="mem-num"><Figure mb={used} unit={false} /> <span>of {gb(total)} GB</span></span>
      <span className="mem-below">{below}</span>
    </span>
  );
}
