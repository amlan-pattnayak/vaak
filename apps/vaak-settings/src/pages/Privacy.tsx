// Privacy & cloud: where your words go, said first as one line you can read left to right; then the choices that
// change it. Local only is the default; Groq is used only with your own key and only where you choose it. Anything
// that sends data off this PC is in the cloud colour, here and everywhere else.
import { useState } from "react";
import { ArrowRight, AudioLines, ClipboardX, History as HistoryIcon, KeyRound, ShieldAlert, Undo2 } from "@/components/icons";
import { useBridge, type PrivacySettings } from "@/data";
import { useLoad } from "@/lib/use";
import { Group, PageHeader, Row } from "@/components/rows";
import { PageSkeleton } from "@/components/skeleton";
import { Choice } from "@/components/choice";
import { ProblemLine } from "@/components/hotkey";
import { RadioGroup, RadioGroupItem } from "@/components/ui/radio-group";
import { Input } from "@/components/ui/input";
import { Button } from "@/components/ui/button";
import type { PageId } from "@/components/shell";

export function Privacy({ go }: { go: (p: PageId) => void }) {
  const b = useBridge();
  const [p, setP] = useLoad((x) => x.privacy());
  const [models] = useLoad((x) => x.models());
  const [key, setKey] = useState("");
  const [checking, setChecking] = useState(false);
  if (!p || !models) return <PageSkeleton title="Privacy & cloud" groups={[2, 2, 2]} />;
  const save = (next: PrivacySettings) => { setP(next); b.setPrivacy(next); };
  const speechCloud = p.speech === "groq", cleanCloud = models.cleanup.provider === "groq";
  const cloud = speechCloud || cleanCloud;

  return (
    <>
      <PageHeader title="Privacy & cloud" sub={cloud ? "Some of your dictation goes to Groq, with your key. Everything else stays on this PC." : "Everything stays on this PC. Nothing you say is sent anywhere."} />

      {/* the route your words take, in order; cloud steps in the cloud colour */}
      <Group label="Where your words go">
        <div className="route">
          <span className="route-step">Microphone</span>
          <ArrowRight className="route-arrow" />
          <span className="route-step" data-cloud={speechCloud || undefined}>Speech to text <b>{speechCloud ? "at Groq" : "on this PC"}</b></span>
          <ArrowRight className="route-arrow" />
          <span className="route-step" data-cloud={cleanCloud || undefined} data-off={models.cleanup.provider === "none" || undefined}>
            Clean-up <b>{models.cleanup.provider === "none" ? "off" : cleanCloud ? "at Groq" : "on this PC"}</b>
          </span>
          <ArrowRight className="route-arrow" />
          <span className="route-step">Your app</span>
        </div>
      </Group>

      <Group label="Speech to text">
        <RadioGroup value={p.speech} onValueChange={(v) => save({ ...p, speech: v as PrivacySettings["speech"] })} className="gap-0" aria-label="Where speech to text runs">
          <label className="row radio-row">
            <RadioGroupItem value="local" aria-label="On this PC" />
            <span className="flex min-w-0 flex-1 flex-col gap-0.5">
              <span className="row-title">On this PC</span>
              <span className="row-sub">Your audio never leaves this PC.</span>
            </span>
          </label>
          <label className="row radio-row" data-disabled={!p.groq.keySaved || undefined}>
            <RadioGroupItem value="groq" disabled={!p.groq.keySaved} aria-label="Groq" />
            <span className="flex min-w-0 flex-1 flex-col gap-0.5">
              <span className="row-title"><span className="text-cloud">Groq</span></span>
              <span className="row-sub">Your audio goes to Groq and comes back as text. Quick on any PC, and it frees graphics memory. {!p.groq.keySaved && "Needs your key below."}</span>
            </span>
          </label>
        </RadioGroup>
      </Group>
      <p className="group-note">Clean-up has its own choice, in <button type="button" className="link-btn" onClick={() => go("models")}>Models</button>.</p>

      <Group label="Your Groq key" note="vaak uses it only where you choose Groq. What you use counts against your Groq account.">
        {p.groq.keySaved ? (
          <Row icon={KeyRound} title={<>Key ending <span className="font-mono">{p.groq.keyEnd}</span></>}
            sub="Kept in Windows Credential Manager, never in vaak's settings files."
            control={<Button variant="ghost" size="sm" onClick={() => b.forgetGroqKey()}>Forget the key</Button>} />
        ) : (
          <Row icon={KeyRound} title="Add your key" sub={<>Create one at console.groq.com/keys. vaak tries it once before saving it.</>}
            below={<ProblemLine text={p.groq.checked === "rejected" ? "Groq didn't accept that key. Check it was copied whole." : undefined} />}
            control={
              <form className="flex items-center gap-2" onSubmit={async (e) => { e.preventDefault(); setChecking(true); await b.saveGroqKey(key); setChecking(false); setKey(""); }}>
                <Input type="password" value={key} onChange={(e) => setKey(e.target.value)} placeholder="gsk_…" aria-label="Groq key" className="w-[200px] font-mono" autoComplete="off" />
                <Button type="submit" variant="outline" size="sm" disabled={!key.trim() || checking}>{checking ? "Checking…" : "Save"}</Button>
              </form>
            } />
        )}
      </Group>

      <Group label="History" note="History stays on this PC. It lets you read, replay and copy a dictation.">
        <Row icon={HistoryIcon} title="Keep dictations" sub={p.keepText ? `The last ${p.keepText}. Older ones are deleted as new ones arrive.` : "Off. Nothing you dictate is kept after it's pasted."}
          control={<Choice label="Keep dictations" width={150} value={String(p.keepText)}
            items={[{ value: "0", label: "Off" }, { value: "5", label: "Last 5" }, { value: "10", label: "Last 10" }, { value: "25", label: "Last 25" }, { value: "50", label: "Last 50" }]}
            onChange={(v) => { const t = Number(v); save({ ...p, keepText: t, keepAudio: Math.min(p.keepAudio, t) }); }} />} />
        <Row icon={AudioLines} title="Keep their audio" sub={p.keepText ? "For replaying. Audio is the larger file, so fewer are kept." : "Turn on history to keep audio."}
          disabled={!p.keepText}
          control={<Choice label="Keep their audio" width={150} value={String(p.keepAudio)} disabled={!p.keepText}
            items={[{ value: "0", label: "Off" }, ...[1, 5, 10].filter((n) => n <= Math.max(p.keepText, 1)).map((n) => ({ value: String(n), label: n === 1 ? "The last one" : `Last ${n}` }))]}
            onChange={(v) => save({ ...p, keepAudio: Number(v) })} />} />
      </Group>

      <Group label="Clipboard" note="vaak pastes through the clipboard. These are fixed, not settings.">
        <Row icon={ClipboardX} title="Kept out of clipboard history" sub="Dictations never show up in Win+V and never sync to your other devices." />
        <Row icon={Undo2} title="Your clipboard comes back" sub="After pasting, vaak puts back the text you had copied. A copied image or file is replaced by the dictation." />
        <Row icon={ShieldAlert} title="Windows running as administrator" sub="vaak can't paste into them, so the dictation stays on the clipboard for you to paste." />
      </Group>
    </>
  );
}
