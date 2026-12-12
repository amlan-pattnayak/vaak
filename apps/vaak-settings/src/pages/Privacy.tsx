// Privacy & cloud: where your words go, said first as one line you can read left to right; then the choices that
// change it. API keys live strictly on a dedicated sub-page (#/privacy/providers) for screen-share safety.
import { ArrowRight, AudioLines, ClipboardX, History as HistoryIcon, Lock, ShieldAlert, Undo2 } from "@/components/icons";
import { useBridge, type PrivacySettings } from "@/data";
import { useLoad } from "@/lib/use";
import { Group, PageHeader, Row } from "@/components/rows";
import { PageSkeleton } from "@/components/skeleton";
import { Choice } from "@/components/choice";
import { ProvidersSubpage } from "@/components/providers-subpage";
import type { PageId } from "@/components/shell";

export function Privacy({ sub, go }: { sub?: string; go: (p: PageId, sub?: string) => void }) {
  const b = useBridge();
  const [p, setP] = useLoad((x) => x.privacy());
  const [models] = useLoad((x) => x.models());

  if (sub === "providers") {
    return <ProvidersSubpage parentLabel="Privacy & cloud" onBack={() => go("privacy")} />;
  }

  if (!p || !models) return <PageSkeleton title="Privacy & cloud" groups={[2, 2, 2]} />;
  const save = (next: PrivacySettings) => { setP(next); b.setPrivacy(next); };

  const activeSpeechProv = p.providers.find((x) => x.id === models.speech.provider);
  const speechCloud = activeSpeechProv ? activeSpeechProv.leavesPc : models.speech.provider !== "local";
  const speechWhere = activeSpeechProv
    ? (activeSpeechProv.leavesPc ? `at ${activeSpeechProv.label}` : `on this PC (${activeSpeechProv.label})`)
    : models.speech.provider !== "local"
      ? `at ${models.speech.provider}`
      : "on this PC";

  const activeCleanProv = p.providers.find((x) => x.id === models.cleanup.provider);
  const cleanOff = models.cleanup.provider === "none";
  const cleanCloud = activeCleanProv ? activeCleanProv.leavesPc : models.cleanup.provider === "groq";
  const cleanWhere = cleanOff
    ? "off"
    : activeCleanProv
      ? (activeCleanProv.leavesPc ? `at ${activeCleanProv.label}` : `on this PC (${activeCleanProv.label})`)
      : models.cleanup.provider === "groq"
        ? "at Groq"
        : "on this PC";

  const cloud = speechCloud || cleanCloud;
  const keyCount = p.providers.filter((x) => x.keySaved).length;

  return (
    <>
      <PageHeader
        title="Privacy & cloud"
        sub={cloud
          ? "Some of your dictation leaves this PC, using your own provider key. Everything else stays on this PC."
          : "Everything stays on this PC. Nothing you say is sent anywhere."}
      />

      {/* the route your words take, in order; cloud steps in the cloud colour */}
      <Group label="Where your words go">
        <div className="route">
          <span className="route-step">Microphone</span>
          <ArrowRight className="route-arrow" />
          <span className="route-step" data-cloud={speechCloud || undefined}>
            Speech to text <b>{speechWhere}</b>
          </span>
          <ArrowRight className="route-arrow" />
          <span className="route-step" data-cloud={cleanCloud || undefined} data-off={cleanOff || undefined}>
            Clean-up <b>{cleanWhere}</b>
          </span>
          <ArrowRight className="route-arrow" />
          <span className="route-step">Your app</span>
        </div>
      </Group>

      <Group
        label="API keys & providers"
        note={<>Choose which speech and clean-up models run in <button type="button" className="link-btn" onClick={() => go("models")}>Models</button>.</>}
      >
        <Row
          icon={Lock}
          title="Manage providers & API keys"
          sub="Stored write-only in Windows Credential Manager. Kept on a separate page for screen-share safety."
          value={p.providers.length > 0 ? `${p.providers.length} ${p.providers.length === 1 ? "provider" : "providers"}${keyCount ? ` · ${keyCount} ${keyCount === 1 ? "key" : "keys"}` : ""}` : "None yet"}
          onOpen={() => go("privacy", "providers")}
        />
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
