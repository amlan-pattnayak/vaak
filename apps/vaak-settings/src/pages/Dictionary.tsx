// Dictionary: teach vaak the names, local places, and software terms you use — including recording 1–3 spoken
// pronunciation samples so vaak discovers what Whisper actually mishears and auto-maps them into Corrections.
import { useState } from "react";
import { ArrowRight, Check, Mic, X } from "lucide-react";
import { useBridge, type DictionarySettings } from "@/data";
import { useLoad } from "@/lib/use";
import { Group, PageHeader } from "@/components/rows";
import { PageSkeleton } from "@/components/skeleton";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";

type SampleResult = { heard: string; matched: boolean };

export function Dictionary() {
  const b = useBridge();
  const [d, setD] = useLoad((x) => x.dictionary());
  const [status] = useLoad((x) => x.status());

  const [teachWord, setTeachWord] = useState("");
  const [recording, setRecording] = useState(false);
  const [samples, setSamples] = useState<SampleResult[]>([]);
  const [sampleError, setSampleError] = useState<string | null>(null);

  const [word, setWord] = useState("");
  const [heard, setHeard] = useState("");
  const [written, setWritten] = useState("");
  const [showPrompt, setShowPrompt] = useState(false);

  if (!d || !status) return <PageSkeleton title="Dictionary" groups={[1, 1, 4]} />;

  const save = (next: DictionarySettings) => { setD(next); b.setDictionary(next); };
  const has = (w: string) => d.terms.some((t) => t.toLowerCase() === w.trim().toLowerCase());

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

  const recordSample = async () => {
    const target = teachWord.trim();
    if (!target || recording || !status.running) return;
    setRecording(true);
    setSampleError(null);
    try {
      const { heard: rawHeard } = await b.recordPronunciationSample(target);
      const cleanHeard = rawHeard.trim();
      const matched = cleanHeard.toLowerCase() === target.toLowerCase();
      setSamples((prev) => [...prev, { heard: cleanHeard, matched }]);

      // Always ensure the target word is in Whisper's prime list.
      let nextTerms = d.terms;
      if (!d.terms.some((t) => t.toLowerCase() === target.toLowerCase())) {
        nextTerms = [...d.terms, target];
      }

      // If Whisper misheard it, automatically add a deterministic phonetic_map rule.
      let nextCorrections = d.corrections;
      if (!matched && cleanHeard) {
        const key = cleanHeard.toLowerCase();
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

  return (
    <>
      <PageHeader
        title="Dictionary"
        sub="Teach vaak local place names, your own name, and technical terms. Both lists apply in every mode."
      />

      <Group
        label="Teach a word by voice"
        note="Say the word out loud 1–3 times. vaak listens with your real speech model, sees what it mishears, and saves both the word and its automatic corrections."
      >
        <div className="row-wrap px-3">
          <div className="flex flex-wrap items-center gap-2 py-3">
            <Input
              value={teachWord}
              onChange={(e) => {
                setTeachWord(e.target.value);
                setSamples([]);
                setSampleError(null);
              }}
              placeholder="Word or name, e.g. Koramangala, herdr, your name"
              aria-label="Word to teach by voice"
              className="min-w-[240px] flex-1"
            />
            <Button
              size="sm"
              disabled={!teachWord.trim() || recording || !status.running || samples.length >= 3}
              onClick={recordSample}
            >
              <Mic className="size-3.5" strokeWidth={2} />
              {recording
                ? "Listening (2.4 s)…"
                : samples.length === 0
                  ? "Record pronunciation"
                  : `Record sample ${samples.length + 1} of 3`}
            </Button>
            {samples.length > 0 && (
              <Button
                variant="ghost"
                size="sm"
                onClick={() => {
                  setTeachWord("");
                  setSamples([]);
                  setSampleError(null);
                }}
              >
                Done
              </Button>
            )}
          </div>

          {!status.running && (
            <p className="pb-3 text-xs text-muted-foreground">
              Start vaak to record pronunciation samples. You can still add words and corrections manually below.
            </p>
          )}

          {recording && (
            <div className="cal-box">
              <span className="inline-flex items-center gap-2 text-xs text-foreground">
                <span className="cal-dot-live" aria-hidden />
                Say <strong>“{teachWord.trim()}”</strong> clearly at your normal speaking speed…
              </span>
            </div>
          )}

          {sampleError && (
            <p className="pb-3 text-xs text-muted-foreground">{sampleError}</p>
          )}

          {samples.length > 0 && (
            <div className="cal-box">
              <div className="cal-samples">
                {samples.map((s, i) => (
                  <span key={i} className="cal-chip">
                    {s.matched ? (
                      <>
                        <Check className="size-3.5 text-[var(--vaak-level)]" strokeWidth={2.4} />
                        Heard “{s.heard}” — matched
                      </>
                    ) : (
                      <>
                        <span className="cal-dot-ok" aria-hidden />
                        Heard “{s.heard}” → auto-fixed to <strong>{teachWord.trim()}</strong>
                      </>
                    )}
                  </span>
                ))}
              </div>
              <p className="text-xs text-muted-foreground">
                Added “{teachWord.trim()}” to Words to expect{samples.some((s) => !s.matched) ? " and saved the misheard variants to Corrections below." : "."}
              </p>
            </div>
          )}
        </div>
      </Group>

      <Group label="Words to expect" note="Short lists work best: the names Whisper spells wrong, not every word you know.">
        <div className="term-field">
          {d.terms.map((t) => (
            <span key={t} className="term">
              {t}
              <button type="button" aria-label={`Remove ${t}`} onClick={() => save({ ...d, terms: d.terms.filter((x) => x !== t) })}>
                <X className="size-3" strokeWidth={2.2} />
              </button>
            </span>
          ))}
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

      <Group label="Corrections" note="Applied after speech to text and before clean-up. Matching ignores capitals.">
        <div className="fix-row fix-head" aria-hidden><span>When Whisper writes</span><span /><span>vaak writes</span><span /></div>
        <form className="fix-row fix-add" onSubmit={(e) => { e.preventDefault(); addFix(); }}>
          <Input value={heard} onChange={(e) => setHeard(e.target.value)} placeholder="kora mangala" aria-label="When Whisper writes" />
          <ArrowRight className="size-4 text-subtle-foreground" strokeWidth={1.8} />
          <Input value={written} onChange={(e) => setWritten(e.target.value)} placeholder="Koramangala" aria-label="vaak writes" />
          <Button type="submit" variant="outline" size="sm" disabled={!heard.trim() || !written.trim()}>Add</Button>
        </form>
        {d.corrections.map((c) => (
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
