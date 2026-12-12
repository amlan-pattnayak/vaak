// Models: Option A — fast 1-click switching across all saved AI models (local & cloud), inline Add/Remove model,
// and a dedicated Providers & API keys sub-page so credentials never appear on the main page.
import { useEffect, useState } from "react";
import {
  ArrowRight, ChevronDown, Cpu, Download, Gauge, KeyRound, Languages, Memory, Plus, Scissors,
  SlidersHorizontal, Sparkles, Timer, Trash2, WandSparkles, X,
} from "@/components/icons";
import {
  SPEECH_LANGUAGES, useBridge, type ModelDownloadProgress, type ModelFile, type ModelSettings,
  type ProviderInfo, englishOnly,
} from "@/data";
import { useLoad } from "@/lib/use";
import { Group, PageHeader, Row } from "@/components/rows";
import { PageSkeleton } from "@/components/skeleton";
import { Choice } from "@/components/choice";
import { Collapse } from "@/components/collapse";
import { Confirm } from "@/components/confirm";
import { MemoryMeters, gb } from "@/components/meters-status";
import { ProvidersSubpage } from "@/components/providers-subpage";
import { RadioGroup, RadioGroupItem } from "@/components/ui/radio-group";
import { Switch } from "@/components/ui/switch";
import { Input } from "@/components/ui/input";
import { Button } from "@/components/ui/button";
import { cn } from "@/lib/utils";
import type { PageId } from "@/components/shell";

const mb = (n: number) => (n >= 1000 ? `${(n / 1000).toFixed(1)} GB` : `${n} MB`);

