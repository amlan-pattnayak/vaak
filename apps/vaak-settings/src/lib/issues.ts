// What's wrong, in one place. Home lists these, the sidebar's status line summarises them, the pill says the blocking
// one when you try to dictate, and Input marks the row it concerns. Each issue says what happened and offers the one
// thing that fixes it, in place — never a trip through setup.
import type { PackReport, PluginInfo, Status } from "@/data";

export type Issue = {
  id: "not-running" | "model-missing" | "downloading" | "speech-stopped" | "mic-missing" | "no-gpu" | "wsl" | "packs";
  /** true: you can't dictate until it's dealt with. false: vaak works, but something needs a look or a decision. */
  blocking: boolean;
  kind: "problem" | "decision";
  title: string;
  sub: string;
  action?: string;
  /** What the pill says if you try to dictate anyway. */
  pill?: string;
  /** Home's one line under the headline while this issue blocks dictation. */
  lead?: string;
};

export const pct = (s: Status["speech"]) => (s.download ? Math.round((s.download.doneMb / s.sizeMb) * 100) : 0);

/** How many of a pack's actions, and ways of saying them, are left out. */
export const leftOut = (p: PluginInfo) => p.actions.reduce((n, a) => n + a.problems.length, 0);

/** Everything in the packs folder that will not run as written: what is left out of each pack, and the files that are not packs. */
export const packMistakes = (r: PackReport) => r.unread.length + r.packs.reduce((n, p) => n + leftOut(p), 0);

/** The voice-action packs are read from disk by Settings, so their mistakes are known whether or not vaak is running. */
function packIssue(r?: PackReport): Issue[] {
  const n = r ? packMistakes(r) : 0;
  if (!r || n === 0) return [];
  const files = [...r.packs.filter((p) => leftOut(p) > 0).map((p) => p.file), ...r.unread.map((f) => f.file)];
  return [{ id: "packs", blocking: false, kind: "problem",
    title: n === 1 ? "A voice-action pack has a mistake" : `Voice-action packs have ${n} mistakes`,
    sub: `In ${files.join(", ")}. Whatever is affected does not run; the other commands still work.`, action: "Show" }];
}

export function issuesOf(s: Status, packs?: PackReport): Issue[] {
  const out: Issue[] = [];
  if (!s.running) {
    out.push({ id: "not-running", blocking: true, kind: "problem", title: "vaak isn't running",
      sub: "Dictation is off. Settings still save here and apply when vaak starts.", action: "Start vaak" });
    return [...out, ...packIssue(packs)]; // everything else is unknown while vaak is off
  }
  const sp = s.speech;
  if (sp.state === "missing")
    out.push({ id: "model-missing", blocking: true, kind: "problem", title: "Download the speech model",
      sub: `${sp.model}, ${sp.sizeMb} MB. vaak needs it to turn speech into text. It runs on this PC; nothing you say is sent anywhere.`,
      action: "Download", pill: "Speech model isn't downloaded yet", lead: "Download the speech model below and you can start." });
  if (sp.state === "downloading")
    out.push({ id: "downloading", blocking: true, kind: "problem", title: "Downloading the speech model",
      sub: `${sp.model}. You can dictate as soon as it finishes.`, action: "Cancel", pill: `Speech model downloading · ${pct(sp)}%`,
      lead: "The speech model is downloading. You can dictate as soon as it finishes; nothing else to do." });
  if (sp.state === "stopped")
    out.push({ id: "speech-stopped", blocking: true, kind: "problem", title: "Speech engine stopped",
      sub: "It closed unexpectedly. Restarting usually fixes it; if it keeps stopping, Diagnostics shows why.",
      action: "Restart", pill: "Speech engine stopped. Restart it in settings.", lead: "The speech engine stopped. Restart it below." });
  if (!s.mic.connected)
    out.push({ id: "mic-missing", blocking: false, kind: "problem", title: "Your microphone isn't connected",
      sub: `vaak is using ${s.mic.usingInstead ?? "another microphone"} until it's back.`, action: "Choose another" });
  if (!s.gpu && sp.state !== "loading")
    out.push({ id: "no-gpu", blocking: false, kind: "decision", title: "No NVIDIA graphics card found",
      sub: "Speech runs on the processor, so it takes longer. A smaller model is quicker, or you can use your own Groq key (your audio goes to Groq).",
      action: "Use a smaller model" });
  if (s.wsl === "not-set-up")
    out.push({ id: "wsl", blocking: false, kind: "decision", title: "Type straight into WSL",
      sub: "Lets vaak see which tmux pane and Neovim mode you're in, and paste there directly. Today it pastes through Windows Terminal.",
      action: "Set up" });
  // after the microphone: it stops some commands, never dictation
  const firstDecision = out.findIndex((i) => i.kind === "decision");
  out.splice(firstDecision === -1 ? out.length : firstDecision, 0, ...packIssue(packs));
  return out;
}

export const blockingOf = (issues: Issue[]) => issues.find((i) => i.blocking);
