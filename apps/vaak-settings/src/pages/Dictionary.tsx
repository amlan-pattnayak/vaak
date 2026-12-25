// Dictionary: one unified list of your custom words. Each word row holds its Whisper priming entry,
// 1–3 voice calibration samples, and auto-learned or manual mishearings — all in one place.
import { useMemo, useRef, useState } from "react";
import { Confirm } from "@/components/confirm";
import { ArrowRight, Check, ChevronDown, Mic, Play, Plus, Search, X } from "@/components/icons";
import { useBridge, type DictionarySettings } from "@/data";
import { useLoad } from "@/lib/use";
import { Collapse } from "@/components/collapse";
import { Group, PageHeader } from "@/components/rows";
import { PageSkeleton } from "@/components/skeleton";
import { Button } from "@/components/ui/button";
import { PAGE_SIZE, Pager } from "@/components/pager";
import { Input } from "@/components/ui/input";

type WordEntry = {
  /** Canonical spelling shown to the user and written by vaak. */
  word: string;
  key: string;
  inTerms: boolean;
  /** Lowercased Whisper mishearings that map to this word. */
  variants: string[];
};

type VerifyResult = { raw: string; corrected: string };

const MAX_SAMPLES = 3;

export function Dictionary() {
  const b = useBridge();
  const [d, setD] = useLoad((x) => x.dictionary());
  const [status] = useLoad((x) => x.status());
  // The dictionary as it is now, for a save made after a wait: a voice sample can take over a
  // minute, and must be added to what is there when it ends, not to what was there at the start.
  const latest = useRef(d);
  latest.current = d;

  const [newWord, setNewWord] = useState("");
  const [filter, setFilter] = useState("");
  // A–Z in pages; words added while the page is open stay at the top of page 1 until you leave it
  const [page, setPage] = useState(1);
  const [justAdded, setJustAdded] = useState<string[]>([]);
  const [openKey, setOpenKey] = useState<string | null>(null);

  // Per-word voice calibration session state (keyed by word.toLowerCase()).
  const [recordingKey, setRecordingKey] = useState<string | null>(null);
  const [sampleCounts, setSampleCounts] = useState<Record<string, number>>({});
  const [lastHeard, setLastHeard] = useState<Record<string, { heard: string; matched: boolean }>>({});
  const [sampleError, setSampleError] = useState<string | null>(null);

  // Inline manual mishearing input inside the currently open row.
  const [manualHeard, setManualHeard] = useState("");

  // Live sentence test.
  const [verifying, setVerifying] = useState(false);
  const [verifyResult, setVerifyResult] = useState<VerifyResult | null>(null);
  const [verifyError, setVerifyError] = useState<string | null>(null);

  const [showPrompt, setShowPrompt] = useState(false);

  // Merge d.terms + d.corrections into one unified list grouped by canonical word.
  const entries = useMemo<WordEntry[]>(() => {
    if (!d) return [];
    const byKey = new Map<string, WordEntry>();
    for (const term of d.terms) {
      const key = term.toLowerCase();
      if (!byKey.has(key)) {
        byKey.set(key, { word: term, key, inTerms: true, variants: [] });
      }
    }
    for (const c of d.corrections) {
      const key = c.written.toLowerCase();
      const existing = byKey.get(key);
      if (existing) {
        if (!existing.variants.includes(c.heard)) existing.variants.push(c.heard);
      } else {
        byKey.set(key, { word: c.written, key, inTerms: false, variants: [c.heard] });
      }
    }
    return Array.from(byKey.values());
  }, [d]);

  if (!d || !status) return <PageSkeleton title="Dictionary" groups={[1, 4]} />;

  const save = (next: DictionarySettings) => {
    setD(next);
    b.setDictionary(next);
  };

  const busy = recordingKey !== null || verifying;

  const ensureWordExists = (raw: string): { word: string; key: string; next: DictionarySettings } | null => {
    const clean = raw.trim();
    if (!clean) return null;
    const key = clean.toLowerCase();
    const existingTerm = d.terms.find((t) => t.toLowerCase() === key);
    if (existingTerm) {
      return { word: existingTerm, key, next: d };
    }
    const next: DictionarySettings = { ...d, terms: [clean, ...d.terms] };
    save(next);
    return { word: clean, key, next };
  };

  const handleAdd = (andTeach: boolean) => {
    const res = ensureWordExists(newWord);
    if (!res) return;
    setNewWord("");
    setJustAdded((prev) => [res.key, ...prev.filter((k) => k !== res.key)]);
    setPage(1);
    setFilter("");
    setOpenKey(res.key);
    setManualHeard("");
    setSampleError(null);
    if (andTeach && status.running && !busy) {
      void recordSampleFor(res.word, res.key, res.next);
    }
  };

  const recordSampleFor = async (target: string, key: string, baseDict: DictionarySettings = d) => {
    if (busy || !status.running) return;
    const prevCount = sampleCounts[key] ?? 0;
    setOpenKey(key);
    setRecordingKey(key);
    setSampleError(null);
    setVerifyResult(null);
    setVerifyError(null);
    try {
      const { heard: rawHeard } = await b.recordPronunciationSample(target);
      const cleanHeard = rawHeard.trim();
      const heardKey = cleanHeard.toLowerCase();
      const matched = heardKey === key;

      setSampleCounts((prev) => ({ ...prev, [key]: Math.min(MAX_SAMPLES, prevCount + 1) }));
      setLastHeard((prev) => ({ ...prev, [key]: { heard: cleanHeard, matched } }));

      // `baseDict` is what was saved just before the sample began (a word added and taught in
      // one go); anything saved since then is in `latest`, and wins.
      const now = latest.current ?? baseDict;
      let nextTerms = now.terms;
      if (!now.terms.some((t) => t.toLowerCase() === key)) {
        nextTerms = [target, ...now.terms];
      }
      let nextCorrections = now.corrections;
      if (!matched && heardKey) {
        nextCorrections = [
          { heard: heardKey, written: target },
          ...now.corrections.filter((c) => c.heard !== heardKey),
        ];
      }
      save({ terms: nextTerms, corrections: nextCorrections });
    } catch (e) {
      setSampleError(e instanceof Error ? e.message : String(e));
    } finally {
      setRecordingKey(null);
    }
  };

  const addVariant = (entry: WordEntry) => {
    const h = manualHeard.trim().toLowerCase();
    if (!h || h === entry.key) return;
    const nextCorrections = [
      { heard: h, written: entry.word },
      ...d.corrections.filter((c) => c.heard !== h),
    ];
    const nextTerms = entry.inTerms ? d.terms : [entry.word, ...d.terms];
    save({ terms: nextTerms, corrections: nextCorrections });
    setManualHeard("");
  };

  const removeVariant = (heard: string) => {
    save({ ...d, corrections: d.corrections.filter((c) => c.heard !== heard) });
  };

  const removeWord = (entry: WordEntry) => {
    save({
      terms: d.terms.filter((t) => t.toLowerCase() !== entry.key),
      corrections: d.corrections.filter((c) => c.written.toLowerCase() !== entry.key),
    });
    if (openKey === entry.key) setOpenKey(null);
  };

  const runVerifySentence = async () => {
    if (busy || !status.running) return;
    setVerifying(true);
    setVerifyError(null);
    try {
      const res = await b.testDictionarySentence();
      setVerifyResult(res);
    } catch (e) {
      setVerifyError(e instanceof Error ? e.message : String(e));
    } finally {
      setVerifying(false);
    }
  };

  const q = filter.trim().toLowerCase();
  const az = [...entries].sort((a, b) => a.word.localeCompare(b.word, undefined, { sensitivity: "base" }));
  const ordered = [
    ...justAdded.flatMap((k) => az.filter((e) => e.key === k)),
    ...az.filter((e) => !justAdded.includes(e.key)),
  ];
  const visibleEntries = q
    ? ordered.filter(
        (e) => e.key.includes(q) || e.variants.some((v) => v.includes(q)),
      )
    : ordered;
  const pages = Math.max(1, Math.ceil(visibleEntries.length / PAGE_SIZE));
  const at = Math.min(page, pages);
  const pageEntries = visibleEntries.slice((at - 1) * PAGE_SIZE, at * PAGE_SIZE);
  const turnPage = (p: number) => {
    setPage(p);
    requestAnimationFrame(() => document.getElementById("dict-words")?.scrollIntoView({ block: "start", behavior: "smooth" }));
  };

  const verifyChanged =
    verifyResult !== null &&
    verifyResult.raw.trim().toLowerCase() !== verifyResult.corrected.trim().toLowerCase();

  return (
    <>
      <PageHeader
        title="Dictionary"
        sub="Add names, local places, and technical terms. Teach how you pronounce them so vaak gets them right in every mode."
      />

      <Group
        label="Add a word"
        note="Add a word and optionally record 1–3 voice samples. vaak learns how Whisper hears you and fixes it automatically."
      >
        <div className="row-wrap px-3">
          <form
            className="flex flex-wrap items-center gap-2 py-3"
            onSubmit={(e) => {
              e.preventDefault();
              handleAdd(false);
            }}
          >
            <Input
              value={newWord}
              onChange={(e) => setNewWord(e.target.value)}
              placeholder="Word or name, e.g. Koramangala, herdr, your name"
              aria-label="Add a word to dictionary"
              className="min-w-[220px] flex-1"
            />
            <Button type="submit" variant="outline" size="sm" disabled={!newWord.trim() || busy}>
              <Plus className="size-3.5" weight="bold" />
              Add
            </Button>
            <Button
              type="button"
              size="sm"
              disabled={!newWord.trim() || busy || !status.running}
              onClick={() => handleAdd(true)}
            >
              <Mic className="size-3.5" weight="bold" />
              Add &amp; teach
            </Button>
            {entries.length > 0 && (
              <Button
                type="button"
                variant="ghost"
                size="sm"
                disabled={busy || !status.running}
                onClick={runVerifySentence}
              >
                <Play className="size-3.5" weight="bold" />
                {verifying ? "Listening…" : "Test sentence"}
              </Button>
            )}
          </form>

          {!status.running && (
            <p className="pb-3 text-xs text-muted-foreground">
              Start vaak to teach pronunciations by voice or test a sentence. You can still add words and mishearings below.
            </p>
          )}

          {verifying && (
            <div className="cal-box">
              <span className="inline-flex items-center gap-2 text-xs text-foreground">
                <span className="cal-dot-live" aria-hidden />
                Say a short sentence using any word from your dictionary — stops automatically when you finish…
              </span>
            </div>
          )}

          {verifyError && <p className="pb-3 text-xs text-muted-foreground">{verifyError}</p>}

          {verifyResult && (
            <div className="cal-box">
              <div className="mode-example">
                <div>
                  <span className="mode-example-label">Whisper heard</span>
                  <span className="mode-example-said">{verifyResult.raw}</span>
                </div>
                <ArrowRight className="mt-4 size-3.5 text-subtle-foreground" weight="bold" />
                <div>
                  <span className="mode-example-label-row">
                    <span>vaak wrote</span>
                    <Check
                      className={`size-3.5 ${verifyChanged ? "text-[var(--vaak-level)]" : "text-subtle-foreground"}`} weight="bold" />
                  </span>
                  <span className="mode-example-out">{verifyResult.corrected}</span>
                </div>
              </div>
            </div>
          )}
        </div>
      </Group>

      <Group
        label={`Your words${entries.length ? ` (${entries.length})` : ""}`}
        note="Click any word to record voice samples or manage the mishearings vaak automatically fixes."
      >
        {entries.length > 6 && (
          <div id="dict-words" className="scroll-mt-4 px-3 py-2.5">
            <div className="relative">
              <Search
                className="pointer-events-none absolute left-2.5 top-1/2 size-3.5 -translate-y-1/2 text-subtle-foreground" weight="bold" />
              <Input
                value={filter}
                onChange={(e) => { setFilter(e.target.value); setPage(1); }}
                placeholder="Filter words or mishearings…"
                aria-label="Filter dictionary"
                className="h-8 pl-8 text-xs"
              />
            </div>
          </div>
        )}

        {visibleEntries.length === 0 ? (
          <div className="px-3 py-4 text-xs text-muted-foreground">
            {entries.length === 0
              ? "No custom words yet. Add a word above to get started."
              : "No words match that filter."}
          </div>
        ) : (
          <div className="rows-flush">
            {pageEntries.map((entry) => {
              const isOpen = openKey === entry.key;
              const isRecording = recordingKey === entry.key;
              const count = sampleCounts[entry.key] ?? 0;
              const heardInfo = lastHeard[entry.key];

              return (
                <div key={entry.key} className={`drow ${isOpen ? "drow-open" : ""}`}>
                  <div className="dict-row-head">
                    <button
                      type="button"
                      className="dict-row-trigger"
                      aria-expanded={isOpen}
                      onClick={() => {
                        setOpenKey(isOpen ? null : entry.key);
                        setManualHeard("");
                        setSampleError(null);
                      }}
                    >
                      <div className="min-w-0 flex-1 text-left">
                        <div className="flex items-center gap-2">
                          <span className="text-[13.5px] font-medium text-foreground truncate">{entry.word}</span>
                          {entry.variants.length > 0 && (
                            <span className="term-badge">
                              {entry.variants.length} {entry.variants.length === 1 ? "fix" : "fixes"}
                            </span>
                          )}
                        </div>
                        <p className="mt-0.5 truncate text-xs text-muted-foreground">
                          {entry.variants.length > 0
                            ? `Fixes: ${entry.variants.join(", ")}`
                            : "Primed in Whisper — click Teach if it still gets misheard"}
                        </p>
                      </div>
                    </button>

                    <div className="flex shrink-0 items-center gap-1.5">
                      <Button
                        type="button"
                        variant="ghost"
                        size="sm"
                        className="h-7 px-2 text-xs"
                        disabled={busy || !status.running}
                        onClick={() => void recordSampleFor(entry.word, entry.key)}
                      >
                        <Mic className="size-3.5" weight="bold" />
                        {isRecording ? "Listening…" : "Teach"}
                      </Button>
                      <Confirm
                        trigger={<button type="button" className="icon-btn" disabled={busy} aria-label={`Remove ${entry.word}`} />}
                        action="Remove" title={`Remove “${entry.word}”?`}
                        body="vaak stops priming speech to text with it, and its fixes are deleted. This can't be undone."
                        onConfirm={() => removeWord(entry)}
                      >
                        <X className="size-3.5" weight="bold" />
                      </Confirm>
                      <button
                        type="button"
                        className="icon-btn"
                        aria-label={isOpen ? `Collapse ${entry.word}` : `Expand ${entry.word}`}
                        aria-expanded={isOpen}
                        onClick={() => {
                          setOpenKey(isOpen ? null : entry.key);
                          setManualHeard("");
                          setSampleError(null);
                        }}
                      >
                        <ChevronDown className="row-chevron" />
                      </button>
                    </div>
                  </div>

                  <Collapse open={isOpen}>
                    <div className="dict-row-body">
                      {/* Voice calibration strip */}
                      <div className="flex flex-wrap items-center justify-between gap-2 pb-2.5">
                        <div className="flex items-center gap-2">
                          <div className="flex items-center gap-1" aria-label={`${count} of ${MAX_SAMPLES} voice samples`}>
                            {Array.from({ length: MAX_SAMPLES }, (_, idx) => {
                              const done = idx < count;
                              const active = isRecording && idx === count;
                              return (
                                <span
                                  key={idx}
                                  className={`cal-step${done ? " cal-step-done" : active ? " cal-step-live" : ""}`}
                                />
                              );
                            })}
                          </div>
                          <span className="text-xs text-muted-foreground">
                            {isRecording ? (
                              <span className="inline-flex items-center gap-1.5 text-foreground">
                                <span className="cal-dot-live" aria-hidden />
                                Say <strong>“{entry.word}”</strong> clearly…
                              </span>
                            ) : heardInfo ? (
                              heardInfo.matched ? (
                                <span className="inline-flex items-center gap-1.5 text-foreground">
                                  <Check className="size-3.5 text-[var(--vaak-level)]" weight="bold" />
                                  Whisper heard “{heardInfo.heard}” accurately
                                </span>
                              ) : (
                                <>
                                  Last sample heard “{heardInfo.heard}” → auto-fixed to <strong>{entry.word}</strong>
                                </>
                              )
                            ) : (
                              "Record 1–3 voice samples to catch how Whisper mishears this word"
                            )}
                          </span>
                        </div>

                        <Button
                          type="button"
                          variant="outline"
                          size="sm"
                          className="h-7 text-xs"
                          disabled={busy || !status.running}
                          onClick={() => void recordSampleFor(entry.word, entry.key)}
                        >
                          <Mic className="size-3" weight="bold" />
                          {isRecording
                            ? "Listening…"
                            : count === 0
                              ? "Record sample 1 of 3"
                              : count < MAX_SAMPLES
                                ? `Record sample ${count + 1} of 3`
                                : "Record another sample"}
                        </Button>
                      </div>

                      {sampleError && isOpen && (
                        <p className="pb-2 text-xs text-muted-foreground">{sampleError}</p>
                      )}

                      {/* Mishearings list + inline manual add */}
                      <div className="dict-variants">
                        {entry.variants.map((v) => (
                          <span key={v} className="cal-chip">
                            <span className="cal-dot-ok" aria-hidden />
                            <span>{v}</span>
                            <button
                              type="button"
                              className="cal-chip-x"
                              aria-label={`Remove mishearing ${v}`}
                              disabled={busy}
                              onClick={() => removeVariant(v)}
                            >
                              <X className="size-3" weight="bold" />
                            </button>
                          </span>
                        ))}
                        <form
                          className="dict-variant-add"
                          onSubmit={(e) => {
                            e.preventDefault();
                            addVariant(entry);
                          }}
                        >
                          <input
                            disabled={busy}
                            value={manualHeard}
                            onChange={(e) => setManualHeard(e.target.value)}
                            placeholder="+ Add mishearing and press Enter"
                            aria-label={`Add mishearing for ${entry.word}`}
                          />
                        </form>
                      </div>
                    </div>
                  </Collapse>
                </div>
              );
            })}
          </div>
        )}
        <Pager total={visibleEntries.length} page={at} onPage={turnPage} label="Pages of your words" />
      </Group>

      <div className="disclose">
        <button
          type="button"
          className="text-btn -ml-2 text-muted-foreground"
          aria-expanded={showPrompt}
          onClick={() => setShowPrompt(!showPrompt)}
        >
          {showPrompt ? "Hide" : "Show"} what Whisper is told before each dictation
        </button>
        {showPrompt && (
          <blockquote className="prompt-quote">
            {b.whisperPrompt(d.terms) || "Nothing: the list is empty."}
          </blockquote>
        )}
      </div>
    </>
  );
}