export function Models({ sub, go }: { sub?: string; go: (p: PageId, sub?: string) => void }) {
  const b = useBridge();
  const [m, setM] = useLoad((x) => x.models());
  const [status] = useLoad((x) => x.status());
  const [privacy] = useLoad((x) => x.privacy());
  const [advancedOpen, setAdvancedOpen] = useState(false);
  const [addingModel, setAddingModel] = useState(false);
  const [addingSttModel, setAddingSttModel] = useState(false);
  const [downloads, setDownloads] = useState<Record<string, ModelDownloadProgress>>({});

  useEffect(() => {
    return b.onModelDownload((ev) => {
      setDownloads((prev) => {
        if (ev.state === "ready") {
          const next = { ...prev };
          delete next[ev.id];
          return next;
        }
        return { ...prev, [ev.id]: ev };
      });
    });
  }, [b]);

  if (sub === "providers") {
    return <ProvidersSubpage parentLabel="Models" onBack={() => go("models")} />;
  }

  if (!m || !status || !privacy) return <PageSkeleton title="Models" groups={[3, 3, 2]} />;

  const save = (next: ModelSettings) => { setM(next); b.setModels(next); };
  const chosen = m.speech.options.find((o) => o.id === m.speech.chosen) ?? m.speech.options[0];
  const enOnly = englishOnly(chosen.id);
  const chosenIsOnnx = Boolean(chosen.engine && chosen.engine !== "whisper");
  const hw = chosenIsOnnx ? "CPU" : (status.gpu ? "GPU" : "CPU");
  const gpuUsedMb = status.gpu ? status.gpu.parts.reduce((a, p) => a + p.mb, 0) : 0;
  const advancedSummary = m.cleanup.skipUnderWords
    ? `Skip ≤ ${m.cleanup.skipUnderWords} words`
    : "Clean-up all";

  const enabledProviders = privacy.providers.filter((p) => p.enabled);
  const llmProviders = enabledProviders.filter((p) => p.supportsLlm);
  const sttProviders = enabledProviders.filter((p) => p.supportsStt);

  const activeSpeechExt = sttProviders.find((p) => p.id === m.speech.provider);
  const speechIsExternal = m.speech.provider !== "local" && Boolean(activeSpeechExt);
  const speechIsCloud = speechIsExternal ? Boolean(activeSpeechExt?.leavesPc) : Boolean(status.speech.leavesPc);
  const activeSpeechModelId = m.speech.model || activeSpeechExt?.sttModels[0] || status.speech.model;
  const speechRadioValue = speechIsExternal
    ? `ext::${m.speech.provider}::${activeSpeechModelId}`
    : `local::${m.speech.chosen}`;

  const onSpeechRadioChange = (val: string) => {
    if (val.startsWith("local::")) {
      const file = val.slice("local::".length);
      save({
        ...m,
        speech: {
          ...m.speech,
          provider: "local",
          model: undefined,
          chosen: file,
          language: englishOnly(file) ? "en" : m.speech.language,
        },
      });
    } else if (val.startsWith("ext::")) {
      const rest = val.slice("ext::".length);
      const idx = rest.indexOf("::");
      const providerId = idx >= 0 ? rest.slice(0, idx) : rest;
      const modelId = idx >= 0 ? rest.slice(idx + 2) : undefined;
      save({
        ...m,
        speech: {
          ...m.speech,
          provider: providerId,
          model: modelId,
        },
      });
    }
  };

  const handleRemoveSttModel = async (prov: ProviderInfo, modelId: string) => {
    const remaining = prov.sttModels.filter((x) => x !== modelId);
    await b.saveProvider({
      id: prov.id,
      preset: prov.preset,
      label: prov.label,
      enabled: prov.enabled,
      baseUrl: prov.baseUrl,
      model: prov.model,
      models: prov.models,
      sttModels: remaining,
      accountId: prov.accountId,
      gatewayId: prov.gatewayId,
      skipCheck: true,
    });
    if (m.speech.provider === prov.id && activeSpeechModelId === modelId) {
      if (remaining.length > 0) {
        save({ ...m, speech: { ...m.speech, provider: prov.id, model: remaining[0] } });
      } else {
        save({ ...m, speech: { ...m.speech, provider: "local", model: undefined } });
      }
    }
  };

  const activeExt = llmProviders.find((p) => p.id === m.cleanup.provider);
  const activeModelId = m.cleanup.model || activeExt?.model || status.cleanup.model || "";
  const activeIsCloud = activeExt ? activeExt.leavesPc : Boolean(status.cleanup.leavesPc);

  // Build flat 1-click radio value: "none" | "local" | "<providerId>::<modelId>"
  const radioValue =
    m.cleanup.provider === "none"
      ? "none"
      : m.cleanup.provider === "local"
        ? "local"
        : `${m.cleanup.provider}::${activeModelId}`;

  const onRadioChange = (val: string) => {
    if (val === "none") {
      save({ ...m, cleanup: { ...m.cleanup, provider: "none", model: undefined } });
    } else if (val === "local") {
      save({ ...m, cleanup: { ...m.cleanup, provider: "local", model: undefined } });
    } else {
      const idx = val.indexOf("::");
      const providerId = idx >= 0 ? val.slice(0, idx) : val;
      const modelId = idx >= 0 ? val.slice(idx + 2) : undefined;
      save({ ...m, cleanup: { ...m.cleanup, provider: providerId, model: modelId } });
    }
  };

  const handleRemoveModel = async (prov: ProviderInfo, modelId: string) => {
    const remaining = prov.models.filter((x) => x !== modelId);
    await b.saveProvider({
      id: prov.id,
      preset: prov.preset,
      label: prov.label,
      enabled: prov.enabled,
      baseUrl: prov.baseUrl,
      model: remaining[0] ?? "",
      models: remaining,
      sttModels: prov.sttModels,
      accountId: prov.accountId,
      gatewayId: prov.gatewayId,
      skipCheck: true,
    });
    if (m.cleanup.provider === prov.id && activeModelId === modelId) {
      if (remaining.length > 0) {
        save({ ...m, cleanup: { ...m.cleanup, provider: prov.id, model: remaining[0] } });
      } else {
        save({ ...m, cleanup: { ...m.cleanup, provider: m.cleanup.local.state === "ready" ? "local" : "none", model: undefined } });
      }
    }
  };

  const downloadSpeech = async (id: string) => {
    const opt = m.speech.options.find((o) => o.id === id);
    setDownloads((prev) => ({
      ...prev,
      [id]: { id, state: "downloading", pct: 0, doneMb: 0, totalMb: opt?.sizeMb ?? 0 },
    }));
    try {
      await b.downloadSpeechModel(id);
    } catch (err) {
      setDownloads((prev) => ({
        ...prev,
        [id]: {
          id,
          state: "error",
          pct: 0,
          doneMb: 0,
          totalMb: opt?.sizeMb ?? 0,
          error: err instanceof Error ? err.message : String(err),
        },
      }));
    }
  };

  const deleteSpeech = async (id: string) => {
    const opt = m.speech.options.find((o) => o.id === id);
    try {
      await b.deleteSpeechModel(id);
    } catch (err) {
      setDownloads((prev) => ({
        ...prev,
        [id]: {
          id,
          state: "error",
          pct: 0,
          doneMb: 0,
          totalMb: opt?.sizeMb ?? 0,
          error: err instanceof Error ? err.message : String(err),
        },
      }));
    }
  };

  const downloadCleanup = async () => {
    setDownloads((prev) => ({
      ...prev,
      "qwen3-1.7b": { id: "qwen3-1.7b", state: "downloading", pct: 0, doneMb: 0, totalMb: m.cleanup.local.sizeMb },
    }));
    try {
      await b.downloadCleanupModel();
    } catch (err) {
      setDownloads((prev) => ({
        ...prev,
        "qwen3-1.7b": {
          id: "qwen3-1.7b",
          state: "error",
          pct: 0,
          doneMb: 0,
          totalMb: m.cleanup.local.sizeMb,
          error: err instanceof Error ? err.message : String(err),
        },
      }));
    }
  };

  const deleteCleanup = async () => {
    try {
      await b.deleteCleanupModel();
    } catch (err) {
      setDownloads((prev) => ({
        ...prev,
        "qwen3-1.7b": {
          id: "qwen3-1.7b",
          state: "error",
          pct: 0,
          doneMb: 0,
          totalMb: m.cleanup.local.sizeMb,
          error: err instanceof Error ? err.message : String(err),
        },
      }));
    }
  };

  const savedSttEntries: { prov: ProviderInfo; modelId: string }[] = [];
  for (const prov of sttProviders) {
    for (const modelId of prov.sttModels) {
      savedSttEntries.push({ prov, modelId });
    }
  }

  const savedEntries: { prov: ProviderInfo; modelId: string }[] = [];
  for (const prov of llmProviders) {
    const list = prov.models.length > 0 ? prov.models : (prov.model ? [prov.model] : []);
    for (const modelId of list) {
      savedEntries.push({ prov, modelId });
    }
  }

  return (
    <>
      <PageHeader title="Models" sub="Pick what turns speech into text and which AI model handles edits & clean-up. API keys live on their own sub-page." />

      <Group label="Active stack" note="Speech to text, then clean-up. A green dot means ready on this PC; amber means cloud; hollow means off or not yet ready. The last figure is graphics memory.">
        <div className="pipeline-strip" role="list" aria-label="Active model stack">
          <span className="pipeline-step">
            <span className={speechIsCloud ? "status-dot-cloud" : chosen.state === "ready" || speechIsExternal ? "status-dot-ok" : "status-dot-off"} aria-hidden />
            <Gauge className="size-3.5 text-muted-foreground" weight="bold" />
            <span className="pipeline-val">
              {speechIsExternal
                ? (speechIsCloud
                  ? <span className="text-cloud">{activeSpeechModelId}</span>
                  : activeSpeechModelId)
                : chosen.name}
            </span>
            {speechIsExternal && activeSpeechExt ? (
              <span className={cn("hw-chip", speechIsCloud && "text-cloud")}>{activeSpeechExt.label}</span>
            ) : (
              <span className="hw-chip">{hw}</span>
            )}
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
                  : activeIsCloud
                    ? <span className="text-cloud">{activeModelId || activeExt?.label || m.cleanup.provider}</span>
                    : (activeModelId || activeExt?.label || m.cleanup.provider)}
            </span>
            {activeExt && (
              <span className={cn("hw-chip", activeExt.leavesPc && "text-cloud")}>{activeExt.label}</span>
            )}
            {m.cleanup.provider !== "none" && (
              <span className="hw-chip">{m.cleanup.applyToDictation ? "All dictation" : "On-demand"}</span>
            )}
          </span>
          {status.gpu && (
            <>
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
        ? `Whisper runs on ${status.gpu.name}; Parakeet, IndicConformer, and SenseVoice run on the processor (keeping graphics memory free). Drop custom Whisper/IndicWhisper files into models/, or add a cloud provider below.`
        : "No NVIDIA graphics card detected — local models run on the processor. Parakeet v3, IndicConformer 600M, SenseVoice Small, or cloud STT are quickest here."}>
        <RadioGroup value={speechRadioValue} onValueChange={(v) => onSpeechRadioChange(v as string)}
          className="gap-0" aria-label="Speech model">
          {m.speech.options.map((o) => {
            const isOnnx = Boolean(o.engine && o.engine !== "whisper");
            const dl = downloads[o.id];
            const effectiveState: ModelFile["state"] =
              dl?.state === "downloading" ? "downloading" : o.state;
            const onnxBlocked = isOnnx && m.speech.onnxAvailable === false;
            const canSelect = effectiveState === "ready" && !onnxBlocked;
            const isActiveLocal = !speechIsExternal && m.speech.chosen === o.id;
            const chipLabel = isOnnx ? "CPU · ONNX" : (status.gpu ? "GPU" : "CPU");
            return (
              <div key={o.id} className="row radio-row" data-disabled={!canSelect || undefined}>
                <label className="flex min-w-0 flex-1 cursor-pointer items-center gap-3">
                  <RadioGroupItem value={`local::${o.id}`} disabled={!canSelect} aria-label={o.name} />
                  <span className="flex min-w-0 flex-1 flex-col gap-0.5">
                    <span className="row-title">
                      {o.name}
                      <span className="hw-chip">{chipLabel}</span>
                      {!status.gpu && !isOnnx && o.id.includes("large") && <span className="row-tag">Slow without a graphics card</span>}
                      {onnxBlocked && effectiveState === "ready" && <span className="row-tag">Needs vaak-stt-onnx.exe</span>}
                    </span>
                    <span className="row-sub">
                      {dl?.state === "error" && dl.error ? dl.error : o.note}
                    </span>
                  </span>
                </label>
                <span className="row-value">{mb(o.sizeMb)}</span>
                <ModelState
                  o={{ ...o, state: effectiveState }}
                  progress={dl?.state === "downloading" ? dl : undefined}
                  onDownload={() => downloadSpeech(o.id)}
                />
                {effectiveState === "ready" && (() => {
                  const fallback = isActiveLocal
                    ? m.speech.options.find((x) => x.id !== o.id && x.state === "ready")
                    : undefined;
                  const body = isActiveLocal
                    ? fallback
                      ? `${o.name} is currently active. Deleting it frees ${mb(o.sizeMb)} and switches Speech to text to ${fallback.name}. You can download it again anytime.`
                      : `${o.name} is currently active. Deleting it stops the local speech engine and frees ${mb(o.sizeMb)} on this PC. You can download it or another model again anytime.`
                    : `Removes the downloaded files (${mb(o.sizeMb)}) from your models folder. You can download it again anytime.`;
                  return (
                    <Confirm
                      title={`Delete ${o.name}?`}
                      body={body}
                      action="Delete"
                      onConfirm={() => deleteSpeech(o.id)}
                      trigger={<button type="button" className="icon-btn shrink-0" title={`Delete ${o.name}`} aria-label={`Delete ${o.name}`} />}
                    >
                      <Trash2 className="size-3.5" weight="bold" />
                    </Confirm>
                  );
                })()}
              </div>
            );
          })}

          {savedSttEntries.map(({ prov, modelId }) => {
            const val = `ext::${prov.id}::${modelId}`;
            return (
              <div key={val} className="row radio-row">
                <label className="flex min-w-0 flex-1 cursor-pointer items-center gap-3">
                  <RadioGroupItem value={val} aria-label={`${modelId} on ${prov.label}`} />
                  <span className="flex min-w-0 flex-1 flex-col gap-0.5">
                    <span className="row-title">
                      <span className="font-mono text-[13px]">{modelId}</span>
                      <span className={cn("hw-chip", prov.leavesPc && "text-cloud")}>{prov.label}</span>
                    </span>
                    <span className="row-sub">
                      {prov.leavesPc
                        ? "Audio leaves this PC · frees local graphics memory."
                        : `Runs on this PC via ${prov.label}.`}
                    </span>
                  </span>
                </label>
                <Confirm
                  title={`Remove ${modelId}?`}
                  body={`Removes ${modelId} from your ${prov.label} speech model list. Your ${prov.label} connection and key stay saved.`}
                  action="Remove"
                  onConfirm={() => handleRemoveSttModel(prov, modelId)}
                  trigger={<button type="button" className="icon-btn shrink-0" aria-label={`Remove ${modelId}`} />}
                >
                  <X className="size-3.5" weight="bold" />
                </Confirm>
              </div>
            );
          })}
        </RadioGroup>

        {addingSttModel ? (
          <AddSttModelForm
            providers={sttProviders}
            onCancel={() => setAddingSttModel(false)}
            onAdd={async (prov, modelId) => {
              const nextStt = prov.sttModels.includes(modelId) ? prov.sttModels : [...prov.sttModels, modelId];
              await b.saveProvider({
                id: prov.id,
                preset: prov.preset,
                label: prov.label,
                enabled: prov.enabled,
                baseUrl: prov.baseUrl,
                model: prov.model,
                models: prov.models,
                sttModels: nextStt,
                accountId: prov.accountId,
                gatewayId: prov.gatewayId,
                skipCheck: true,
              });
              save({ ...m, speech: { ...m.speech, provider: prov.id, model: modelId } });
              setAddingSttModel(false);
            }}
          />
        ) : (
          <button
            type="button"
            className="row mode-head"
            onClick={() => sttProviders.length > 0 ? setAddingSttModel(true) : go("models", "providers")}
          >
            <Plus className="row-icon" aria-hidden />
            <span className="flex min-w-0 flex-1 flex-col gap-0.5 text-left">
              <span className="row-title">Add a speech model…</span>
              <span className="row-sub">
                {sttProviders.length > 0
                  ? "Pin a cloud or external speech model (Sarvam AI, ElevenLabs, Groq, OpenAI, Hugging Face, Mistral, Custom)."
                  : "Connect Sarvam AI, ElevenLabs, Groq, OpenAI, or Hugging Face under Providers & API keys first."}
              </span>
            </span>
          </button>
        )}

        <Row
          icon={Languages}
          title="Language"
          sub={
            !speechIsExternal && enOnly
              ? `${chosen.name} understands English only.`
              : !speechIsExternal && chosen.engine === "parakeet"
                ? "NVIDIA Parakeet v3 automatically detects 25 European languages."
                : !speechIsExternal && chosen.engine === "indic-conformer"
                  ? "AI4Bharat IndicConformer supports all 22 official Indian languages (choose one or auto-detect)."
                  : "Choosing your language improves accuracy (Hindi, Gujarati, Odia, Chinese, etc.)."
          }
          control={
            <Choice
              label="Language"
              width={200}
              value={m.speech.language}
              disabled={!speechIsExternal && (enOnly || chosen.engine === "parakeet")}
              items={SPEECH_LANGUAGES}
              onChange={(v) => save({ ...m, speech: { ...m.speech, language: v } })}
            />
          }
        />
      </Group>

      <Group
        label="AI model (edits & clean-up)"
        note="Switch models in one click. Powers selection editing (“make this concise”, “explain this”), Right Alt + Shift Structured prompts, and Shell mode."
      >
        <RadioGroup value={radioValue} onValueChange={(v) => onRadioChange(v as string)} className="gap-0" aria-label="AI model">
          <label className="row radio-row">
            <RadioGroupItem value="none" aria-label="Off" />
            <span className="flex min-w-0 flex-1 flex-col gap-0.5">
              <span className="row-title">Off</span>
              <span className="row-sub">Pure Whisper + Dictionary only. Filler words are still removed; selection edits are disabled.</span>
            </span>
          </label>
          {(() => {
            const cdl = downloads["qwen3-1.7b"];
            const localState: ModelFile["state"] =
              cdl?.state === "downloading" ? "downloading" : m.cleanup.local.state;
            return (
              <div className="row radio-row" data-disabled={localState !== "ready" || undefined}>
                <label className="flex min-w-0 flex-1 cursor-pointer items-center gap-3">
                  <RadioGroupItem value="local" disabled={localState !== "ready"} aria-label="On this PC" />
                  <span className="flex min-w-0 flex-1 flex-col gap-0.5">
                    <span className="row-title">
                      {m.cleanup.local.name}
                      <span className="hw-chip">This PC · built-in</span>
                    </span>
                    <span className="row-sub">
                      {cdl?.state === "error" && cdl.error ? cdl.error : m.cleanup.local.note}
                    </span>
                  </span>
                </label>
                <span className="row-value">{mb(m.cleanup.local.sizeMb)}</span>
                <ModelState
                  o={{ ...m.cleanup.local, state: localState }}
                  progress={cdl?.state === "downloading" ? cdl : undefined}
                  onDownload={downloadCleanup}
                />
                {localState === "ready" && (
                  <Confirm
                    title={`Delete ${m.cleanup.local.name}?`}
                    body={`Removes ${mb(m.cleanup.local.sizeMb)} from your models folder${m.cleanup.provider === "local" ? " and turns local Clean-up off" : ""}. You can download it again anytime.`}
                    action="Delete"
                    onConfirm={deleteCleanup}
                    trigger={<button type="button" className="icon-btn shrink-0" title={`Delete ${m.cleanup.local.name}`} aria-label={`Delete ${m.cleanup.local.name}`} />}
                  >
                    <Trash2 className="size-3.5" weight="bold" />
                  </Confirm>
                )}
              </div>
            );
          })()}

          {savedEntries.map(({ prov, modelId }) => {
            const val = `${prov.id}::${modelId}`;
            return (
              <div key={val} className="row radio-row">
                <label className="flex min-w-0 flex-1 cursor-pointer items-center gap-3">
                  <RadioGroupItem value={val} aria-label={`${modelId} on ${prov.label}`} />
                  <span className="flex min-w-0 flex-1 flex-col gap-0.5">
                    <span className="row-title">
                      <span className="font-mono text-[13px]">{modelId}</span>
                      <span className={cn("hw-chip", prov.leavesPc && "text-cloud")}>{prov.label}</span>
                    </span>
                    <span className="row-sub">
                      {prov.leavesPc
                        ? "Leaves this PC · frees local graphics memory."
                        : `Runs on this PC · managed by ${prov.label}, not vaak's idle timer.`}
                    </span>
                  </span>
                </label>
                <Confirm
                  title={`Remove ${modelId}?`}
                  body={`Removes ${modelId} from your ${prov.label} model list. Your ${prov.label} connection and key stay saved.`}
                  action="Remove"
                  onConfirm={() => handleRemoveModel(prov, modelId)}
                  trigger={<button type="button" className="icon-btn shrink-0" aria-label={`Remove ${modelId}`} />}
                >
                  <X className="size-3.5" weight="bold" />
                </Confirm>
              </div>
            );
          })}
        </RadioGroup>

        {addingModel ? (
          <AddModelForm
            providers={llmProviders}
            onCancel={() => setAddingModel(false)}
            onAdd={async (prov, modelId) => {
              const nextModels = prov.models.includes(modelId) ? prov.models : [...prov.models, modelId];
              await b.saveProvider({
                id: prov.id,
                preset: prov.preset,
                label: prov.label,
                enabled: prov.enabled,
                baseUrl: prov.baseUrl,
                model: prov.model || modelId,
                models: nextModels,
                sttModels: prov.sttModels,
                accountId: prov.accountId,
                gatewayId: prov.gatewayId,
                skipCheck: true,
              });
              save({ ...m, cleanup: { ...m.cleanup, provider: prov.id, model: modelId } });
              setAddingModel(false);
            }}
          />
        ) : (
          <button
            type="button"
            className="row mode-head"
            onClick={() => llmProviders.length > 0 ? setAddingModel(true) : go("models", "providers")}
          >
            <Plus className="row-icon" aria-hidden />
            <span className="flex min-w-0 flex-1 flex-col gap-0.5 text-left">
              <span className="row-title">Add a model…</span>
              <span className="row-sub">
                {llmProviders.length > 0
                  ? "Pin another model from any connected provider for one-click switching."
                  : "Connect OpenRouter, Ollama, Cloudflare AI Gateway, or another provider first."}
              </span>
            </span>
          </button>
        )}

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

      <Group label="Connections">
        <Row
          icon={KeyRound}
          title="Providers & API keys"
          sub={enabledProviders.length > 0
            ? `${enabledProviders.map((p) => p.label).join(" · ")} — keys hidden from this page`
            : "Add OpenRouter, Cloudflare AI Gateway, Ollama, Groq, or another provider"}
          value={enabledProviders.length > 0 ? `${enabledProviders.length} connected` : undefined}
          onOpen={() => go("models", "providers")}
        />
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

function AddModelForm({
  providers,
  onCancel,
  onAdd,
}: {
  providers: ProviderInfo[];
  onCancel: () => void;
  onAdd: (prov: ProviderInfo, modelId: string) => Promise<void>;
}) {
  const [providerId, setProviderId] = useState(providers[0]?.id ?? "");
  const [modelId, setModelId] = useState("");
  const [saving, setSaving] = useState(false);

  const selected = providers.find((p) => p.id === providerId) ?? providers[0];

  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!selected || !modelId.trim()) return;
    setSaving(true);
    try {
      await onAdd(selected, modelId.trim());
    } finally {
      setSaving(false);
    }
  };

  return (
    <form className="drow drow-open" onSubmit={submit}>
      <div className="provider-form-body-flush">
        <div className="flex items-center justify-between gap-2">
          <span className="text-sm font-medium text-foreground">Add a model</span>
        </div>
        <div className="flex items-center gap-3">
          <label className="w-28 shrink-0 text-xs text-muted-foreground">Provider</label>
          <Choice
            label="Provider"
            width={240}
            value={selected?.id ?? ""}
            items={providers.map((p) => ({ value: p.id, label: p.label, detail: p.leavesPc ? "Cloud" : "This PC" }))}
            onChange={(v) => setProviderId(v)}
          />
        </div>
        <div className="flex items-center gap-3">
          <label className="w-28 shrink-0 text-xs text-muted-foreground">Model ID</label>
          <Input
            value={modelId}
            onChange={(e) => setModelId(e.target.value)}
            placeholder={selected?.preset === "ollama" ? "e.g. qwen3:4b or llama3.2:3b" : "e.g. google/gemini-3.8-flash or anthropic/claude-sonnet-4"}
            className="h-8 flex-1 font-mono text-xs"
            autoFocus
          />
        </div>
        <div className="flex items-center justify-end gap-2 pt-1">
          <Button type="button" variant="ghost" size="sm" onClick={onCancel}>Cancel</Button>
          <Button type="submit" size="sm" disabled={!modelId.trim() || saving}>
            {saving ? "Adding…" : "Add & use"}
          </Button>
        </div>
      </div>
    </form>
  );
}

