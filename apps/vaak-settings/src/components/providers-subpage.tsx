// Dedicated screen-share-safe sub-page for managing AI providers and API keys.
// Accessible from both Models (#/models/providers) and Privacy & cloud (#/privacy/providers).
// Keys are stored write-only in Windows Credential Manager; only a non-secret prefix+suffix
// fingerprint (e.g. sk-or-••••••••b7ea) is ever displayed after saving.
import { useState } from "react";
import { Check, ChevronDown, Cpu, Globe, KeyRound, Plus } from "@/components/icons";
import {
  PROVIDER_PRESETS, useBridge,
  type ProviderInfo, type ProviderPreset,
} from "@/data";
import { useLoad } from "@/lib/use";
import { Group, PageHeader } from "@/components/rows";
import { PageSkeleton } from "@/components/skeleton";
import { Choice } from "@/components/choice";
import { Collapse } from "@/components/collapse";
import { Confirm } from "@/components/confirm";
import { ProblemLine } from "@/components/hotkey";
import { Input } from "@/components/ui/input";
import { Button } from "@/components/ui/button";
import { cn } from "@/lib/utils";

export function ProvidersSubpage({ parentLabel, onBack }: { parentLabel: string; onBack: () => void }) {
  const [p] = useLoad((x) => x.privacy());
  const [openId, setOpenId] = useState<string | null>(null);
  const [adding, setAdding] = useState(false);

  if (!p) return <PageSkeleton title="Providers & API keys" groups={[2]} />;

  return (
    <>
      <PageHeader
        parent={{ label: parentLabel, onClick: onBack }}
        title="Providers & API keys"
        sub="Keys are stored write-only in Windows Credential Manager and kept off the main pages so you can share your screen safely."
      />

      <Group
        label="Connected providers"
        note="After saving, keys are shown only as a masked fingerprint so you can confirm which key is stored. The full key is never displayed again."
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
              <span className="row-sub">OpenRouter, Cloudflare AI Gateway, Ollama, Ollama Cloud, Groq, OpenAI, or any OpenAI-compatible server.</span>
            </span>
          </button>
        )}
      </Group>
    </>
  );
}

