// Dictionary: teach vaak the names, local places, and software terms you use — including recording 1–3 spoken
// pronunciation samples so vaak discovers what Whisper actually mishears and auto-maps them into Corrections,
// plus a live sentence check against your active dictionary.
import { useRef, useState } from "react";
import { ArrowRight, Check, Mic, Play, Search, X } from "lucide-react";
import { useBridge, type DictionarySettings } from "@/data";
import { useLoad } from "@/lib/use";
import { Group, PageHeader } from "@/components/rows";
import { PageSkeleton } from "@/components/skeleton";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";

type SampleResult = { id: number; heard: string; key: string; matched: boolean };
type VerifyResult = { raw: string; corrected: string };

const MAX_SAMPLES = 3;

export function Dictionary() {
  const b = useBridge();
  const [d, setD] = useLoad((x) => x.dictionary());
  const [status] = useLoad((x) => x.status());

  const teachInputRef = useRef<HTMLInputElement>(null);
  const nextSampleId = useRef(1);

  const [teachWord, setTeachWord] = useState("");
  const [recording, setRecording] = useState(false);
  const [samples, setSamples] = useState<SampleResult[]>([]);
  const [sampleError, setSampleError] = useState<string | null>(null);

  const [verifying, setVerifying] = useState(false);
  const [verifyResult, setVerifyResult] = useState<VerifyResult | null>(null);
  const [verifyError, setVerifyError] = useState<string | null>(null);

  const [word, setWord] = useState("");
  const [heard, setHeard] = useState("");
  const [written, setWritten] = useState("");
  const [fixQuery, setFixQuery] = useState("");
  const [showPrompt, setShowPrompt] = useState(false);

  if (!d || !status) return <PageSkeleton title="Dictionary" groups={[1, 1, 4]} />;

  const save = (next: DictionarySettings) => {
    setD(next);
    b.setDictionary(next);
  };
  const has = (w: string) => d.terms.some((t) => t.toLowerCase() === w.trim().toLowerCase());
  const busy = recording || verifying;

  const addWord = () => {
    const w = word.trim();
    if (!w || has(w)) return;
    save({ ...d, terms: [...d.terms, w] });
    setWord("");
  };

  const addFix = () => {
    const h = heard.trim().toLowerCase();
    const w = written.trim();
    if (!h || !w) return;
    save({ ...d, corrections: [{ heard: h, written: w }, ...d.corrections.filter((c) => c.heard !== h)] });
    setHeard("");
    setWritten("");
  };

  const startCalibrateTerm = (term: string) => {
    setTeachWord(term);
    setSamples([]);
    setSampleError(null);
    setVerifyResult(null);
    setVerifyError(null);
    teachInputRef.current?.focus();
    teachInputRef.current?.scrollIntoView({ behavior: "smooth", block: "center" });
  };

  const recordSample = async () => {
    const target = teachWord.trim();
    if (!target || busy || !status.running || samples.length >= MAX_SAMPLES) return;
    setRecording(true);
    setSampleError(null);
    setVerifyResult(null);
    setVerifyError(null);
    try {
      const { heard: rawHeard } = await b.recordPronunciationSample(target);
      const cleanHeard = rawHeard.trim();
      const key = cleanHeard.toLowerCase();
      const matched = key === target.toLowerCase();
      const id = nextSampleId.current++;
      setSamples((prev) => [...prev, { id, heard: cleanHeard, key, matched }]);

      // Always ensure the target word is in Whisper's prime list.
      let nextTerms = d.terms;
      if (!d.terms.some((t) => t.toLowerCase() === target.toLowerCase())) {
        nextTerms = [...d.terms, target];
      }

      // If Whisper misheard it, automatically add a deterministic phonetic_map rule.
      let nextCorrections = d.corrections;
      if (!matched && key) {
        nextCorrections = [
          { heard: key, written: target },
          ...d.corrections.filter((c) => c.heard !== key),
        ];
      }
      save({ terms: nextTerms, corrections: nextCorrections });
    } catch (e) {
      setSampleError(e instanceof Error ? e.message : String(e));
    } finally {
      setRecording(false);
    }
  };

  const removeSample = (sample: SampleResult) => {
    const remaining = samples.filter((s) => s.id !== sample.id);
    setSamples(remaining);
    // Only remove the learned correction if no other recorded sample shares that same heard key.
    if (!sample.matched && !remaining.some((s) => s.key === sample.key)) {
      save({
        ...d,
        corrections: d.corrections.filter(
          (c) => !(c.heard === sample.key && c.written.toLowerCase() === teachWord.trim().toLowerCase()),
        ),
      });
    }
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

  const learnedVariants = new Set(samples.filter((s) => !s.matched && s.key).map((s) => s.key)).size;
  const rulesByTerm = new Map<string, number>();
  for (const c of d.corrections) {
    const k = c.written.toLowerCase();
    rulesByTerm.set(k, (rulesByTerm.get(k) ?? 0) + 1);
  }

  const trimmedFixQuery = fixQuery.trim().toLowerCase();
  const visibleCorrections = trimmedFixQuery
    ? d.corrections.filter(
        (c) => c.heard.toLowerCase().includes(trimmedFixQuery) || c.written.toLowerCase().includes(trimmedFixQuery),
      )
    : d.corrections;

  const targetLower = teachWord.trim().toLowerCase();
  const verifyChanged =
    verifyResult !== null && verifyResult.raw.trim().toLowerCase() !== verifyResult.corrected.trim().toLowerCase();
  const verifyMatchedTarget =
    verifyResult !== null && !!targetLower && verifyResult.corrected.toLowerCase().includes(targetLower);

  return (
    <>
      <PageHeader
        title="Dictionary"
        sub="Teach vaak local place names, your own name, and technical terms. Both lists apply in every mode."
      />

      <Group
        label="Teach a word by voice"
        note="Say the word out loud 2–3 times at your normal pace. vaak auto-stops when you finish, learns how Whisper mishears you, and maps those variants in Tier-0 with zero LLM delay."
      >
        <div className="row-wrap px-3">
          <div className="flex flex-wrap items-center gap-2 py-3">
            <Input
              ref={teachInputRef}
              value={teachWord}
              onChange={(e) => {
                setTeachWord(e.target.value);
                setSamples([]);
                setSampleError(null);
                setVerifyResult(null);
                setVerifyError(null);
              }}
              placeholder="Word or name, e.g. Koramangala, herdr, your name"
              aria-label="Word to teach by voice"
              className="min-w-[220px] flex-1"
            />
            <Button
              size="sm"
              disabled={!teachWord.trim() || busy || !status.running || samples.length >= MAX_SAMPLES}
              onClick={recordSample}
            >
              <Mic className="size-3.5" strokeWidth={2} />
              {recording
                ? "Listening…"
                : samples.length === 0
                  ? "Record sample 1 of 3"
                  : samples.length < MAX_SAMPLES
                    ? `Record sample ${samples.length + 1} of 3`
                    : "3 of 3 recorded"}
            </Button>
            {(samples.length > 0 || d.corrections.length > 0) && (
              <Button
                variant="outline"
                size="sm"
                disabled={busy || !status.running}
                onClick={runVerifySentence}
              >
                <Play className="size-3.5" strokeWidth={2} />
                {verifying ? "Listening…" : "Test in a sentence"}
              </Button>
            )}
            {(samples.length > 0 || verifyResult) && (
              <Button
                variant="ghost"
                size="sm"
                disabled={busy}
                onClick={() => {
                  setTeachWord("");
                  setSamples([]);
                  setSampleError(null);
                  setVerifyResult(null);
                  setVerifyError(null);
                }}
              >
                Done
              </Button>
            )}
          </div>

          {teachWord.trim() && (
            <div className="cal-progress" aria-label={`${samples.length} of ${MAX_SAMPLES} voice samples recorded`}>
              {Array.from({ length: MAX_SAMPLES }, (_, idx) => {
                const done = idx < samples.length;
                const active = recording && idx === samples.length;
                return (
                  <span
                    key={idx}
                    className={`cal-step${done ? " cal-step-done" : active ? " cal-step-live" : ""}`}
                  />
                );
              })}
              <span className="text-[11.5px] text-muted-foreground">
                {samples.length === 0
                  ? "Record 2–3 samples for best accuracy"
                  : samples.length < MAX_SAMPLES
                    ? `${samples.length} of ${MAX_SAMPLES} recorded — another sample catches alternate pronunciations`
                    : "Calibration complete"}
              </span>
            </div>
          )}

          {!status.running && (
            <p className="pb-3 text-xs text-muted-foreground">
              Start vaak to record pronunciation samples. You can still add words and corrections manually below.
            </p>
          )}

          {recording && (
            <div className="cal-box">
              <span className="inline-flex items-center gap-2 text-xs text-foreground">
                <span className="cal-dot-live" aria-hidden />
                Say <strong>“{teachWord.trim()}”</strong> clearly — stops automatically once you finish…
              </span>
            </div>
          )}

          {verifying && (
            <div className="cal-box">
              <span className="inline-flex items-center gap-2 text-xs text-foreground">
                <span className="cal-dot-live" aria-hidden />
                Say a short sentence{teachWord.trim() ? <> using <strong>“{teachWord.trim()}”</strong></> : ""}…
              </span>
            </div>
          )}

          {sampleError && <p className="pb-3 text-xs text-muted-foreground">{sampleError}</p>}
          {verifyError && <p className="pb-3 text-xs text-muted-foreground">{verifyError}</p>}

          {samples.length > 0 && (
            <div className="cal-box">
              <div className="cal-samples">
                {samples.map((s) => (
                  <span key={s.id} className="cal-chip">
                    {s.matched ? (
                      <>
                        <Check className="size-3.5 text-[var(--vaak-level)]" strokeWidth={2.4} />
                        Heard “{s.heard}” — matched
                      </>
                    ) : (
                      <>
                        <span className="cal-dot-ok" aria-hidden />
                        Heard “{s.heard}” → <strong>{teachWord.trim()}</strong>
                      </>
                    )}
                    <button
                      type="button"
                      className="cal-chip-x"
                      aria-label={`Remove sample ${s.heard}`}
                      onClick={() => removeSample(s)}
                    >
                      <X className="size-3" strokeWidth={2.2} />
                    </button>
                  </span>
                ))}
              </div>
              <p className="text-xs text-muted-foreground">
                Added “{teachWord.trim()}” to Words to expect
                {learnedVariants > 0
                  ? ` and learned ${learnedVariants} pronunciation ${learnedVariants === 1 ? "rule" : "rules"} in Corrections below.`
                  : " — Whisper already hears it accurately."}
              </p>
            </div>
          )}

          {verifyResult && (
            <div className="cal-box">
              <div className="mode-example">
                <div>
                  <span className="mode-example-label">Whisper heard</span>
                  <span className="mode-example-said">{verifyResult.raw}</span>
                </div>
                <ArrowRight className="mt-4 size-3.5 text-subtle-foreground" strokeWidth={1.8} />
                <div>
                  <span className="mode-example-label flex items-center gap-1.5">
                    vaak wrote
                    {(verifyChanged || verifyMatchedTarget) && (
                      <Check className="size-3 text-[var(--vaak-level)]" strokeWidth={2.6} />
                    )}
                  </span>
                  <span className="mode-example-out">{verifyResult.corrected}</span>
                </div>
              </div>
            </div>
          )}
        </div>
      </Group>

      <Group
        label="Words to expect"
        note="Short lists work best: the names Whisper spells wrong, not every word you know. Click any word to voice-calibrate it."
      >
        <div className="term-field">
          {d.terms.map((t) => {
            const count = rulesByTerm.get(t.toLowerCase()) ?? 0;
            return (
              <span key={t} className="term">
                <button
                  type="button"
                  className="term-calibrate"
                  title={`Calibrate pronunciation for ${t}`}
                  onClick={() => startCalibrateTerm(t)}
                >
                  <span>{t}</span>
                  {count > 0 && <span className="term-badge">{count}</span>}
                </button>
                <button
                  type="button"
                  className="term-remove"
                  aria-label={`Remove ${t}`}
                  onClick={() => save({ ...d, terms: d.terms.filter((x) => x !== t) })}
                >
                  <X className="size-3" strokeWidth={2.2} />
                </button>
              </span>
            );
          })}
          <form className="term-add" onSubmit={(e) => { e.preventDefault(); addWord(); }}>
            <input
              value={word}
              onChange={(e) => setWord(e.target.value)}
              placeholder={d.terms.length ? "Add a word and press Enter" : "Add a word, like a product or a person's name"}
              aria-label="Add a word"
            />
          </form>
        </div>
      </Group>
      {has(word) && word.trim() && <p className="group-note">“{word.trim()}” is already in the list.</p>}
      <div className="disclose">
        <button type="button" className="text-btn -ml-2 text-muted-foreground" aria-expanded={showPrompt} onClick={() => setShowPrompt(!showPrompt)}>
          {showPrompt ? "Hide" : "Show"} what Whisper is told before each dictation
        </button>
        {showPrompt && <blockquote className="prompt-quote">{b.whisperPrompt(d.terms) || "Nothing: the list is empty."}</blockquote>}
      </div>

      <Group
        label={`Corrections${d.corrections.length ? ` (${d.corrections.length})` : ""}`}
        note="Applied in a single longest-match-first pass after speech to text. Matching ignores capitals and spaces vs hyphens."
      >
        {d.corrections.length > 6 && (
          <div className="px-3 pt-2.5 pb-1">
            <div className="relative">
              <Search className="pointer-events-none absolute left-2.5 top-1/2 size-3.5 -translate-y-1/2 text-subtle-foreground" strokeWidth={1.8} />
              <Input
                value={fixQuery}
                onChange={(e) => setFixQuery(e.target.value)}
                placeholder="Filter corrections…"
                aria-label="Filter corrections"
                className="h-8 pl-8 text-xs"
              />
            </div>
          </div>
        )}
        <div className="fix-row fix-head" aria-hidden><span>When Whisper writes</span><span /><span>vaak writes</span><span /></div>
        <form className="fix-row fix-add" onSubmit={(e) => { e.preventDefault(); addFix(); }}>
          <Input value={heard} onChange={(e) => setHeard(e.target.value)} placeholder="kora mangala" aria-label="When Whisper writes" />
          <ArrowRight className="size-4 text-subtle-foreground" strokeWidth={1.8} />
          <Input value={written} onChange={(e) => setWritten(e.target.value)} placeholder="Koramangala" aria-label="vaak writes" />
          <Button type="submit" variant="outline" size="sm" disabled={!heard.trim() || !written.trim()}>Add</Button>
        </form>
        {visibleCorrections.map((c) => (
          <div key={c.heard} className="fix-row">
            <span className="fix-heard">{c.heard}</span>
            <ArrowRight className="size-4 text-subtle-foreground" strokeWidth={1.8} />
            <span className="fix-written">{c.written}</span>
            <button type="button" className="icon-btn" aria-label={`Remove ${c.heard}`} onClick={() => save({ ...d, corrections: d.corrections.filter((x) => x !== c) })}>
              <X className="size-4" strokeWidth={1.8} />
            </button>
          </div>
        ))}
      </Group>
    </>
  );
}
