// Dictionary: two short lists that apply in every mode. Words vaak should expect go to Whisper as one sentence before
// each dictation (shown on request, exactly as sent); corrections fix what Whisper still gets wrong, as
// "heard → written", before clean-up. Both edit in place: type and press Enter.
import { useState } from "react";
import { ArrowRight, X } from "lucide-react";
import { useBridge, type DictionarySettings } from "@/data";
import { useLoad } from "@/lib/use";
import { Group, PageHeader } from "@/components/rows";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";

export function Dictionary() {
  const b = useBridge();
  const [d, setD] = useLoad((x) => x.dictionary());
  const [word, setWord] = useState("");
  const [heard, setHeard] = useState(""), [written, setWritten] = useState("");
  const [showPrompt, setShowPrompt] = useState(false);
  if (!d) return null;
  const save = (next: DictionarySettings) => { setD(next); b.setDictionary(next); };
  const has = (w: string) => d.terms.some((t) => t.toLowerCase() === w.trim().toLowerCase());
  const addWord = () => { const w = word.trim(); if (!w || has(w)) return; save({ ...d, terms: [...d.terms, w] }); setWord(""); };
  const addFix = () => {
    const h = heard.trim().toLowerCase(), w = written.trim();
    if (!h || !w) return;
    save({ ...d, corrections: [{ heard: h, written: w }, ...d.corrections.filter((c) => c.heard !== h)] }); setHeard(""); setWritten("");
  };

  return (
    <>
      <PageHeader title="Dictionary" sub="Teach vaak the names and terms you use. Both lists apply in every mode." />

      <Group label="Words to expect" note="Short lists work best: the names Whisper spells wrong, not every word you know.">
        <div className="term-field">
          {d.terms.map((t) => (
            <span key={t} className="term">
              {t}
              <button type="button" aria-label={`Remove ${t}`} onClick={() => save({ ...d, terms: d.terms.filter((x) => x !== t) })}><X className="size-3" strokeWidth={2.2} /></button>
            </span>
          ))}
          <form className="term-add" onSubmit={(e) => { e.preventDefault(); addWord(); }}>
            <input value={word} onChange={(e) => setWord(e.target.value)} placeholder={d.terms.length ? "Add a word" : "Add a word, like a product or a person's name"} aria-label="Add a word" />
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
          <Input value={heard} onChange={(e) => setHeard(e.target.value)} placeholder="tea mux" aria-label="When Whisper writes" />
          <ArrowRight className="size-4 text-subtle-foreground" strokeWidth={1.8} />
          <Input value={written} onChange={(e) => setWritten(e.target.value)} placeholder="tmux" aria-label="vaak writes" />
          <Button type="submit" variant="outline" size="sm" disabled={!heard.trim() || !written.trim()}>Add</Button>
        </form>
        {d.corrections.map((c) => (
          <div key={c.heard} className="fix-row">
            <span className="fix-heard">{c.heard}</span>
            <ArrowRight className="size-4 text-subtle-foreground" strokeWidth={1.8} />
            <span className="fix-written">{c.written}</span>
            <button type="button" className="icon-btn" aria-label={`Remove ${c.heard}`} onClick={() => save({ ...d, corrections: d.corrections.filter((x) => x !== c) })}><X className="size-4" strokeWidth={1.8} /></button>
          </div>
        ))}
      </Group>
    </>
  );
}
