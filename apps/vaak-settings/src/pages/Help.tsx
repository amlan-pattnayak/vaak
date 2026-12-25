// Help & guide: quick reference hotkey sheet, live-searchable FAQ accordions, and direct links to Diagnostics.
import { useMemo, useState } from "react";
import {
  BookA, ChevronDown, Cpu, Download, Keyboard, Search, ShieldCheck, Sparkles, Stethoscope,
  WandSparkles,
} from "@/components/icons";
import { HOTKEYS } from "@/data";
import { Group, PageHeader, Row } from "@/components/rows";
import { Collapse } from "@/components/collapse";
import { KeyChips } from "@/components/hotkey";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import type { PageId } from "@/components/shell";

type FaqCategory = "all" | "basics" | "models" | "power" | "troubleshoot";

type FaqItem = {
  id: string;
  cat: Exclude<FaqCategory, "all">;
  icon: typeof Cpu;
  question: string;
  answer: string[];
  bullets?: { lead: string; text: string }[];
};

const FAQ_ITEMS: FaqItem[] = [
  {
    id: "pick-model",
    cat: "models",
    icon: Cpu,
    question: "Which speech model should I pick for my PC?",
    answer: [],
    bullets: [
      { lead: "NVIDIA GPU laptop/desktop:", text: "Whisper large-v3 turbo gives the best accuracy across 99 languages." },
      { lead: "No NVIDIA GPU (Intel/AMD CPU):", text: "NVIDIA Parakeet v3 runs very fast right on your processor without needing graphics memory." },
      { lead: "Indian languages (Hindi, Gujarati, Odia, Tamil & more):", text: "AI4Bharat IndicConformer 600M works offline for all 22 official Indian languages, or connect Sarvam AI in Providers & API keys." },
    ],
  },
  {
    id: "smart-modes",
    cat: "basics",
    icon: WandSparkles,
    question: "How do Smart Modes know which app I’m typing in?",
    answer: [
      "When you press Right Alt, vaak reads your active Windows app (and your active tmux or herdr pane if you use WSL2) and matches it against your rules in Modes. Shell mode translates plain English into commands and never presses Enter for you.",
    ],
  },
  {
    id: "what-can-i-say",
    cat: "power",
    icon: Keyboard,
    question: "How do I see which voice commands work in the app I’m in?",
    answer: [
      "Hold Ctrl, then Right Alt, and say nothing. After about half a second a short list appears above the pill with up to six commands for the app in front. Say one, or let go to close it. Say “more” and let go for the full list, which stays up until your next command, or for 20 seconds.",
      "Every command listed would run at that moment: packs you have switched off, and commands that stand down while the cursor is in a text box, are left out.",
    ],
  },
  {
    id: "own-commands",
    cat: "power",
    icon: WandSparkles,
    question: "How do I write my own voice commands and check them?",
    answer: [
      "Each pack is a text file in the plugins folder: open Modes → Voice actions and choose Open folder, or Open file on a pack. A file you save takes effect at your next key press.",
      "On the same page, Try a command shows what the words you type would do on each key in the app you choose, step by step, or why nothing would run. Nothing is sent to any app. A mistake in a pack is shown under the command it belongs to, and on Home under Needs a look.",
    ],
  },
  {
    id: "meetings",
    cat: "power",
    icon: Sparkles,
    question: "Can I mute a Teams or Zoom call while I’m in another app?",
    answer: [
      "Yes. Say “mute teams”, “teams camera”, “mute zoom” or “zoom camera” from any app. vaak brings the meeting forward, presses the app’s own shortcut, and returns you to where you were. The meeting must already be open, and the command must be all you say. On Linux this needs X11; under Wayland it is refused.",
    ],
  },
  {
    id: "dictionary-calib",
    cat: "power",
    icon: BookA,
    question: "How do I teach vaak names, Indian cities, or technical jargon?",
    answer: [
      "Open Dictionary, type the word (like Koramangala or herdr), and click Add & teach. Say it once (vaak stops listening when you stop) so it hears how speech recognition mishears it and saves an automatic correction that runs before clean-up.",
    ],
  },
  {
    id: "voice-editing",
    cat: "power",
    icon: Sparkles,
    question: "How does voice editing (“make this concise”, “explain this”) work?",
    answer: [
      "Highlight text in any regular app (not a terminal, where copying the selection would interrupt what is running), hold Right Alt, and say a command like “fix grammar”, “make this concise”, or “explain this”. Rewrites replace your selection in place; explanations open a floating answer card you can dismiss with Esc. Enable an AI model on Models (either locally on this PC or via your own API key).",
    ],
  },
  {
    id: "privacy",
    cat: "basics",
    icon: ShieldCheck,
    question: "Does my audio or text leave this PC?",
    answer: [
      "Not by default. Local speech models and local clean-up run entirely on your PC, and dictations are excluded from Windows Clipboard History (Win+V) and cloud clipboard sync. Anything that sends data to a cloud provider is always marked in amber, and API keys are stored in Windows Credential Manager (the Secret Service keyring on Linux) rather than plain text files.",
    ],
  },
  {
    id: "admin-windows",
    cat: "troubleshoot",
    icon: Keyboard,
    question: "Why doesn’t Right Alt work inside an Administrator window?",
    answer: [
      "Windows blocks normal apps from sending keyboard events into elevated (Run as Administrator) windows for security. To dictate inside an elevated terminal or app, run vaak as administrator or use a standard user window.",
    ],
  },
  {
    id: "delete-models",
    cat: "models",
    icon: Download,
    question: "Can I delete downloaded models to free disk space?",
    answer: [
      "Yes. Open Models and click the trash button next to any downloaded model (including the currently active one). vaak safely stops the speech engine, removes the files, and lets you redownload anytime.",
    ],
  },
  {
    id: "mic-or-stalled",
    cat: "troubleshoot",
    icon: Stethoscope,
    question: "Dictation stopped working or my mic level isn’t moving",
    answer: [
      "Check your selected microphone on Home or Input (Bluetooth headsets often switch profiles when disconnecting). If the speech engine stalled, open Diagnostics to restart it or copy a diagnostic report.",
    ],
  },
];

