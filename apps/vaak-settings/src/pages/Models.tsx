// Models: what turns speech into text, what tidies it, and the graphics memory they use. A model is chosen by its
// row (radio); one that isn't downloaded offers Download in its row instead. Cloud providers are always marked in
// the cloud colour; local servers like Ollama stay in ink because nothing leaves this PC.
import { useRef, useState } from "react";
import { ArrowRight, ChevronDown, Cpu, Download, Gauge, Languages, Scissors, SlidersHorizontal, Sparkles, Timer, WandSparkles, Memory } from "@/components/icons";
import { useBridge, type ModelFile, type ModelSettings, englishOnly } from "@/data";
import { useLoad } from "@/lib/use";
import { Group, PageHeader, Row } from "@/components/rows";
import { PageSkeleton } from "@/components/skeleton";
import { Choice } from "@/components/choice";
import { Collapse } from "@/components/collapse";
import { MemoryMeters, gb } from "@/components/meters-status";
import { RadioGroup, RadioGroupItem } from "@/components/ui/radio-group";
import { Switch } from "@/components/ui/switch";
import { Button } from "@/components/ui/button";
import { cn } from "@/lib/utils";
import type { PageId } from "@/components/shell";

const mb = (n: number) => (n >= 1000 ? `${(n / 1000).toFixed(1)} GB` : `${n} MB`);

