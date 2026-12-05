// Models: what turns speech into text, what tidies it, and the graphics memory they use. A model is chosen by its
// row (radio); one that isn't downloaded offers Download in its row instead. Groq is the one cloud choice and is
// always marked in the cloud colour; it needs a key from Privacy & cloud first.
import { useRef } from "react";
import { Cpu, Download, Languages, Scissors, Timer } from "lucide-react";
import { useBridge, type ModelFile, type ModelSettings } from "@/data";
import { useLoad } from "@/lib/use";
import { Group, PageHeader, Row } from "@/components/rows";
import { PageSkeleton } from "@/components/skeleton";
import { Choice } from "@/components/choice";
import { GpuBar, gb } from "@/components/meters-status";
import { RadioGroup, RadioGroupItem } from "@/components/ui/radio-group";
import { Button } from "@/components/ui/button";
import type { PageId } from "@/components/shell";

const mb = (n: number) => (n >= 1000 ? `${(n / 1000).toFixed(1)} GB` : `${n} MB`);

export function Models({ go }: { go: (p: PageId) => void }) {
  const b = useBridge();
  const [m, setM] = useLoad((x) => x.models());
  const [status] = useLoad((x) => x.status());
  const [privacy] = useLoad((x) => x.privacy());
  const timers = useRef<number[]>([]);
  if (!m || !status || !privacy) return <PageSkeleton title="Models" groups={[3, 3, 2]} />;

  const save = (next: ModelSettings) => { setM(next); b.setModels(next); };
  const chosen = m.speech.options.find((o) => o.id === m.speech.chosen)!;
  const englishOnly = chosen.id.endsWith(".en");
  // mock-up: a download finishes after a moment (the real one reports progress over the pipe)
  const download = (id: string) => {
    const mark = (state: ModelFile["state"]) => (o: ModelFile) => (o.id === id ? { ...o, state } : o);
    const next = { ...m, speech: { ...m.speech, options: m.speech.options.map(mark("downloading")) } };
    save(next);
    timers.current.push(window.setTimeout(() => save({ ...next, speech: { ...next.speech, options: next.speech.options.map(mark("ready")) } }), 2400));
  };

  return (
    <>
      <PageHeader title="Models" sub="What turns your speech into text, and what tidies the text afterwards. Both run on this PC unless a choice says Groq." />

      <Group label="Speech to text" note={status.gpu
        ? `Runs on the graphics card (${status.gpu.name}).`
        : "No NVIDIA graphics card, so speech runs on the processor. The smaller models are much quicker there."}>
        <RadioGroup value={m.speech.chosen} onValueChange={(v) => save({ ...m, speech: { ...m.speech, chosen: v as string, language: (v as string).endsWith(".en") ? "en" : m.speech.language } })}
          className="gap-0" aria-label="Speech model">
          {m.speech.options.map((o) => (
            <label key={o.id} className="row radio-row" data-disabled={o.state !== "ready" || undefined}>
              <RadioGroupItem value={o.id} disabled={o.state !== "ready"} aria-label={o.name} />
              <span className="flex min-w-0 flex-1 flex-col gap-0.5">
                <span className="row-title">{o.name}{!status.gpu && o.id === "large-v3-turbo" && <span className="row-tag">Slow without a graphics card</span>}</span>
                <span className="row-sub">{o.note}</span>
              </span>
              <span className="row-value">{mb(o.sizeMb)}</span>
              <ModelState o={o} onDownload={() => download(o.id)} />
            </label>
          ))}
        </RadioGroup>
        <Row icon={Languages} title="Language" sub={englishOnly ? `${chosen.name} understands English only.` : "Choosing your language is more accurate than detecting it."}
          control={<Choice label="Language" width={190} value={m.speech.language} disabled={englishOnly}
            items={[{ value: "en", label: "English" }, { value: "hi", label: "Hindi" }, { value: "auto", label: "Detect automatically" }]}
            onChange={(v) => save({ ...m, speech: { ...m.speech, language: v } })} />} />
      </Group>

      <Group label="Clean-up" note="Clean-up removes filler words, fixes punctuation and follows each mode's instructions. Raw mode never uses it.">
        <RadioGroup value={m.cleanup.provider} onValueChange={(v) => save({ ...m, cleanup: { ...m.cleanup, provider: v as ModelSettings["cleanup"]["provider"] } })}
          className="gap-0" aria-label="Clean-up">
          <label className="row radio-row">
            <RadioGroupItem value="none" aria-label="Off" />
            <span className="flex min-w-0 flex-1 flex-col gap-0.5">
              <span className="row-title">Off</span>
              <span className="row-sub">The quickest. Filler words are still removed and your dictionary still applies.</span>
            </span>
          </label>
          <label className="row radio-row" data-disabled={m.cleanup.local.state !== "ready" || undefined}>
            <RadioGroupItem value="local" disabled={m.cleanup.local.state !== "ready"} aria-label="On this PC" />
            <span className="flex min-w-0 flex-1 flex-col gap-0.5">
              <span className="row-title">On this PC · {m.cleanup.local.name}</span>
              <span className="row-sub">{m.cleanup.local.note}</span>
            </span>
            <span className="row-value">{mb(m.cleanup.local.sizeMb)}</span>
            <ModelState o={m.cleanup.local} onDownload={() => {
              save({ ...m, cleanup: { ...m.cleanup, local: { ...m.cleanup.local, state: "downloading" } } });
              timers.current.push(window.setTimeout(() => save({ ...m, cleanup: { ...m.cleanup, local: { ...m.cleanup.local, state: "ready" } } }), 2400));
            }} />
          </label>
          <label className="row radio-row" data-disabled={!privacy.groq.keySaved || undefined}>
            <RadioGroupItem value="groq" disabled={!privacy.groq.keySaved} aria-label="Groq" />
            <span className="flex min-w-0 flex-1 flex-col gap-0.5">
              <span className="row-title"><span className="text-cloud">Groq</span> · Llama 3.1 8B</span>
              <span className="row-sub">{privacy.groq.keySaved ? "Your text goes to Groq to be tidied, with your key. Quick, and it frees graphics memory." : "Needs your Groq key first. Your text would go to Groq to be tidied."}</span>
            </span>
            {!privacy.groq.keySaved && <Button variant="outline" size="sm" onClick={() => go("privacy")}>Add a key</Button>}
          </label>
        </RadioGroup>
        {m.cleanup.provider !== "none" && (
          <Row icon={Scissors} title="Skip clean-up for short dictations" sub="A few words rarely need tidying, so they skip it, unless you correct yourself mid-sentence."
            control={<Choice label="Skip clean-up for short dictations" width={190} value={String(m.cleanup.skipUnderWords)}
              items={[{ value: "0", label: "Never skip" }, { value: "3", label: "3 words or fewer" }, { value: "5", label: "5 words or fewer" }, { value: "8", label: "8 words or fewer" }]}
              onChange={(v) => save({ ...m, cleanup: { ...m.cleanup, skipUnderWords: Number(v) } })} />} />
        )}
      </Group>

      <Group label={status.gpu ? "Graphics memory" : "Memory"}>
        {status.gpu && (
          <Row icon={Cpu} title={`${gb(status.gpu.parts.reduce((a, p) => a + p.mb, 0))} of ${gb(status.gpu.totalMb)} GB in use`} sub={<GpuBar gpu={status.gpu} />} />
        )}
        <Row icon={Timer} title="Free the memory when you're not dictating"
          sub={m.idleUnloadMin ? "The models load again when you next dictate, so that one takes longer to start." : "The models stay loaded, so every dictation starts at once."}
          control={<Choice label="Free the memory when idle" width={160} value={String(m.idleUnloadMin)}
            items={[{ value: "5", label: "After 5 minutes" }, { value: "15", label: "After 15 minutes" }, { value: "60", label: "After an hour" }, { value: "0", label: "Never" }]}
            onChange={(v) => save({ ...m, idleUnloadMin: Number(v) })} />} />
      </Group>
    </>
  );
}

function ModelState({ o, onDownload }: { o: ModelFile; onDownload: () => void }) {
  if (o.state === "ready") return <span className="model-state">Downloaded</span>;
  if (o.state === "downloading") return <span className="model-state"><span className="progress progress-sm"><span className="progress-run" /></span>Downloading</span>;
  return <Button variant="outline" size="sm" onClick={(e) => { e.preventDefault(); onDownload(); }}><Download className="size-3.5" strokeWidth={2} />Download</Button>;
}