function ProviderRow({ prov, open, onToggle }: { prov: ProviderInfo; open: boolean; onToggle: () => void }) {
  const b = useBridge();
  const [replacingKey, setReplacingKey] = useState(false);
  const [newKey, setNewKey] = useState("");
  const [testing, setTesting] = useState(false);
  const [savingKey, setSavingKey] = useState(false);
  const [testOk, setTestOk] = useState<string | null>(null);
  const [err, setErr] = useState<string | undefined>();

  const Icon = prov.leavesPc ? Globe : Cpu;
  const llmCount = prov.supportsLlm ? prov.models.length : 0;
  const sttCount = prov.supportsStt ? prov.sttModels.length : 0;
  const modelCount = llmCount + sttCount;
  const maskedDisplay = prov.keyMasked ?? (prov.keyEnd ? `••••${prov.keyEnd}` : undefined);

  const handleTest = async () => {
    setTesting(true);
    setErr(undefined);
    setTestOk(null);
    try {
      const res = await b.testProvider(prov.id);
      if (res.ok) {
        if (prov.preset === "ollama" && res.models.length === 0) {
          setErr("Ollama is running, but no models are pulled yet. Run `ollama pull` first.");
        } else {
          setTestOk(res.models.length > 1 ? `Connected · ${res.models.length} models available` : "Connected");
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

  const handleReplaceKey = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!newKey.trim()) return;
    setSavingKey(true);
    setErr(undefined);
    setTestOk(null);
    try {
      const res = await b.saveProvider({
        id: prov.id,
        preset: prov.preset,
        label: prov.label,
        enabled: prov.enabled,
        baseUrl: prov.baseUrl,
        model: prov.model,
        models: prov.models,
        sttModels: prov.sttModels,
        accountId: prov.accountId,
        gatewayId: prov.gatewayId,
        apiKey: newKey.trim(),
      });
      if (res.ok) {
        setNewKey("");
        setReplacingKey(false);
        setTestOk("Key verified and updated");
      } else {
        setErr(res.error ?? "Provider rejected that key.");
      }
    } catch (ex) {
      setErr(String(ex));
    } finally {
      setSavingKey(false);
    }
  };

  return (
    <div className={cn("drow", open && "drow-open")}>
      <button type="button" className="row mode-head" onClick={onToggle} aria-expanded={open}>
        <Icon className="row-icon" aria-hidden />
        <span className="flex min-w-0 flex-1 flex-col gap-0.5 text-left">
          <span className="row-title">
            {prov.leavesPc ? <span className="text-cloud">{prov.label}</span> : prov.label}
            <span className="hw-chip">{modelCount} {modelCount === 1 ? "model" : "models"}</span>
          </span>
          <span className="row-sub font-mono text-[12px]">
            {maskedDisplay ?? (prov.leavesPc ? "No key saved" : prov.baseUrl)}
          </span>
        </span>
        <span className="ready-tag shrink-0">
          <span className={prov.leavesPc ? "status-dot-cloud" : "status-dot-ok"} aria-hidden />
          {prov.leavesPc ? "Cloud" : "This PC"}
        </span>
        <ChevronDown className="row-chevron" aria-hidden />
      </button>
      <Collapse open={open}>
        <div className="provider-form-body">
          {(prov.leavesPc || prov.keySaved) && (
            <div className="flex flex-col gap-2">
              <div className="flex items-center justify-between gap-2">
                <div className="flex min-w-0 items-center gap-3 text-xs">
                  <span className="w-24 shrink-0 text-muted-foreground">API key</span>
                  <span className="font-mono text-foreground">{maskedDisplay ?? "Not set"}</span>
                </div>
                <Button
                  type="button"
                  variant="outline"
                  size="sm"
                  onClick={() => { setReplacingKey(!replacingKey); setNewKey(""); setErr(undefined); }}
                >
                  {replacingKey ? "Cancel" : "Replace key"}
                </Button>
              </div>
              {replacingKey && (
                <form className="flex items-center gap-2 pt-1" onSubmit={handleReplaceKey}>
                  <span className="w-24 shrink-0 text-xs text-muted-foreground">New key</span>
                  <Input
                    type="password"
                    value={newKey}
                    onChange={(e) => setNewKey(e.target.value)}
                    placeholder="Paste new API key…"
                    className="h-8 flex-1 font-mono text-xs"
                    autoComplete="off"
                    autoFocus
                  />
                  <Button type="submit" size="sm" disabled={!newKey.trim() || savingKey}>
                    {savingKey ? "Checking…" : "Verify & save"}
                  </Button>
                </form>
              )}
            </div>
          )}

          {prov.baseUrl && (
            <div className="flex items-center gap-3 text-xs text-muted-foreground">
              <span className="w-24 shrink-0">Server</span>
              <span className="min-w-0 truncate font-mono">{prov.baseUrl}</span>
            </div>
          )}
          {prov.gatewayId && (
            <div className="flex items-center gap-3 text-xs text-muted-foreground">
              <span className="w-24 shrink-0">Gateway ID</span>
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
              body="vaak deletes the saved key from Windows Credential Manager and removes its pinned models."
              action="Remove"
              onConfirm={() => b.removeProvider(prov.id)}
              trigger={<Button type="button" variant="ghost" size="sm" />}
            >
              Remove provider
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
  const [model, setModel] = useState(meta.supportsLlm === false ? (meta.defaultSttModel ?? "") : meta.defaultModel);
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
    setModel(m.supportsLlm === false ? (m.defaultSttModel ?? "") : m.defaultModel);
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
    const sttOnly = meta.supportsLlm === false;
    try {
      const res = await b.saveProvider({
        id,
        preset,
        label: label.trim() || meta.label,
        baseUrl: baseUrl.trim(),
        model: sttOnly ? "" : model.trim(),
        models: sttOnly ? [] : (model.trim() ? [model.trim()] : []),
        sttModels: sttOnly
          ? (model.trim() ? [model.trim()] : (meta.defaultSttModel ? [meta.defaultSttModel] : []))
          : (meta.defaultSttModel ? [meta.defaultSttModel] : []),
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
      <div className="provider-form-body-flush">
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
          <div className="flex items-center gap-3">
            <label className="w-28 shrink-0 text-xs text-muted-foreground">Name</label>
            <Input value={label} onChange={(e) => setLabel(e.target.value)} placeholder="e.g. Cerebras, Together" className="h-8 flex-1 text-xs" />
          </div>
        )}

        {(isLocalPreset || isCustom) && (
          <div className="flex items-center gap-3">
            <label className="w-28 shrink-0 text-xs text-muted-foreground">Server address</label>
            <Input value={baseUrl} onChange={(e) => setBaseUrl(e.target.value)} placeholder="https://api.example.com/v1" className="h-8 flex-1 font-mono text-xs" />
          </div>
        )}

        {isCf && (
          <>
            <div className="flex items-center gap-3">
              <label className="w-28 shrink-0 text-xs text-muted-foreground">Account ID</label>
              <Input value={accountId} onChange={(e) => setAccountId(e.target.value)} placeholder="32-character Cloudflare Account ID" className="h-8 flex-1 font-mono text-xs" />
            </div>
            <div className="flex items-center gap-3">
              <label className="w-28 shrink-0 text-xs text-muted-foreground">Gateway ID</label>
              <Input value={gatewayId} onChange={(e) => setGatewayId(e.target.value)} placeholder="e.g. vaak-gateway" className="h-8 flex-1 font-mono text-xs" />
            </div>
          </>
        )}

        {!isLocalPreset && (
          <div className="flex items-center gap-3">
            <label className="w-28 shrink-0 text-xs text-muted-foreground">
              {isCf ? "API token" : meta.requiresKey ? "API key" : "API key (optional)"}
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

        <div className="flex items-center gap-3">
          <label className="w-28 shrink-0 text-xs text-muted-foreground">
            {meta.supportsLlm === false ? "Speech model" : "Starting model"}
          </label>
          <Input
            value={model}
            onChange={(e) => setModel(e.target.value)}
            placeholder={isLocalPreset ? "Leave blank to auto-detect" : (meta.supportsLlm === false ? meta.defaultSttModel : meta.defaultModel) || "model-id"}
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
                <div className="flex items-center gap-3">
                  <label className="w-28 shrink-0 text-xs text-muted-foreground">Gateway URL</label>
                  <Input
                    value={baseUrl}
                    onChange={(e) => setBaseUrl(e.target.value)}
                    placeholder="Optional override (e.g. gateway.ai.cloudflare.com/v1/…/openrouter/v1)"
                    className="h-8 flex-1 font-mono text-xs"
                  />
                </div>
                <div className="flex items-center gap-3">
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