const CATEGORIES: { id: FaqCategory; label: string }[] = [
  { id: "all", label: "All" },
  { id: "basics", label: "Basics" },
  { id: "models", label: "Models" },
  { id: "power", label: "Power tips" },
  { id: "troubleshoot", label: "Troubleshooting" },
];

export function Help({
  go,
  onReplayWelcome,
}: {
  go: (p: PageId, sub?: string) => void;
  onReplayWelcome: () => void;
}) {
  const [query, setQuery] = useState("");
  const [cat, setCat] = useState<FaqCategory>("all");
  const [openIds, setOpenIds] = useState<Record<string, boolean>>({ "pick-model": true });

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    return FAQ_ITEMS.filter((item) => {
      if (cat !== "all" && item.cat !== cat) return false;
      if (!q) return true;
      const haystack = [
        item.question,
        ...item.answer,
        ...(item.bullets ?? []).flatMap((b) => [b.lead, b.text]),
      ]
        .join(" ")
        .toLowerCase();
      return haystack.includes(q);
    });
  }, [query, cat]);

  const toggle = (id: string) => {
    setOpenIds((prev) => ({ ...prev, [id]: !prev[id] }));
  };

  return (
    <>
      <PageHeader
        title="Help & guide"
        sub="Shortcuts, tips, and answers for getting the best accuracy out of vaak."
        action={
          <Button variant="outline" size="sm" onClick={onReplayWelcome}>
            Replay welcome tour
          </Button>
        }
      />

      <div className="filter-bar mt-5">
        <div className="filter-search">
          <Search className="filter-search-icon size-4" />
          <Input
            type="search"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="Search hotkeys, modes, dictionary, WSL2…"
            aria-label="Search help topics"
          />
        </div>
        <div className="filter-pills" role="tablist" aria-label="Filter help topics">
          {CATEGORIES.map((c) => (
            <button
              key={c.id}
              type="button"
              role="tab"
              aria-selected={cat === c.id}
              data-active={cat === c.id ? "" : undefined}
              className="filter-pill"
              onClick={() => setCat(c.id)}
            >
              {c.label}
            </button>
          ))}
        </div>
      </div>

      {!query.trim() && cat === "all" && (
        <Group label="Quick reference">
          <div className="ref-grid p-3">
            <div className="ref-tile">
              <div className="ref-tile-top">
                <span className="ref-tile-title">Dictate anywhere</span>
                <KeyChips keys={HOTKEYS.dictate.keys} />
              </div>
              <span className="ref-tile-sub">Hold to talk, let go to paste right at your cursor.</span>
            </div>
            <div className="ref-tile">
              <div className="ref-tile-top">
                <span className="ref-tile-title">Hands-free mode</span>
                <span className="key-chip">Right Alt ×2</span>
              </div>
              <span className="ref-tile-sub">Double-tap to keep listening for longer notes; tap once to stop.</span>
            </div>
            <div className="ref-tile">
              <div className="ref-tile-top">
                <span className="ref-tile-title">Structured prompt</span>
                <KeyChips keys={HOTKEYS.structured.keys} />
              </div>
              <span className="ref-tile-sub">Turns rambling thoughts into a clear goal and bullet steps.</span>
            </div>
            <div className="ref-tile">
              <div className="ref-tile-top">
                <span className="ref-tile-title">Voice command</span>
                <KeyChips keys={HOTKEYS.command.keys} />
              </div>
              <span className="ref-tile-sub">Hold Ctrl first. Runs “pause” or “google …”. Nothing is typed unless a command matches.</span>
            </div>
            <div className="ref-tile">
              <div className="ref-tile-top">
                <span className="ref-tile-title">Voice edit or explain</span>
                <span className="key-chip">Select + Right Alt</span>
              </div>
              <span className="ref-tile-sub">Highlight text and say “make this concise” or “explain this”.</span>
            </div>
          </div>
        </Group>
      )}

      <Group
        label="Frequently asked questions"
        action={
          <span className="text-xs text-subtle-foreground tabular-nums">
            {filtered.length} {filtered.length === 1 ? "topic" : "topics"}
          </span>
        }
      >
        {filtered.length === 0 ? (
          <div className="row">
            <div className="flex-1 min-w-0">
              <div className="row-title">No matching topics</div>
              <div className="row-sub">Try searching for “Right Alt”, “Parakeet”, “Dictionary”, or “WSL2”.</div>
            </div>
            <Button variant="ghost" size="sm" onClick={() => { setQuery(""); setCat("all"); }}>
              Clear filter
            </Button>
          </div>
        ) : (
          filtered.map((item) => {
            const Icon = item.icon;
            const open = Boolean(openIds[item.id]);
            return (
              <div key={item.id} className="drow" data-open={open ? "" : undefined}>
                <button
                  type="button"
                  className="row row-button w-full text-left"
                  aria-expanded={open}
                  onClick={() => toggle(item.id)}
                >
                  <Icon className="row-icon size-[18px] shrink-0 text-muted-foreground" />
                  <span className="row-title flex-1 min-w-0">{item.question}</span>
                  <ChevronDown
                    className={`size-3.5 shrink-0 text-subtle-foreground transition-transform duration-200 ${open ? "rotate-180 text-foreground" : ""}`}
                    weight="bold"
                  />
                </button>
                <Collapse open={open}>
                  <div className="drow-body pb-3.5 pl-[44px] pr-3 text-[13px] leading-relaxed text-muted-foreground">
                    {item.answer.map((p, idx) => (
                      <p key={idx} className={idx > 0 ? "mt-2" : undefined}>{p}</p>
                    ))}
                    {item.bullets && (
                      <ul className="list-disc pl-4 space-y-1.5">
                        {item.bullets.map((b, idx) => (
                          <li key={idx}>
                            <strong className="font-medium text-foreground">{b.lead}</strong> {b.text}
                          </li>
                        ))}
                      </ul>
                    )}
                  </div>
                </Collapse>
              </div>
            );
          })
        )}
      </Group>

      <Group label="Still stuck?">
        <Row
          title="Run Diagnostics & copy a report"
          sub="Checks your GPU, microphone, models, and WSL2 bridge in one pass."
          control={
            <Button variant="outline" size="sm" onClick={() => go("diagnostics")}>
              Open Diagnostics
            </Button>
          }
        />
        <Row
          title="Check for updates"
          sub="Make sure you’re on the latest alpha build with recent fixes."
          control={
            <Button variant="ghost" size="sm" onClick={() => go("about")}>
              Open About
            </Button>
          }
        />
      </Group>
    </>
  );
}
