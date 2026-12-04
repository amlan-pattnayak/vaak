// Mock-up only: a pretend dictation, so the pill and the status lamp can be seen moving. Hold Right Alt anywhere in
// the window (or hold the Try button): Listening while held, then Writing, then Pasted, then back to Ready.
// In the shipped app this state arrives from vaak over the pipe; the components that show it do not change.
import { useSyncExternalStore } from "react";
import { bridge } from "@/data";

export type Phase = "ready" | "warming" | "listening" | "processing" | "done" | "warning";
export type SimState = { phase: Phase; level: number; heldMs: number; message?: string };

let state: SimState = { phase: "ready", level: 0, heldMs: 0 };
const subs = new Set<() => void>();
const set = (s: Partial<SimState>) => { state = { ...state, ...s }; subs.forEach((f) => f()); };

let stopLevel: (() => void) | null = null;
let started = 0;
let timers: number[] = [];
/** While a hotkey row is listening, Right Alt belongs to it, not to dictation. */
export let recorderActive = false;
export const setRecorderActive = (v: boolean) => { recorderActive = v; };

/** Set from vaak's status: a message means dictating is blocked (the pill says it); "off" means vaak isn't running. */
let block: string | "off" | null = null;
export const setBlock = (b: string | "off" | null) => { block = b; };

export function startDictation() {
  if (state.phase === "listening") return;
  if (block === "off") return; // nothing is listening to the keyboard
  if (block) { timers.forEach(clearTimeout); timers = []; set({ phase: "warning", message: block }); return; }
  timers.forEach(clearTimeout); timers = [];
  started = performance.now();
  // the microphone opens on demand (lazy_open): a short warming beat before Listening is honest about capture
  set({ phase: "warming", level: 0 });
  timers.push(window.setTimeout(() => {
    set({ phase: "listening" });
    stopLevel = bridge.onLevel((level) => set({ level, heldMs: performance.now() - started }));
  }, 260));
}

export function stopDictation() {
  if (state.phase === "warning") { timers.push(window.setTimeout(() => set({ phase: "ready", message: undefined }), 2200)); return; }
  if (state.phase !== "listening" && state.phase !== "warming") return;
  stopLevel?.(); stopLevel = null;
  timers.forEach(clearTimeout); timers = [];
  if (performance.now() - started < 450) { set({ phase: "ready", level: 0 }); return; } // a tap, not a dictation
  set({ phase: "processing", level: 0 });
  timers.push(window.setTimeout(() => set({ phase: "done" }), 720));
  timers.push(window.setTimeout(() => set({ phase: "ready" }), 720 + 1400));
}

export function showWarning(message: string) {
  timers.forEach(clearTimeout); timers = [];
  set({ phase: "warning", message });
}
export function clearWarning() { set({ phase: "ready" }); }

export function useSim(): SimState {
  return useSyncExternalStore((f) => { subs.add(f); return () => subs.delete(f); }, () => state);
}

/** Right Alt held anywhere in the window starts a pretend dictation (unless a hotkey row is listening). */
export function installHotkey() {
  window.addEventListener("keydown", (e) => {
    if (e.code !== "AltRight" || e.repeat || recorderActive) return;
    e.preventDefault(); startDictation();
  });
  window.addEventListener("keyup", (e) => {
    if (e.code !== "AltRight" || recorderActive) return;
    e.preventDefault(); stopDictation();
  });
  window.addEventListener("blur", () => stopDictation());
}
