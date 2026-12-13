// Shared reactive updater state so both the sidebar badge/cue and the About page stay in sync.
import { useEffect, useState } from "react";
import type { Bridge, ReleaseInfo, UpdateCheckResult, UpdateProgress } from "@/data";

const PRE_KEY = "vaak:update-prerelease";
const AUTO_KEY = "vaak:update-auto-check";

export type UpdaterSnapshot = {
  includePrerelease: boolean;
  autoCheck: boolean;
  checking: boolean;
  result: UpdateCheckResult | null;
  checkError: string | null;
  progress: UpdateProgress | null;
  applying: boolean;
};

function readBool(key: string, fallback: boolean): boolean {
  try {
    const v = localStorage.getItem(key);
    return v === null ? fallback : v === "1";
  } catch {
    return fallback;
  }
}

let state: UpdaterSnapshot = {
  includePrerelease: readBool(PRE_KEY, true),
  autoCheck: readBool(AUTO_KEY, true),
  checking: false,
  result: null,
  checkError: null,
  progress: null,
  applying: false,
};

let didAutoCheck = false;
const subs = new Set<() => void>();

function emit() {
  subs.forEach((fn) => fn());
}

function patch(partial: Partial<UpdaterSnapshot>) {
  state = { ...state, ...partial };
  emit();
}

export function setIncludePrerelease(v: boolean) {
  try { localStorage.setItem(PRE_KEY, v ? "1" : "0"); } catch { /* ignore */ }
  patch({ includePrerelease: v });
}

export function setAutoCheckUpdates(v: boolean) {
  try { localStorage.setItem(AUTO_KEY, v ? "1" : "0"); } catch { /* ignore */ }
  patch({ autoCheck: v });
}

export async function runUpdateCheck(b: Bridge, includePrerelease = state.includePrerelease) {
  if (state.checking) return;
  patch({ checking: true, checkError: null });
  try {
    const res = await b.checkUpdates(includePrerelease);
    patch({ checking: false, result: res, checkError: null });
  } catch (err) {
    patch({
      checking: false,
      checkError: err instanceof Error ? err.message : String(err),
    });
  }
}

export async function runUpdateDownload(b: Bridge, rel: ReleaseInfo) {
  const unsub = b.onUpdateProgress((ev) => {
    patch({ progress: ev });
  });
  patch({
    progress: {
      tag: rel.tag,
      state: "downloading",
      pct: 0,
      doneMb: 0,
      totalMb: rel.zipSizeMb || 38,
      stage: `Downloading ${rel.tag}…`,
    },
  });
  try {
    await b.downloadUpdate(rel);
    patch({
      progress: {
        tag: rel.tag,
        state: "ready",
        pct: 100,
        doneMb: rel.zipSizeMb || 38,
        totalMb: rel.zipSizeMb || 38,
        stage: "Ready to install",
      },
    });
  } catch (err) {
    const msg = err instanceof Error ? err.message : String(err);
    patch({
      progress: {
        tag: rel.tag,
        state: "error",
        pct: state.progress?.pct ?? 0,
        doneMb: state.progress?.doneMb ?? 0,
        totalMb: rel.zipSizeMb || 38,
        stage: "Download failed",
        error: msg,
      },
    });
  } finally {
    unsub();
  }
}

export async function runApplyUpdate(b: Bridge, tag: string) {
  patch({ applying: true });
  try {
    await b.applyUpdate(tag);
  } catch (err) {
    const msg = err instanceof Error ? err.message : String(err);
    patch({
      applying: false,
      progress: {
        tag,
        state: "error",
        pct: 100,
        doneMb: state.progress?.doneMb ?? 0,
        totalMb: state.progress?.totalMb ?? 0,
        stage: "Could not apply update",
        error: msg,
      },
    });
  }
}

export function triggerStartupUpdateCheck(b: Bridge) {
  if (didAutoCheck || !state.autoCheck) return;
  didAutoCheck = true;
  // Delay slightly so Settings opens immediately without competing for startup bandwidth.
  window.setTimeout(() => {
    runUpdateCheck(b, state.includePrerelease).catch(() => {});
  }, 1500);
}

export function useUpdater(): UpdaterSnapshot {
  const [, setTick] = useState(0);
  useEffect(() => {
    const fn = () => setTick((n) => n + 1);
    subs.add(fn);
    return () => { subs.delete(fn); };
  }, []);
  return state;
}
