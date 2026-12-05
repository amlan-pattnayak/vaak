// Shared startup lifecycle tracker so Home, the sidebar StatusLine, and OffBand all show live,
// multi-stage progress when the user starts vaak from the settings app.
import { useEffect, useState } from "react";
import type { Bridge } from "@/data";

export type StartupStage = "idle" | "launching" | "ipc" | "speech" | "done" | "failed";

export interface StartupState {
  stage: StartupStage;
  error?: string;
}

let state: StartupState = { stage: "idle" };
const listeners = new Set<() => void>();

function set(next: StartupState) {
  state = next;
  listeners.forEach((fn) => fn());
}

export function useStartup(): StartupState {
  const [s, setS] = useState<StartupState>(state);
  useEffect(() => {
    const fn = () => setS(state);
    listeners.add(fn);
    return () => { listeners.delete(fn); };
  }, []);
  return s;
}

const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));

/** Starts vaak via the bridge and polls real daemon status across concrete stages until ready. */
export async function launchVaakWithProgress(b: Bridge): Promise<void> {
  if (state.stage === "launching" || state.stage === "ipc" || state.stage === "speech") return;
  set({ stage: "launching" });
  try {
    await b.startVaak();
  } catch (e) {
    set({ stage: "failed", error: e instanceof Error ? e.message : "Could not launch vaak.exe" });
    return;
  }

  // Stage 2: wait for daemon named pipe & mic to come online
  set({ stage: "ipc" });
  const deadline = Date.now() + 20_000;
  let daemonUp = false;
  let enteredSpeech = false;

  while (Date.now() < deadline) {
    await wait(450);
    try {
      const st = await b.status();
      if (st.running) {
        daemonUp = true;
        if (st.speech.state === "ready") {
          break;
        }
        if (!enteredSpeech) {
          enteredSpeech = true;
          set({ stage: "speech" });
        }
      }
    } catch {
      // Pipe still initializing; keep polling until deadline.
    }
  }

  if (!daemonUp) {
    set({ stage: "failed", error: "vaak did not respond within 20 seconds. Check Diagnostics for details." });
    return;
  }

  // Briefly show the green completed state before settling back to normal Ready view.
  set({ stage: "done" });
  await wait(900);
  set({ stage: "idle" });
}