function AddSttModelForm({
  providers,
  onCancel,
  onAdd,
}: {
  providers: ProviderInfo[];
  onCancel: () => void;
  onAdd: (prov: ProviderInfo, modelId: string) => Promise<void>;
}) {
  const [providerId, setProviderId] = useState(providers[0]?.id ?? "");
  const [modelId, setModelId] = useState("");
  const [saving, setSaving] = useState(false);

  const selected = providers.find((p) => p.id === providerId) ?? providers[0];

  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!selected || !modelId.trim()) return;
    setSaving(true);
    try {
      await onAdd(selected, modelId.trim());
    } finally {
      setSaving(false);
    }
  };

  return (
    <form className="drow drow-open" onSubmit={submit}>
      <div className="provider-form-body-flush">
        <div className="flex items-center justify-between gap-2">
          <span className="text-sm font-medium text-foreground">Add a speech model</span>
        </div>
        <div className="flex items-center gap-3">
          <label className="w-28 shrink-0 text-xs text-muted-foreground">Provider</label>
          <Choice
            label="Speech provider"
            width={240}
            value={selected?.id ?? ""}
            items={providers.map((p) => ({ value: p.id, label: p.label, detail: p.leavesPc ? "Cloud" : "This PC" }))}
            onChange={(v) => setProviderId(v)}
          />
        </div>
        <div className="flex items-center gap-3">
          <label className="w-28 shrink-0 text-xs text-muted-foreground">Model ID</label>
          <Input
            value={modelId}
            onChange={(e) => setModelId(e.target.value)}
            placeholder={
              selected?.preset === "sarvam"
                ? "e.g. saaras:v4"
                : selected?.preset === "elevenlabs"
                  ? "e.g. scribe_v2"
                  : "e.g. whisper-large-v3-turbo or gpt-4o-mini-transcribe"
            }
            className="h-8 flex-1 font-mono text-xs"
            autoFocus
          />
        </div>
        <div className="flex items-center justify-end gap-2 pt-1">
          <Button type="button" variant="ghost" size="sm" onClick={onCancel}>Cancel</Button>
          <Button type="submit" size="sm" disabled={!modelId.trim() || saving}>
            {saving ? "Adding…" : "Add & use"}
          </Button>
        </div>
      </div>
    </form>
  );
}

function ModelState({
  o,
  progress,
  onDownload,
}: {
  o: ModelFile;
  progress?: ModelDownloadProgress;
  onDownload: () => void;
}) {
  if (o.state === "ready") {
    return (
      <span className="model-state">
        <span className="ready-tag">
          <span className="status-dot-ok" aria-hidden />
          Ready
        </span>
      </span>
    );
  }
  if (o.state === "downloading") {
    return (
      <span className="model-state">
        <span className="progress progress-sm">
          {progress && progress.pct > 0 ? (
            <span className="progress-fill" style={{ width: `${progress.pct}%` }} />
          ) : (
            <span className="progress-run" />
          )}
        </span>
        <span className="tabular-nums">
          {progress?.stage
            ? progress.stage
            : progress && progress.pct > 0
              ? `${progress.pct}%`
              : "Downloading"}
        </span>
      </span>
    );
  }
  return (
    <Button variant="outline" size="sm" onClick={(e) => { e.preventDefault(); onDownload(); }}>
      <Download className="size-3.5" weight="bold" />
      Download
    </Button>
  );
}
