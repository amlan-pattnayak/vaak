// Privacy & cloud: where your words go, said first as one line you can read left to right; then the choices that
// change it. Local only is the default; cloud providers are used only with your own key and only where you choose
// them. Anything that sends data off this PC is in the cloud colour, here and everywhere else.
import { useState } from "react";
import {
  ArrowRight, AudioLines, Check, ChevronDown, ClipboardX, Cpu, Globe, History as HistoryIcon, KeyRound, Plus,
  ShieldAlert, Undo2,
} from "@/components/icons";
import {
  PROVIDER_PRESETS, useBridge,
  type PrivacySettings, type ProviderInfo, type ProviderPreset,
} from "@/data";
import { useLoad } from "@/lib/use";
import { Group, PageHeader, Row } from "@/components/rows";
import { PageSkeleton } from "@/components/skeleton";
import { Choice } from "@/components/choice";
import { Collapse } from "@/components/collapse";
import { Confirm } from "@/components/confirm";
import { ProblemLine } from "@/components/hotkey";
import { RadioGroup, RadioGroupItem } from "@/components/ui/radio-group";
import { Input } from "@/components/ui/input";
import { Button } from "@/components/ui/button";
import { cn } from "@/lib/utils";
import type { PageId } from "@/components/shell";

export function Privacy({ go }: { go: (p: PageId) => void }) {
  const b = useBridge();
  const [p, setP] = useLoad((x) => x.privacy());
  const [models] = useLoad((x) => x.models());
  const [openId, setOpenId] = useState<string | null>(null);
  const [adding, setAdding] = useState(false);

  if (!p || !models) return <PageSkeleton title="Privacy & cloud" groups={[2, 2, 2]} />;
  const save = (next: PrivacySettings) => { setP(next); b.setPrivacy(next); };

  const activeProvider = p.providers.find((x) => x.id === models.cleanup.provider);
  const speechCloud = p.speech === "groq";
  const cleanOff = models.cleanup.provider === "none";
  const cleanCloud = activeProvider ? activeProvider.leavesPc : models.cleanup.provider === "groq";
  const cleanWhere = cleanOff
    ? "off"
    : activeProvider
      ? (activeProvider.leavesPc ? `at ${activeProvider.label}` : `on this PC (${activeProvider.label})`)
      : models.cleanup.provider === "groq"
        ? "at Groq"
        : "on this PC";
  const cloud = speechCloud || cleanCloud;
  const groqReady = p.groq.keySaved || p.providers.some((x) => x.id === "groq" && x.keySaved);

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
            Speech to text <b>{speechCloud ? "at Groq" : "on this PC"}</b>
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
        label="AI & cloud providers"
        note="Keys are stored in Windows Credential Manager, never in vaak's settings files. Local servers like Ollama on this PC never leave your machine."
      >
        {p.providers.map((prov) => (
          <ProviderRow
            key={prov.id}
            prov={prov}
            open={openId === prov.id}
            onToggle={() => setOpenId(openId === prov.id ? null : prov.id)}
          />
        ))}
        {adding ? (
          <AddProviderForm
            existingIds={p.providers.map((x) => x.id)}
            onCancel={() => setAdding(false)}
            onAdded={(id) => { setAdding(false); setOpenId(id); }}
          />
        ) : (
          <button type="button" className="row mode-head" onClick={() => setAdding(true)}>
            <Plus className="row-icon" aria-hidden />
            <span className="flex min-w-0 flex-1 flex-col gap-0.5 text-left">
              <span className="row-title">Add a provider…</span>
              <span className="row-sub">OpenRouter, Cloudflare AI Gateway, Ollama, Groq, OpenAI, or any OpenAI-compatible server.</span>
            </span>
          </button>
        )}
      </Group>
      <p className="group-note">
        Choose which provider handles edits &amp; clean-up in{" "}
        <button type="button" className="link-btn" onClick={() => go("models")}>Models</button>.
      </p>

      <Group label="Speech to text">
        <RadioGroup value={p.speech} onValueChange={(v) => save({ ...p, speech: v as PrivacySettings["speech"] })} className="gap-0" aria-label="Where speech to text runs">
          <label className="row radio-row">
            <RadioGroupItem value="local" aria-label="On this PC" />
            <span className="flex min-w-0 flex-1 flex-col gap-0.5">
              <span className="row-title">On this PC</span>
              <span className="row-sub">Your audio never leaves this PC.</span>
            </span>
          </label>
          <label className="row radio-row" data-disabled={!groqReady || undefined}>
            <RadioGroupItem value="groq" disabled={!groqReady} aria-label="Groq" />
            <span className="flex min-w-0 flex-1 flex-col gap-0.5">
              <span className="row-title"><span className="text-cloud">Groq</span></span>
              <span className="row-sub">
                Your audio goes to Groq and comes back as text. Quick on any PC, and it frees graphics memory.
                {!groqReady && " Add Groq under AI & cloud providers above first."}
              </span>
            </span>
          </label>
        </RadioGroup>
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

function ProviderRow({ prov, open, onToggle }: { prov: ProviderInfo; open: boolean; onToggle: () => void }) {
  const b = useBridge();
  const [model, setModel] = useState(prov.model);
  const [testing, setTesting] = useState(false);
  const [saving, setSaving] = useState(false);
  const [discovered, setDiscovered] = useState<string[]>([]);
  const [testOk, setTestOk] = useState<string | null>(null);
  const [err, setErr] = useState<string | undefined>();

  const Icon = prov.leavesPc ? Globe : Cpu;
  const subParts = [
    prov.model || "No model chosen",
    prov.keySaved && prov.keyEnd ? `Key …${prov.keyEnd}` : prov.leavesPc ? "No key" : prov.baseUrl,
  ];

  const handleTest = async () => {
    setTesting(true);
    setErr(undefined);
    setTestOk(null);
    try {
      const res = await b.testProvider(prov.id);
      if (res.ok) {
        setDiscovered(res.models);
        if (prov.preset === "ollama" && res.models.length === 0) {
          setErr("Ollama is running, but no models are pulled yet. Run `ollama pull` first.");
        } else {
          setTestOk(res.models.length > 1 ? `Connected · ${res.models.length} models found` : "Connected");
        }
      } else {
        setErr(res.error ?? "Connection failed.");
      }
    } catch (e) {
      setErr(String(e));
    } finally {
      setTesting(false);
    }
  };

  const handleSaveModel = async (nextModel: string) => {
    setModel(nextModel);
    setSaving(true);
    setErr(undefined);
    try {
      await b.saveProvider({
        id: prov.id,
        preset: prov.preset,
        label: prov.label,
        enabled: prov.enabled,
        baseUrl: prov.baseUrl,
        model: nextModel.trim(),
        accountId: prov.accountId,
        gatewayId: prov.gatewayId,
        skipCheck: true,
      });
    } finally {
      setSaving(false);
    }
  };

  return (
    <div className={cn("drow", open && "drow-open")}>
      <button type="button" className="row mode-head" onClick={onToggle} aria-expanded={open}>
        <Icon className="row-icon" aria-hidden />
        <span className="flex min-w-0 flex-1 flex-col gap-0.5 text-left">
          <span className="row-title">
            {prov.leavesPc ? <span className="text-cloud">{prov.label}</span> : prov.label}
          </span>
          <span className="row-sub font-mono text-[12px]">{subParts.join(" · ")}</span>
        </span>
        <span className="ready-tag shrink-0">
          <span className={prov.leavesPc ? "status-dot-cloud" : "status-dot-ok"} aria-hidden />
          {prov.leavesPc ? "Cloud" : "This PC"}
        </span>
        <ChevronDown className="row-chevron" aria-hidden />
      </button>
      <Collapse open={open}>
        <div className="drow-body flex flex-col gap-3 border-t border-border py-3">
          <div className="flex flex-wrap items-center gap-2">
            <label className="text-xs text-muted-foreground w-24 shrink-0">Model ID</label>
            {discovered.length > 1 ? (
              <Choice
                label="Model"
                width={260}
                value={discovered.includes(model) ? model : discovered[0]}
                items={discovered.slice(0, 60).map((m) => ({ value: m, label: m }))}
                onChange={(v) => handleSaveModel(v)}
              />
            ) : (
              <form
                className="flex flex-1 items-center gap-2"
                onSubmit={(e) => { e.preventDefault(); handleSaveModel(model); }}
              >
                <Input
                  value={model}
                  onChange={(e) => setModel(e.target.value)}
                  placeholder="Model ID"
                  className="h-8 flex-1 font-mono text-xs"
                />
                {model.trim() !== prov.model && (
                  <Button type="submit" variant="outline" size="sm" disabled={saving}>
                    {saving ? "Saving…" : "Save"}
                  </Button>
                )}
              </form>
            )}
          </div>
          {prov.baseUrl && (
            <div className="flex items-center gap-2 text-xs text-muted-foreground">
              <span className="w-24 shrink-0">Server</span>
              <span className="min-w-0 truncate font-mono">{prov.baseUrl}</span>
            </div>
          )}
          {prov.gatewayId && (
            <div className="flex items-center gap-2 text-xs text-muted-foreground">
              <span className="w-24 shrink-0">Gateway</span>
              <span className="font-mono">{prov.gatewayId}</span>
            </div>
          )}
          {err && <ProblemLine text={err} />}
          {testOk && (
            <div className="inline-flex items-center gap-1.5 text-xs text-foreground">
              <Check className="size-3.5 text-[var(--vaak-level)]" weight="bold" />
              {testOk}
            </div>
          )}
          <div className="flex items-center justify-between pt-1">
            <Button type="button" variant="outline" size="sm" disabled={testing} onClick={handleTest}>
              {testing ? "Testing…" : "Test connection"}
            </Button>
            <Confirm
              title={`Remove ${prov.label}?`}
              body="vaak deletes the saved key from Windows Credential Manager and turns off clean-up if it was using this provider."
              action="Remove"
              onConfirm={() => b.removeProvider(prov.id)}
              trigger={<Button type="button" variant="ghost" size="sm" />}
            >
              Remove
            </Confirm>
          </div>
        </div>
      </Collapse>
    </div>
  );
}

function AddProviderForm({
  existingIds,
  onCancel,
  onAdded,
}: {
  existingIds: string[];
  onCancel: () => void;
  onAdded: (id: string) => void;
}) {
  const b = useBridge();
  const [preset, setPreset] = useState<ProviderPreset>("openrouter");
  const meta = PROVIDER_PRESETS.find((p) => p.preset === preset) ?? PROVIDER_PRESETS[0];

  const [label, setLabel] = useState(meta.label);
  const [baseUrl, setBaseUrl] = useState(meta.defaultBaseUrl);
  const [model, setModel] = useState(meta.defaultModel);
  const [apiKey, setApiKey] = useState("");
  const [accountId, setAccountId] = useState("");
  const [gatewayId, setGatewayId] = useState("");
  const [gatewayToken, setGatewayToken] = useState("");
  const [showAdvanced, setShowAdvanced] = useState(false);
  const [checking, setChecking] = useState(false);
  const [err, setErr] = useState<string | undefined>();

  const onPresetChange = (next: ProviderPreset) => {
    const m = PROVIDER_PRESETS.find((x) => x.preset === next) ?? PROVIDER_PRESETS[0];
    setPreset(next);
    setLabel(m.label);
    setBaseUrl(m.defaultBaseUrl);
    setModel(m.defaultModel);
    setApiKey("");
    setAccountId("");
    setGatewayId("");
    setGatewayToken("");
    setShowAdvanced(false);
    setErr(undefined);
  };

  const makeUniqueId = (base: string) => {
    const slug = base.toLowerCase().replace(/[^a-z0-9-]+/g, "-").replace(/^-|-$/g, "") || "custom";
    if (!existingIds.includes(slug)) return slug;
    let n = 2;
    while (existingIds.includes(`${slug}-${n}`)) n++;
    return `${slug}-${n}`;
  };

  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    setChecking(true);
    setErr(undefined);
    const id = preset === "custom" ? makeUniqueId(label) : makeUniqueId(meta.defaultId);
    try {
      const res = await b.saveProvider({
        id,
        preset,
        label: label.trim() || meta.label,
        baseUrl: baseUrl.trim(),
        model: model.trim(),
        accountId: accountId.trim() || undefined,
        gatewayId: gatewayId.trim() || undefined,
        apiKey: apiKey.trim() || undefined,
        gatewayToken: gatewayToken.trim() || undefined,
      });
      if (res.ok) {
        onAdded(id);
      } else {
        setErr(res.error ?? "Couldn't verify this provider. Check your details and try again.");
      }
    } catch (ex) {
      setErr(String(ex));
    } finally {
      setChecking(false);
    }
  };

  const isCf = preset === "cloudflare_ai_gateway";
  const isLocalPreset = preset === "ollama" || preset === "lm_studio";
  const isCustom = preset === "custom";

  return (
    <form className="drow drow-open" onSubmit={submit}>
      <div className="drow-body flex flex-col gap-3 py-3">
        <div className="flex items-center justify-between gap-2">
          <span className="inline-flex items-center gap-2 text-sm font-medium text-foreground">
            <KeyRound className="size-4 text-muted-foreground" aria-hidden />
            Add a provider
          </span>
          <Choice
            label="Provider"
            width={230}
            value={preset}
            items={PROVIDER_PRESETS.map((p) => ({ value: p.preset, label: p.label }))}
            onChange={(v) => onPresetChange(v as ProviderPreset)}
          />
        </div>
        <p className="text-xs text-muted-foreground">{meta.keyHint}</p>

        {isCustom && (
          <div className="flex items-center gap-2">
            <label className="w-28 shrink-0 text-xs text-muted-foreground">Name</label>
            <Input value={label} onChange={(e) => setLabel(e.target.value)} placeholder="e.g. Cerebras, Together" className="h-8 flex-1 text-xs" />
          </div>
        )}

        {(isLocalPreset || isCustom) && (
          <div className="flex items-center gap-2">
            <label className="w-28 shrink-0 text-xs text-muted-foreground">Server address</label>
            <Input value={baseUrl} onChange={(e) => setBaseUrl(e.target.value)} placeholder="https://api.example.com/v1" className="h-8 flex-1 font-mono text-xs" />
          </div>
        )}

        {isCf && (
          <>
            <div className="flex items-center gap-2">
              <label className="w-28 shrink-0 text-xs text-muted-foreground">Account ID</label>
              <Input value={accountId} onChange={(e) => setAccountId(e.target.value)} placeholder="32-character Cloudflare Account ID" className="h-8 flex-1 font-mono text-xs" />
            </div>
            <div className="flex items-center gap-2">
              <label className="w-28 shrink-0 text-xs text-muted-foreground">Gateway ID</label>
              <Input value={gatewayId} onChange={(e) => setGatewayId(e.target.value)} placeholder="e.g. vaak-gateway" className="h-8 flex-1 font-mono text-xs" />
            </div>
          </>
        )}

        {!isLocalPreset && (
          <div className="flex items-center gap-2">
            <label className="w-28 shrink-0 text-xs text-muted-foreground">
              {isCf ? "API token" : meta.requiresKey ? "Your key" : "API key (optional)"}
            </label>
            <Input
              type="password"
              value={apiKey}
              onChange={(e) => setApiKey(e.target.value)}
              placeholder={meta.keyPlaceholder}
              className="h-8 flex-1 font-mono text-xs"
              autoComplete="off"
            />
          </div>
        )}

        <div className="flex items-center gap-2">
          <label className="w-28 shrink-0 text-xs text-muted-foreground">Model ID</label>
          <Input
            value={model}
            onChange={(e) => setModel(e.target.value)}
            placeholder={isLocalPreset ? "Leave blank to auto-detect" : meta.defaultModel || "model-id"}
            className="h-8 flex-1 font-mono text-xs"
          />
        </div>

        {isCf && (
          <div>
            <button type="button" className="text-btn text-xs text-muted-foreground" onClick={() => setShowAdvanced(!showAdvanced)}>
              {showAdvanced ? "Hide advanced options" : "Custom Gateway URL or separate upstream key…"}
            </button>
            {showAdvanced && (
              <div className="mt-2 flex flex-col gap-2">
                <div className="flex items-center gap-2">
                  <label className="w-28 shrink-0 text-xs text-muted-foreground">Gateway URL</label>
                  <Input
                    value={baseUrl}
                    onChange={(e) => setBaseUrl(e.target.value)}
                    placeholder="Optional override (e.g. gateway.ai.cloudflare.com/v1/…/openrouter/v1)"
                    className="h-8 flex-1 font-mono text-xs"
                  />
                </div>
                <div className="flex items-center gap-2">
                  <label className="w-28 shrink-0 text-xs text-muted-foreground">Gateway token</label>
                  <Input
                    type="password"
                    value={gatewayToken}
                    onChange={(e) => setGatewayToken(e.target.value)}
                    placeholder="Optional cf-aig-authorization token (for dual-key BYOK)"
                    className="h-8 flex-1 font-mono text-xs"
                    autoComplete="off"
                  />
                </div>
              </div>
            )}
          </div>
        )}

        {err && <ProblemLine text={err} />}

        <div className="flex items-center justify-end gap-2 pt-1">
          <Button type="button" variant="ghost" size="sm" onClick={onCancel}>Cancel</Button>
          <Button type="submit" size="sm" disabled={checking}>
            {checking ? "Checking…" : "Check & save"}
          </Button>
        </div>
      </div>
    </form>
  );
}