export function Models({ go }: { go: (p: PageId) => void }) {
  const b = useBridge();
  const [m, setM] = useLoad((x) => x.models());
  const [status] = useLoad((x) => x.status());
  const [privacy] = useLoad((x) => x.privacy());
  const [advancedOpen, setAdvancedOpen] = useState(false);
  const timers = useRef<number[]>([]);
  if (!m || !status || !privacy) return <PageSkeleton title="Models" groups={[3, 3, 2]} />;

  const save = (next: ModelSettings) => { setM(next); b.setModels(next); };
  const chosen = m.speech.options.find((o) => o.id === m.speech.chosen) ?? m.speech.options[0];
  const enOnly = englishOnly(chosen.id);
  const hw = status.gpu ? "GPU" : "CPU";
  const gpuUsedMb = status.gpu ? status.gpu.parts.reduce((a, p) => a + p.mb, 0) : 0;
  const advancedSummary = m.cleanup.skipUnderWords
    ? `Skip ≤ ${m.cleanup.skipUnderWords} words`
    : "Clean-up all";

  const localProviders = privacy.providers.filter((p) => p.enabled && !p.leavesPc);
  const cloudProviders = privacy.providers.filter((p) => p.enabled && p.leavesPc);
  const activeExt = privacy.providers.find((p) => p.id === m.cleanup.provider);
  const activeIsCloud = activeExt ? activeExt.leavesPc : m.cleanup.provider === "groq";

  // mock-up: a download finishes after a moment (the real one reports progress over the pipe)
  const download = (id: string) => {
    const mark = (state: ModelFile["state"]) => (o: ModelFile) => (o.id === id ? { ...o, state } : o);
    const next = { ...m, speech: { ...m.speech, options: m.speech.options.map(mark("downloading")) } };
    save(next);
    timers.current.push(window.setTimeout(() => save({ ...next, speech: { ...next.speech, options: next.speech.options.map(mark("ready")) } }), 2400));
  };

  return (
    <>
      <PageHeader title="Models" sub="What turns your speech into text, and what tidies the text afterwards. Everything stays on this PC unless you choose a cloud provider." />

      <Group label="Active stack" note="Speech to text, then clean-up. A green dot means ready on this PC; amber means cloud; hollow means off or not yet ready. The last figure is graphics memory.">
        <div className="pipeline-strip" role="list" aria-label="Active model stack">
          <span className="pipeline-step">
            <span className={chosen.state === "ready" ? "status-dot-ok" : "status-dot-off"} aria-hidden />
            <Gauge className="size-3.5 text-muted-foreground" weight="bold" />
            <span className="pipeline-val">{chosen.name}</span>
            <span className="hw-chip">{hw}</span>
          </span>
          <ArrowRight className="size-3.5 text-subtle-foreground" aria-hidden weight="bold" />
          <span className="pipeline-step">
            <span
              className={
                activeIsCloud
                  ? "status-dot-cloud"
                  : m.cleanup.provider === "none"
                    ? "status-dot-off"
                    : m.cleanup.provider === "local"
                      ? (m.cleanup.local.state === "ready" ? "status-dot-ok" : "status-dot-off")
                      : "status-dot-ok"
              }
              aria-hidden
            />
            <Sparkles className="size-3.5 text-muted-foreground" weight="bold" />
            <span className="pipeline-val">
              {m.cleanup.provider === "none"
                ? "AI off"
                : m.cleanup.provider === "local"
                  ? m.cleanup.local.name
                  : activeExt
                    ? (activeExt.leavesPc
                      ? <span className="text-cloud">{activeExt.label}{activeExt.model ? ` · ${activeExt.model}` : ""}</span>
                      : `${activeExt.label}${activeExt.model ? ` · ${activeExt.model}` : ""}`)
                    : <span className="text-cloud">{status.cleanup.providerLabel ?? m.cleanup.provider}{status.cleanup.model ? ` · ${status.cleanup.model}` : ""}</span>}
            </span>
            {m.cleanup.provider !== "none" && (
              <span className="hw-chip">{m.cleanup.applyToDictation ? "All dictation" : "On-demand"}</span>
            )}
          </span>
          {status.gpu && (
            <>
              {/* not a step after clean-up: what the two above share, so a divider rather than an arrow */}
              <span className="pipeline-divider" aria-hidden />
              <span className="pipeline-step">
                <span className={gpuUsedMb <= status.gpu.totalMb ? "status-dot-ok" : "status-dot-off"} aria-hidden />
                <Cpu className="size-3.5 text-muted-foreground" weight="bold" />
                <span className="pipeline-val tabular-nums">{gb(gpuUsedMb)} / {gb(status.gpu.totalMb)} GB</span>
              </span>
            </>
          )}
        </div>
        {(status.gpu || status.memory) && <Row icon={Memory} title="Memory in use" sub={<MemoryMeters gpu={status.gpu} memory={status.memory} />} />}
        <Row icon={Timer} title="Sleep when idle (free graphics memory)"
          sub={m.idleUnloadMin ? `Unloads local models after ${m.idleUnloadMin} minutes of inactivity. Wakes automatically on your next dictation.` : "Local models stay loaded so every dictation starts immediately."}
          control={<Choice label="Sleep when idle" width={160} value={String(m.idleUnloadMin)}
            items={[{ value: "5", label: "After 5 minutes" }, { value: "15", label: "After 15 minutes" }, { value: "60", label: "After an hour" }, { value: "0", label: "Never" }]}
            onChange={(v) => save({ ...m, idleUnloadMin: Number(v) })} />} />
      </Group>

      <Group label="Speech to text" note={status.gpu
        ? `Runs on the graphics card (${status.gpu.name}).`
        : "No NVIDIA graphics card, so speech runs on the processor. The smaller models are much quicker there."}>
        <RadioGroup value={m.speech.chosen} onValueChange={(v) => save({ ...m, speech: { ...m.speech, chosen: v as string, language: englishOnly(v as string) ? "en" : m.speech.language } })}
          className="gap-0" aria-label="Speech model">
          {m.speech.options.map((o) => (
            <label key={o.id} className="row radio-row" data-disabled={o.state !== "ready" || undefined}>
              <RadioGroupItem value={o.id} disabled={o.state !== "ready"} aria-label={o.name} />
              <span className="flex min-w-0 flex-1 flex-col gap-0.5">
                <span className="row-title">
                  {o.name}
                  <span className="hw-chip">{hw}</span>
                  {!status.gpu && o.id.includes("large") && <span className="row-tag">Slow without a graphics card</span>}
                </span>
                <span className="row-sub">{o.note}</span>
              </span>
              <span className="row-value">{mb(o.sizeMb)}</span>
              <ModelState o={o} onDownload={() => download(o.id)} />
            </label>
          ))}
        </RadioGroup>
        <Row icon={Languages} title="Language" sub={enOnly ? `${chosen.name} understands English only.` : "Choosing your language is more accurate than detecting it."}
          control={<Choice label="Language" width={190} value={m.speech.language} disabled={enOnly}
            items={[{ value: "en", label: "English" }, { value: "hi", label: "Hindi" }, { value: "auto", label: "Detect automatically" }]}
            onChange={(v) => save({ ...m, speech: { ...m.speech, language: v } })} />} />
      </Group>

      <Group
        label="AI model (edits & clean-up)"
        note="Powers on-demand actions (selection editing like “make this concise” / “explain this”, Right Alt + Shift Structured prompts, and Shell mode). Everyday dictation stays pure Whisper + Dictionary unless you opt in below."
      >
        <RadioGroup
          value={m.cleanup.provider}
          onValueChange={(v) => save({ ...m, cleanup: { ...m.cleanup, provider: v as string, model: undefined } })}
          className="gap-0"
          aria-label="AI model"
        >
          <label className="row radio-row">
            <RadioGroupItem value="none" aria-label="Off" />
            <span className="flex min-w-0 flex-1 flex-col gap-0.5">
              <span className="row-title">Off</span>
              <span className="row-sub">Pure Whisper + Dictionary only. Filler words are still removed; selection edits are disabled.</span>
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

          {localProviders.map((prov) => (
            <label key={prov.id} className="row radio-row">
              <RadioGroupItem value={prov.id} aria-label={prov.label} />
              <span className="flex min-w-0 flex-1 flex-col gap-0.5">
                <span className="row-title">
                  On this PC · {prov.label}
                  {prov.model && <span className="font-mono text-xs text-muted-foreground"> · {prov.model}</span>}
                </span>
                <span className="row-sub">
                  Runs on this PC at <span className="font-mono">{prov.baseUrl}</span>. Managed by {prov.label}, not vaak's idle timer.
                </span>
              </span>
              <Button type="button" variant="ghost" size="sm" onClick={(e) => { e.preventDefault(); go("privacy"); }}>
                Configure
              </Button>
            </label>
          ))}

          {cloudProviders.map((prov) => (
            <label key={prov.id} className="row radio-row">
              <RadioGroupItem value={prov.id} aria-label={prov.label} />
              <span className="flex min-w-0 flex-1 flex-col gap-0.5">
                <span className="row-title">
                  <span className="text-cloud">{prov.label}</span>
                  {prov.model && <span className="font-mono text-xs text-muted-foreground"> · {prov.model}</span>}
                </span>
                <span className="row-sub">
                  In the cloud, using your key. Frees local graphics memory.
                </span>
              </span>
              <Button type="button" variant="ghost" size="sm" onClick={(e) => { e.preventDefault(); go("privacy"); }}>
                Configure
              </Button>
            </label>
          ))}

          {cloudProviders.length === 0 && (
            <label className="row radio-row" data-disabled="true">
              <RadioGroupItem value="__cloud_unconfigured" disabled aria-label="Cloud" />
              <span className="flex min-w-0 flex-1 flex-col gap-0.5">
                <span className="row-title"><span className="text-cloud">Cloud</span></span>
                <span className="row-sub">Add OpenRouter, Cloudflare AI Gateway, Groq, Ollama Cloud, or another provider in Privacy &amp; cloud first.</span>
              </span>
              <Button type="button" variant="outline" size="sm" onClick={(e) => { e.preventDefault(); go("privacy"); }}>
                Set up
              </Button>
            </label>
          )}
        </RadioGroup>
        {m.cleanup.provider !== "none" && (
          <Row
            icon={WandSparkles}
            title="Also rewrite everyday dictation"
            sub="Off (recommended): normal Prose dictation stays pure Whisper + Dictionary (~450 ms, zero paraphrasing). Selection edits and Right Alt + Shift still use the AI model on demand."
            control={
              <Switch
                checked={m.cleanup.applyToDictation}
                onCheckedChange={(checked) => save({ ...m, cleanup: { ...m.cleanup, applyToDictation: checked } })}
                aria-label="Also rewrite everyday dictation"
              />
            }
          />
        )}
      </Group>

      {m.cleanup.provider !== "none" && (
        <Group label="Advanced tuning">
          <div className={cn("drow", advancedOpen && "drow-open")}>
            <button type="button" className="row mode-head" onClick={() => setAdvancedOpen(!advancedOpen)} aria-expanded={advancedOpen}>
              <SlidersHorizontal className="row-icon" aria-hidden />
              <span className="flex min-w-0 flex-1 flex-col gap-0.5 text-left">
                <span className="row-title">Clean-up tuning</span>
                <span className="row-sub">Short-dictation bypass for clean-up models.</span>
              </span>
              <span className="row-value">{advancedSummary}</span>
              <ChevronDown className="row-chevron" aria-hidden />
            </button>
            <Collapse open={advancedOpen}>
              <div className="border-t border-border">
                <Row icon={Scissors} title="Skip clean-up for short dictations" sub="A few words rarely need tidying, so they skip it, unless you correct yourself mid-sentence."
                  control={<Choice label="Skip clean-up for short dictations" width={190} value={String(m.cleanup.skipUnderWords)}
                    items={[{ value: "0", label: "Never skip" }, { value: "3", label: "3 words or fewer" }, { value: "5", label: "5 words or fewer" }, { value: "8", label: "8 words or fewer" }]}
                    onChange={(v) => save({ ...m, cleanup: { ...m.cleanup, skipUnderWords: Number(v) } })} />} />
              </div>
            </Collapse>
          </div>
        </Group>
      )}
    </>
  );
}

function ModelState({ o, onDownload }: { o: ModelFile; onDownload: () => void }) {
  if (o.state === "ready") return <span className="model-state"><span className="ready-tag"><span className="status-dot-ok" aria-hidden />Ready</span></span>;
  if (o.state === "downloading") return <span className="model-state"><span className="progress progress-sm"><span className="progress-run" /></span>Downloading</span>;
  return <Button variant="outline" size="sm" onClick={(e) => { e.preventDefault(); onDownload(); }}><Download className="size-3.5" weight="bold" />Download</Button>;
}
