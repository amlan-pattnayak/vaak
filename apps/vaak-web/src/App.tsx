import { useState } from "react";
import {
  ArrowRight,
  Check,
  Code2,
  Copy,
  Cpu,
  Download,
  KeyRound,
  Lock,
  Mail,
  MessageSquare,
  Mic,
  Minus,
  Server,
  ShieldCheck,
  Sparkles,
  Terminal,
  WifiOff,
} from "./components/icons";
import { AcousticField } from "./components/AcousticField";
import { InteractivePillDemo } from "./components/InteractivePillDemo";
import { Wordmark } from "./components/Wordmark";
import { RoughArrow, RoughCircle, RoughUnderline } from "./components/RoughAccent";

function GithubIcon({ className = "h-4 w-4" }: { className?: string }) {
  return (
    <svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true" className={className}>
      <path d="M12 2C6.477 2 2 6.484 2 12.017c0 4.425 2.865 8.18 6.839 9.504.5.092.682-.217.682-.483 0-.237-.008-.868-.013-1.703-2.782.605-3.369-1.343-3.369-1.343-.454-1.158-1.11-1.466-1.11-1.466-.908-.62.069-.608.069-.608 1.003.07 1.53 1.032 1.53 1.032.892 1.53 2.341 1.088 2.91.832.092-.647.35-1.088.636-1.338-2.22-.253-4.555-1.113-4.555-4.951 0-1.093.39-1.988 1.029-2.688-.103-.253-.446-1.272.098-2.65 0 0 .84-.27 2.75 1.026A9.564 9.564 0 0 1 12 6.844a9.59 9.59 0 0 1 2.504.337c1.909-1.296 2.747-1.027 2.747-1.027.546 1.379.202 2.398.1 2.651.64.7 1.028 1.595 1.028 2.688 0 3.848-2.339 4.695-4.566 4.943.359.309.678.92.678 1.855 0 1.338-.012 2.419-.012 2.747 0 .268.18.58.688.482A10.02 10.02 0 0 0 22 12.017C22 6.484 17.522 2 12 2Z" />
    </svg>
  );
}

const CALIBRATED_WORDS = [
  { word: "Koramangala", heard: "Kora Mangala", samples: 3, context: "Place name · Bengaluru" },
  { word: "WezTerm", heard: "west term", samples: 2, context: "Terminal emulator" },
  { word: "herdr", heard: "herder", samples: 3, context: "Agent multiplexer" },
  { word: "Ollama", heard: "oh llama", samples: 2, context: "Local model runner" },
  { word: "Neovim", heard: "neo vim", samples: 2, context: "Modal editor" },
];

type EditKey = "original" | "concise" | "grammar" | "explain";

const EDIT_SCENES: Record<
  EditKey,
  {
    app: string;
    badge: string;
    meta: string;
    text: string;
    popup?: string;
    highlighted?: boolean;
  }
> = {
  original: {
    app: "Gmail · Reply to Ananya",
    badge: "38 words · Selected",
    meta: "Highlight any paragraph in any app, hold Right Alt, and speak an edit.",
    text: "Hey team, so I just wanted to quickly follow up and say that we are probably going to move the release to Thursday afternoon because QA still needs a bit more time to run through the remaining checks.",
    highlighted: true,
  },
  concise: {
    app: "Gmail · Reply to Ananya",
    badge: "13 words · Replaced in place",
    meta: "Voice command: “make this concise” · Replaced via Win+V-clean clipboard",
    text: "Moving the release to Thursday afternoon so QA can finish the remaining checks.",
  },
  grammar: {
    app: "Gmail · Reply to Ananya",
    badge: "22 words · Polished in place",
    meta: "Voice command: “fix grammar” · Preserves your original meaning",
    text: "Hi team — following up to let you know we’re moving the release to Thursday afternoon so QA can complete the remaining checks.",
  },
  explain: {
    app: "Chrome · Engineering Spec",
    badge: "Popup + copied to clipboard",
    meta: "Voice command: “explain this” · Frameless always-on-top Tally dialog",
    text: "Hey team, so I just wanted to quickly follow up and say that we are probably going to move the release to Thursday afternoon because QA still needs a bit more time to run through the remaining checks.",
    highlighted: true,
    popup:
      "The release is shifting to Thursday afternoon so QA has time to complete final verification checks.",
  },
};

const MODES = [
  {
    name: "Email & Prose",
    icon: Mail,
    detail: "Clean sentences, zero fillers, natural punctuation.",
    tag: "Default",
  },
  {
    name: "Chat",
    icon: MessageSquare,
    detail: "Fast, conversational replies for Slack, Discord, and Teams.",
    tag: "Auto-detected",
  },
  {
    name: "Coding Agents",
    icon: Code2,
    detail: "Preserves file paths, CLI flags, and symbols verbatim.",
    tag: "Terminal + WSL2",
  },
  {
    name: "Structured Prompt",
    icon: Sparkles,
    detail: "Turns rambling thoughts into a crisp, ordered spec.",
    tag: "Right Alt + Shift",
  },
  {
    name: "Shell",
    icon: Terminal,
    detail: "Plain English to command — staged only, never auto-runs.",
    tag: "Safe by default",
  },
];

export function App() {
  const [acousticEnergy, setAcousticEnergy] = useState(0.2);
  const [selectedWord, setSelectedWord] = useState(0);
  const [editMode, setEditMode] = useState<EditKey>("original");

  const activeWord = CALIBRATED_WORDS[selectedWord];
  const activeEdit = EDIT_SCENES[editMode];

  return (
    <div className="min-h-screen bg-[#f9f8f4] text-[#131417]">
      {/* Minimal Header */}
      <header className="sticky top-0 z-40 border-b border-[#e4e1d7]/80 bg-[#f9f8f4]/88 backdrop-blur-md">
        <div className="mx-auto flex max-w-[1120px] items-center justify-between px-6 py-3.5">
          <a
            href="#"
            className="inline-flex items-center gap-2.5 text-[16px] font-semibold tracking-tight text-[#131417]"
          >
            <Wordmark height={18} />
          </a>

          <nav
            aria-label="Primary"
            className="hidden items-center gap-8 text-[13.5px] font-medium text-[#565a63] md:flex"
          >
            <a href="#features" className="transition hover:text-[#131417]">
              How it works
            </a>
            <a href="#developers" className="transition hover:text-[#131417]">
              Developers
            </a>
            <a href="#providers" className="transition hover:text-[#131417]">
              Local &amp; BYOK
            </a>
            <a href="#compare" className="transition hover:text-[#131417]">
              Compare
            </a>
          </nav>

          <div className="flex items-center gap-3">
            <a
              href="https://github.com/amlan-pattnayak/vaak"
              target="_blank"
              rel="noreferrer"
              className="inline-flex items-center gap-1.5 text-[13px] font-medium text-[#4a4e57] transition hover:text-[#131417]"
            >
              <GithubIcon className="h-4 w-4" />
              <span className="hidden sm:inline">GitHub</span>
            </a>
            <a
              href="#download"
              className="inline-flex items-center gap-1.5 rounded-full bg-[#131417] px-4 py-1.5 text-[13px] font-medium text-white transition hover:bg-[#2a2c33]"
            >
              <Download className="h-3.5 w-3.5" weight="bold" />
              <span>Download</span>
            </a>
          </div>
        </div>
      </header>

      {/* SECTION 1: Editorial Hero */}
      <section className="relative overflow-hidden px-6 pb-24 pt-16 sm:pt-24">
        <svg
          aria-hidden="true"
          viewBox="0 0 1440 420"
          fill="none"
          className="pointer-events-none absolute inset-x-0 top-0 mx-auto w-full max-w-[1440px] opacity-[0.55]"
        >
          <path
            d="M-80 260 C 180 120, 360 320, 620 220 C 860 128, 1080 290, 1520 140"
            stroke="#dcd7c8"
            strokeWidth="1.2"
          />
          <path
            d="M-80 292 C 210 156, 390 348, 650 248 C 890 154, 1110 315, 1520 174"
            stroke="#e4e0d4"
            strokeWidth="1"
            strokeDasharray="4 6"
          />
          <path
            d="M-80 226 C 160 88, 340 288, 600 190 C 840 100, 1060 260, 1520 108"
            stroke="#e6e2d7"
            strokeWidth="1"
          />
          <circle cx="195" cy="195" r="3.5" fill="#f2463a" opacity="0.65" />
          <circle cx="1245" cy="188" r="3.5" fill="#3ccb6b" opacity="0.7" />
        </svg>

        <div className="relative z-10 mx-auto max-w-[1120px]">
          <div className="mx-auto max-w-[820px] text-center">
            <h1 className="font-serif-display text-[54px] font-normal leading-[1.02] tracking-[-0.03em] text-[#131417] sm:text-[78px]">
              Don’t type,{" "}
              <RoughUnderline color="#f2463a" seed={17}>
                <em className="italic">just speak.</em>
              </RoughUnderline>
            </h1>

            <p className="mx-auto mt-7 max-w-[630px] text-[17px] leading-[1.65] text-[#50545e] sm:text-[18.5px]">
              Sub-second, private voice dictation that works in every app — from{" "}
              <span className="font-medium text-[#131417]">Gmail, Slack, and Docs</span> to{" "}
              <span className="font-medium text-[#131417]">terminals, coding agents, and Neovim</span>.
              Free, open-source, and 100% local by default.
            </p>

            <div className="mt-9 flex flex-wrap items-center justify-center gap-3.5">
              <a
                href="#download"
                className="inline-flex items-center gap-2 rounded-full bg-[#131417] px-6 py-3 text-[14.5px] font-medium text-white transition hover:bg-[#292b32]"
              >
                <Download className="h-4 w-4" />
                Download for Windows 11
              </a>
              <a
                href="#developers"
                className="inline-flex items-center gap-2 rounded-full border border-[#d6d3c8] px-5 py-3 text-[14.5px] font-medium text-[#131417] transition hover:border-[#a9a598] hover:bg-[#f2f0e8]"
              >
                <Terminal className="h-4 w-4 text-[#565a63]" />
                Explore developer depth
              </a>
            </div>
          </div>

          <div className="mt-16">
            <div className="mb-3 hidden items-center justify-center gap-2 text-[12.5px] text-[#6d717a] sm:flex">
              <span>Switch between everyday apps &amp; split terminals — hold Space to test the pill</span>
              <RoughArrow color="#7d818b" seed={52} className="-mb-3 h-7 w-10" />
            </div>
            <InteractivePillDemo onEnergyChange={setAcousticEnergy} />
          </div>
        </div>
      </section>

      {/* SECTION 2: Product Chapters */}
      <section id="features" className="border-t border-[#e2dfd5] bg-[#f9f8f4] px-6">
        <div className="mx-auto max-w-[1120px] divide-y divide-[#e2dfd5]">
          {/* Chapter 1 — Pure Dictation vs On-Demand AI */}
          <div className="grid gap-12 py-20 lg:grid-cols-12 lg:items-center lg:py-24">
            <div className="lg:col-span-6">
              <h2 className="font-serif-display text-[40px] leading-[1.08] tracking-[-0.025em] text-[#131417] sm:text-[52px]">
                Write what you meant to say, in{" "}
                <RoughCircle color="#3ccb6b" seed={31}>
                  ~450 ms.
                </RoughCircle>
              </h2>
              <p className="mt-5 max-w-[500px] text-[16px] leading-[1.7] text-[#50545e]">
                Most voice apps force every spoken sentence through a slow cloud LLM that quietly
                paraphrases your words. <strong className="font-semibold text-[#131417]">vaak</strong>{" "}
                keeps everyday dictation pure, fast, and faithful — local Whisper + deterministic
                filler cleanup with zero drift. AI runs only when you explicitly ask.
              </p>
            </div>

            <div className="lg:col-span-6 lg:pl-8">
              <div className="divide-y divide-[#e2dfd5] border-y border-[#e2dfd5]">
                <div className="py-5">
                  <div className="font-mono-code mb-2 text-[11px] uppercase tracking-wider text-[#848892]">
                    Spoken · Hold Right Alt
                  </div>
                  <p className="text-[16px] leading-relaxed text-[#6b6f78]">
                    “I <span className="rounded bg-[#f9e1df] px-1 text-[#a82419] line-through">um, like</span>{" "}
                    think we should ship the{" "}
                    <span className="rounded bg-[#f9e1df] px-1 text-[#a82419] line-through">uh</span>{" "}
                    onboarding update before Friday.”
                  </p>
                </div>
                <div className="py-5">
                  <div className="font-mono-code mb-2 flex items-center justify-between text-[11px] uppercase tracking-wider">
                    <span className="text-[#1f8441]">Pasted · Pure Whisper + Tier-0</span>
                    <span className="text-[#7a7e88]">438 ms · 0 LLM drift</span>
                  </div>
                  <p className="text-[17px] font-medium leading-relaxed text-[#131417]">
                    “I think we should ship the onboarding update before Friday.”
                  </p>
                </div>
              </div>
            </div>
          </div>

          {/* Chapter 2 — Voice-Calibrated Dictionary (Single row + rich tactile preview) */}
          <div className="grid gap-12 py-20 lg:grid-cols-12 lg:items-center lg:py-24">
            <div className="order-2 lg:order-1 lg:col-span-7 lg:pr-6">
              <div className="overflow-hidden rounded-[18px] border border-[#dfdcd2] bg-white shadow-[0_10px_30px_-14px_rgba(19,20,23,0.1)]">
                {/* Tactile Dictionary Header */}
                <div className="flex items-center justify-between border-b border-[#eceae2] bg-[#f7f6f1] px-5 py-3">
                  <div className="inline-flex items-center gap-2 text-[12.5px] font-medium text-[#131417]">
                    <span className="inline-flex h-6 w-6 items-center justify-center rounded-full bg-[#131417] text-white">
                      <Mic className="h-3 w-3 text-[#3ccb6b]" weight="bold" />
                    </span>
                    <span>Your words · Voice calibration</span>
                  </div>
                  <div className="inline-flex items-center gap-1.5 font-mono-code text-[11px] text-[#1f8441]">
                    {Array.from({ length: 3 }).map((_, i) => (
                      <span
                        key={i}
                        className={`h-2 w-2 rounded-full ${
                          i < activeWord.samples ? "bg-[#3ccb6b]" : "bg-[#dcdad0]"
                        }`}
                      />
                    ))}
                    <span className="ml-1">{activeWord.samples}/3 samples</span>
                  </div>
                </div>

                {/* Single-row word selector — NEVER wraps */}
                <div className="border-b border-[#efede6] px-4 py-3.5">
                  <div className="flex flex-nowrap items-center justify-between gap-1.5 overflow-x-auto">
                    {CALIBRATED_WORDS.map((item, idx) => (
                      <button
                        key={item.word}
                        type="button"
                        onClick={() => setSelectedWord(idx)}
                        className={`shrink-0 whitespace-nowrap rounded-full px-3.5 py-1.5 text-[13.5px] font-medium transition-all ${
                          idx === selectedWord
                            ? "bg-[#131417] text-white shadow-sm"
                            : "bg-[#f4f3ed] text-[#4e525b] hover:bg-[#e9e7de] hover:text-[#131417]"
                        }`}
                      >
                        {item.word}
                      </button>
                    ))}
                  </div>
                </div>

                {/* Live Rule Readout (Fixed height, rich contrast) */}
                <div className="grid h-[126px] grid-cols-1 items-center gap-4 px-5 py-4 sm:grid-cols-12">
                  <div className="sm:col-span-5">
                    <div className="font-mono-code text-[10.5px] uppercase tracking-wider text-[#848892]">
                      Raw Whisper hearing
                    </div>
                    <div className="mt-1.5 inline-block rounded-md bg-[#fcebe9] px-2.5 py-1 font-mono-code text-[13px] text-[#a82419] line-through">
                      {activeWord.heard}
                    </div>
                  </div>

                  <div className="hidden justify-center sm:col-span-2 sm:flex">
                    <span className="inline-flex h-8 w-8 items-center justify-center rounded-full bg-[#eef8f1] text-[#1f8441]">
                      <ArrowRight className="h-4 w-4" />
                    </span>
                  </div>

                  <div className="sm:col-span-5">
                    <div className="font-mono-code text-[10.5px] uppercase tracking-wider text-[#1f8441]">
                      Instant Tier-0 fix (&lt; 1 ms)
                    </div>
                    <div className="mt-1.5 inline-flex items-center gap-2 rounded-md bg-[#eef8f1] px-2.5 py-1 font-mono-code text-[13.5px] font-semibold text-[#131417]">
                      <Check className="h-3.5 w-3.5 text-[#1f8441]" weight="bold" />
                      {activeWord.word}
                    </div>
                    <div className="mt-1 text-[11.5px] text-[#7a7e88]">{activeWord.context}</div>
                  </div>
                </div>
              </div>
            </div>

            <div className="order-1 lg:order-2 lg:col-span-5">
              <h2 className="font-serif-display text-[40px] leading-[1.08] tracking-[-0.025em] text-[#131417] sm:text-[50px]">
                Teach tricky names once, in your own voice.
              </h2>
              <p className="mt-5 text-[16px] leading-[1.7] text-[#50545e]">
                Dictation tools routinely mangle local place names, colleagues’ names, and niche dev
                tools. Say any word 1–3 times in Settings —{" "}
                <strong className="font-semibold text-[#131417]">vaak</strong> learns how Whisper
                mishears <em>your</em> accent and compiles a single-pass rule verified live with a{" "}
                <em>Test sentence</em>.
              </p>
            </div>
          </div>

          {/* Chapter 3 — Selection Voice Editing (Contextual mini-app frame + fixed height) & Modes */}
          <div className="py-20 lg:py-24">
            <div className="grid gap-12 lg:grid-cols-12 lg:items-center">
              <div className="lg:col-span-5">
                <h2 className="font-serif-display text-[40px] leading-[1.08] tracking-[-0.025em] text-[#131417] sm:text-[50px]">
                  Highlight anywhere, speak a command.
                </h2>
                <p className="mt-4 text-[16px] leading-[1.7] text-[#50545e]">
                  Select text in Chrome, Gmail, Notion, or VS Code and say{" "}
                  <em>“make this concise”</em>, <em>“fix grammar”</em>, or <em>“explain this”</em>.
                  Plus 8 built-in contextual action packs for YouTube, GitHub, Gmail, VS Code, and
                  Spotify — focus-safe via UI Automation.
                </p>
              </div>

              {/* Contextual Mini-App Visual Reference (Fixed height — never jumps) */}
              <div className="lg:col-span-7">
                <div className="mb-3 flex flex-wrap gap-2">
                  {(
                    [
                      ["original", "Original draft"],
                      ["concise", "“make this concise”"],
                      ["grammar", "“fix grammar”"],
                      ["explain", "“explain this”"],
                    ] as [EditKey, string][]
                  ).map(([key, label]) => (
                    <button
                      key={key}
                      type="button"
                      onClick={() => setEditMode(key)}
                      className={`rounded-full px-3.5 py-1.5 text-[13px] font-medium transition ${
                        editMode === key
                          ? "bg-[#131417] text-white shadow-sm"
                          : "border border-[#e2dfd5] bg-white text-[#50545e] hover:border-[#bdb9ac] hover:text-[#131417]"
                      }`}
                    >
                      {label}
                    </button>
                  ))}
                </div>

                <div className="overflow-hidden rounded-[18px] border border-[#dfdcd2] bg-white shadow-[0_12px_32px_-16px_rgba(19,20,23,0.12)]">
                  {/* Mini-app chrome */}
                  <div className="flex items-center justify-between border-b border-[#eceae2] bg-[#f7f6f1] px-4 py-2.5 text-[12px]">
                    <div className="flex items-center gap-2">
                      <span className="h-2.5 w-2.5 rounded-full bg-[#e2dfd6]" />
                      <span className="h-2.5 w-2.5 rounded-full bg-[#e2dfd6]" />
                      <span className="h-2.5 w-2.5 rounded-full bg-[#e2dfd6]" />
                      <span className="ml-1 font-medium text-[#3f434c]">{activeEdit.app}</span>
                    </div>
                    <span className="rounded-full bg-white px-2.5 py-0.5 font-mono-code text-[11px] text-[#1f8441] ring-1 ring-[#e4e1d7]">
                      {activeEdit.badge}
                    </span>
                  </div>

                  {/* Fixed-height body so switching between concise / grammar / explain NEVER shifts */}
                  <div className="relative flex h-[228px] flex-col justify-between p-5">
                    <p className="text-[15px] leading-[1.7] text-[#3a3e47]">
                      {activeEdit.highlighted ? (
                        <mark className="rounded bg-[#fff1b8] px-1 py-0.5 text-[#131417]">
                          {activeEdit.text}
                        </mark>
                      ) : (
                        <span className="font-medium text-[#131417]">{activeEdit.text}</span>
                      )}
                    </p>

                    {activeEdit.popup && (
                      <div className="ml-auto max-w-[420px] rounded-xl border border-white/12 bg-[#141518] p-3.5 text-[#eeeff1] shadow-xl">
                        <div className="mb-1.5 flex items-center justify-between text-[11px] text-[#a8acb6]">
                          <span className="inline-flex items-center gap-1.5 font-medium">
                            <Sparkles className="h-3 w-3 text-[#3ccb6b]" weight="bold" />
                            Explain this · Always-on-top popup
                          </span>
                          <span className="inline-flex items-center gap-1 rounded bg-white/10 px-1.5 py-0.5 font-mono-code text-[10px]">
                            <Copy className="h-2.5 w-2.5" weight="bold" /> Copied
                          </span>
                        </div>
                        <p className="text-[12.5px] leading-relaxed text-[#e0e2e8]">
                          {activeEdit.popup}
                        </p>
                      </div>
                    )}

                    <div className="border-t border-[#f0eee6] pt-2.5 font-mono-code text-[11px] text-[#7a7e88]">
                      {activeEdit.meta}
                    </div>
                  </div>
                </div>
              </div>
            </div>

            {/* Polished 5-Mode Strip with Icons + Subtle Hover Elevation */}
            <div className="mt-16 grid gap-3 border-t border-[#e2dfd5] pt-10 sm:grid-cols-2 lg:grid-cols-5">
              {MODES.map((m) => {
                const Icon = m.icon;
                return (
                  <div
                    key={m.name}
                    className="group relative rounded-xl border border-transparent p-4 transition-all duration-200 hover:-translate-y-0.5 hover:border-[#e2dfd5] hover:bg-white hover:shadow-[0_10px_24px_-14px_rgba(19,20,23,0.14)]"
                  >
                    <div className="mb-3 inline-flex h-9 w-9 items-center justify-center rounded-lg bg-[#efede5] text-[#2c2f36] transition-colors duration-200 group-hover:bg-[#131417] group-hover:text-[#3ccb6b]">
                      <Icon className="h-4 w-4" />
                    </div>
                    <div className="text-[15.5px] font-semibold tracking-tight text-[#131417]">
                      {m.name}
                    </div>
                    <p className="mt-1.5 text-[13px] leading-relaxed text-[#5c606a]">{m.detail}</p>
                    <div className="mt-3 font-mono-code text-[10.5px] text-[#848892] transition-colors group-hover:text-[#1f8441]">
                      {m.tag}
                    </div>
                  </div>
                );
              })}
            </div>
          </div>
        </div>
      </section>

      {/* SECTION 3: Dark Studio Developer & Local-First Band */}
      <section id="developers" className="dark-studio px-6 py-24 text-[#eeeff1] lg:py-28">
        <div className="mx-auto max-w-[1120px]">
          <div className="grid gap-8 lg:grid-cols-12 lg:items-end">
            <div className="lg:col-span-7">
              <h2 className="font-serif-display text-[44px] leading-[1.05] tracking-[-0.025em] text-white sm:text-[60px]">
                Built as a precision instrument, not a browser wrapper.
              </h2>
            </div>
            <div className="lg:col-span-5">
              <p className="text-[15.5px] leading-[1.7] text-[#a2a6b0]">
                Two-process Rust daemon with a <strong className="text-white">0-VRAM CPU pill</strong>{" "}
                and a 1 MB static Linux bridge in WSL2 that understands{" "}
                <code className="font-mono-code text-[#3ccb6b]">herdr</code>,{" "}
                <code className="font-mono-code text-[#3ccb6b]">tmux</code>,{" "}
                <code className="font-mono-code text-[#3ccb6b]">Zellij</code>, and{" "}
                <code className="font-mono-code text-[#3ccb6b]">Neovim</code> natively.
              </p>
            </div>
          </div>

          {/* Clean GLSL 3D Acoustic Waveform — no top clutter bar */}
          <div className="relative mt-10 overflow-hidden border-y border-white/10">
            <AcousticField energy={acousticEnergy} className="h-[270px] w-full sm:h-[310px]" />
          </div>

          {/* Matching-size `freeze` SVG windows (identical 660x390 aspect) */}
          <div className="mt-14 grid gap-10 lg:grid-cols-2">
            <figure className="space-y-3">
              <figcaption className="flex items-center justify-between font-mono-code text-[12px] text-[#9a9ca3]">
                <span>Live WSL2 split-pane telemetry</span>
                <span className="text-[#3ccb6b]">herdr · tmux · Zellij · Nvim RPC</span>
              </figcaption>
              <img
                src="/assets/terminal-session.svg"
                alt="Terminal output showing vaak doctor and live WSL2 herdr dictation timings"
                className="w-full rounded-xl shadow-[0_20px_50px_rgba(0,0,0,0.45)]"
              />
            </figure>

            <figure className="space-y-3">
              <figcaption className="flex items-center justify-between font-mono-code text-[12px] text-[#9a9ca3]">
                <span>Declarative voice-action plugin pack</span>
                <span className="text-[#3ccb6b]">Plain editable .toml</span>
              </figcaption>
              <img
                src="/assets/plugin-toml.svg"
                alt="Declarative zz-edit.toml plugin configuration"
                className="w-full rounded-xl shadow-[0_20px_50px_rgba(0,0,0,0.45)]"
              />
            </figure>
          </div>

          {/* Local-First, $0/mo, Cloud-Agnostic Section with Prominent Product Pillars + Icons */}
          <div id="providers" className="mt-20 border-t border-white/12 pt-16">
            <div className="grid gap-10 lg:grid-cols-12 lg:items-end">
              <div className="lg:col-span-6">
                <h3 className="font-serif-display text-[38px] leading-[1.08] tracking-[-0.02em] text-white sm:text-[48px]">
                  Local by default. Cloud-agnostic by design.
                </h3>
              </div>
              {/* Prominent core product promises (not tiny grey subtitles!) */}
              <div className="grid grid-cols-3 gap-4 lg:col-span-6">
                <div className="border-l border-[#3ccb6b]/60 pl-4">
                  <div className="inline-flex items-center gap-1.5 text-[22px] font-bold tracking-tight text-white sm:text-[26px]">
                    <WifiOff className="h-5 w-5 text-[#3ccb6b]" />
                    <span>100%</span>
                  </div>
                  <div className="mt-0.5 text-[12.5px] font-medium text-[#a4a8b3]">
                    Local-first offline
                  </div>
                </div>
                <div className="border-l border-white/20 pl-4">
                  <div className="text-[22px] font-bold tracking-tight text-white sm:text-[26px]">
                    $0<span className="text-[14px] font-normal text-[#9a9ca3]">/mo</span>
                  </div>
                  <div className="mt-0.5 text-[12.5px] font-medium text-[#a4a8b3]">
                    MIT open-source
                  </div>
                </div>
                <div className="border-l border-white/20 pl-4">
                  <div className="inline-flex items-center gap-1.5 text-[22px] font-bold tracking-tight text-white sm:text-[26px]">
                    <Lock className="h-5 w-5 text-[#e69d2c]" />
                    <span>Zero</span>
                  </div>
                  <div className="mt-0.5 text-[12.5px] font-medium text-[#a4a8b3]">
                    Cloud required
                  </div>
                </div>
              </div>
            </div>

            {/* 3-column rule-divided provider engines with crisp icons */}
            <div className="mt-12 grid divide-y divide-white/10 border-y border-white/10 md:grid-cols-3 md:divide-x md:divide-y-0">
              <div className="py-8 md:pr-8">
                <div className="mb-4 inline-flex h-10 w-10 items-center justify-center rounded-xl border border-[#3ccb6b]/25 bg-[#3ccb6b]/10 text-[#3ccb6b]">
                  <Cpu className="h-5 w-5" />
                </div>
                <h4 className="text-[18px] font-semibold text-white">Built-in local GPU</h4>
                <p className="mt-2 text-[14px] leading-relaxed text-[#9fa3ad]">
                  Runs <code className="font-mono-code text-[#e6e8ec]">whisper.cpp</code> and local{" "}
                  <code className="font-mono-code text-[#e6e8ec]">llama.cpp</code> right on your
                  machine, with automatic idle-sleep to free graphics memory when you’re not
                  dictating.
                </p>
              </div>

              <div className="py-8 md:px-8">
                <div className="mb-4 inline-flex h-10 w-10 items-center justify-center rounded-xl border border-white/15 bg-white/6 text-[#eeeff1]">
                  <Server className="h-5 w-5" />
                </div>
                <h4 className="text-[18px] font-semibold text-white">
                  Ollama &amp; local servers
                </h4>
                <p className="mt-2 text-[14px] leading-relaxed text-[#9fa3ad]">
                  Already running <strong className="text-white">Ollama</strong>, LM Studio, or a
                  LAN inference server? Point <strong className="text-white">vaak</strong> at any
                  local OpenAI-compatible endpoint and reuse your existing models.
                </p>
              </div>

              <div className="py-8 md:pl-8">
                <div className="mb-4 inline-flex h-10 w-10 items-center justify-center rounded-xl border border-[#e69d2c]/25 bg-[#e69d2c]/10 text-[#e69d2c]">
                  <KeyRound className="h-5 w-5" />
                </div>
                <h4 className="text-[18px] font-semibold text-white">Bring Your Own Key</h4>
                <p className="mt-2 text-[14px] leading-relaxed text-[#9fa3ad]">
                  On a thin laptop without a GPU? Bring your own key for any compatible cloud
                  provider — OpenAI, Groq, OpenRouter, Deepgram, or custom endpoints — stored safely
                  in OS Credential Manager.
                </p>
              </div>
            </div>

            <div className="mt-8 grid gap-y-3 font-mono-code text-[12px] text-[#b4b8c2] sm:grid-cols-2 lg:grid-cols-3">
              {[
                "0 VRAM native Rune floating pill",
                "Win+V & Cloud Clipboard excluded",
                "never_auto_execute shell safety guard",
                "Neovim MessagePack-RPC atomic undo",
                "Git modified-file Whisper priming",
                "Self-healing hotkey & WASAPI watchdogs",
              ].map((spec) => (
                <div key={spec} className="inline-flex items-center gap-2">
                  <Check className="h-3.5 w-3.5 shrink-0 text-[#3ccb6b]" weight="bold" />
                  <span>{spec}</span>
                </div>
              ))}
            </div>
          </div>
        </div>
      </section>

      {/* SECTION 4: Elevated Comparison Table (Crisp highlight column, no weird serif `$`) */}
      <section id="compare" className="bg-[#f9f8f4] px-6 py-24">
        <div className="mx-auto max-w-[1040px]">
          <div className="mb-12 max-w-[660px]">
            <h2 className="font-serif-display text-[40px] leading-[1.08] tracking-[-0.025em] text-[#131417] sm:text-[52px]">
              Keep your voice, your code, and skip the monthly subscription.
            </h2>
          </div>

          <div className="overflow-x-auto rounded-[18px] border border-[#dfdcd2] bg-white shadow-[0_14px_36px_-20px_rgba(19,20,23,0.12)]">
            <table className="w-full border-collapse text-left text-[14.5px]">
              <thead>
                <tr className="border-b border-[#e8e5dc] text-[13px] font-semibold text-[#646873]">
                  <th className="px-6 py-5">Capability</th>
                  <th className="border-t-2 border-t-[#3ccb6b] bg-[#f4fbf6] px-6 py-5 text-[#131417]">
                    <span className="inline-flex items-center gap-2">
                      <span className="h-2 w-2 rounded-full bg-[#3ccb6b]" />
                      vaak · Local-First
                    </span>
                  </th>
                  <th className="px-6 py-5">Cloud Dictation SaaS</th>
                  <th className="px-6 py-5">OS Built-In (Win+H)</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-[#efede6]">
                {[
                  ["Cost", "Free forever · MIT Open-Source", "$10–$15 / month", "Free"],
                  [
                    "Privacy",
                    "100% offline default · Win+V clean",
                    "Audio & context leave PC",
                    "Cloud-dependent",
                  ],
                  [
                    "Everyday speed",
                    "~450 ms pure Whisper + Tier-0",
                    "1–3 s cloud round-trip",
                    "Variable",
                  ],
                  [
                    "AI providers",
                    "Local GPU, Ollama, or any BYOK",
                    "Locked to vendor cloud",
                    "None",
                  ],
                  [
                    "Terminals & Neovim",
                    "herdr, tmux, Zellij, Nvim RPC",
                    "Generic clipboard only",
                    "Breaks in terminals",
                  ],
                  [
                    "Custom names",
                    "3-sample Voice-Calibrated Dictionary",
                    "Manual text list",
                    "Limited",
                  ],
                ].map(([cap, vaakVal, cloudVal, osVal]) => (
                  <tr key={cap} className="transition-colors hover:bg-[#faf9f5]">
                    <td className="px-6 py-4 font-medium text-[#131417]">{cap}</td>
                    <td className="bg-[#f4fbf6]/80 px-6 py-4 font-medium text-[#155d2e]">
                      <span className="inline-flex items-center gap-2">
                        <Check className="h-4 w-4 shrink-0 text-[#28a754]" />
                        <span>{vaakVal}</span>
                      </span>
                    </td>
                    <td className="px-6 py-4 text-[#666a74]">
                      <span className="inline-flex items-center gap-2">
                        <Minus className="h-3.5 w-3.5 shrink-0 text-[#b4b7c0]" weight="bold" />
                        <span>{cloudVal}</span>
                      </span>
                    </td>
                    <td className="px-6 py-4 text-[#666a74]">
                      <span className="inline-flex items-center gap-2">
                        <Minus className="h-3.5 w-3.5 shrink-0 text-[#b4b7c0]" weight="bold" />
                        <span>{osVal}</span>
                      </span>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </div>
      </section>

      {/* SECTION 5: Product-First Download Finale & Footer */}
      <section id="download" className="border-t border-[#e2dfd5] bg-[#f2f0e8] px-6 py-24">
        <div className="mx-auto max-w-[1040px]">
          <div className="grid gap-10 lg:grid-cols-12 lg:items-end">
            <div className="lg:col-span-7">
              <h2 className="font-serif-display text-[44px] leading-[1.05] tracking-[-0.025em] text-[#131417] sm:text-[60px]">
                Ready to speak instead of type?
              </h2>
              <p className="mt-4 max-w-[520px] text-[16px] leading-[1.65] text-[#50545e]">
                Download the Windows 11 + WSL2 alpha today. Bare Linux (Wayland/X11) and macOS
                adapters are built on the same OS-agnostic Rust core.
              </p>
            </div>

            <div className="flex flex-wrap gap-3 lg:col-span-5 lg:justify-end">
              <a
                href="https://github.com/amlan-pattnayak/vaak/actions"
                target="_blank"
                rel="noreferrer"
                className="inline-flex items-center gap-2 rounded-full bg-[#131417] px-7 py-3.5 text-[15px] font-medium text-white transition hover:bg-[#2a2c33]"
              >
                <Download className="h-4 w-4" />
                Download Windows Alpha
              </a>
              <a
                href="https://github.com/amlan-pattnayak/vaak"
                target="_blank"
                rel="noreferrer"
                className="inline-flex items-center gap-2 rounded-full border border-[#cfcbb9] px-6 py-3.5 text-[15px] font-medium text-[#131417] transition hover:bg-[#e8e5db]"
              >
                <GithubIcon className="h-4 w-4" />
                View on GitHub
              </a>
            </div>
          </div>

          <footer className="mt-20 flex flex-wrap items-center justify-between gap-4 border-t border-[#dedbd0] pt-8 text-[13px] text-[#666a74]">
            <div className="inline-flex items-center gap-2.5 font-medium text-[#131417]">
              <Wordmark height={15} />
              <span className="font-normal text-[#6d717a]">· MIT License · Zero telemetry</span>
            </div>
            <div className="flex items-center gap-7">
              <a href="#features" className="hover:text-[#131417]">
                How it works
              </a>
              <a href="#developers" className="hover:text-[#131417]">
                Developers
              </a>
              <a href="#providers" className="hover:text-[#131417]">
                Local &amp; BYOK
              </a>
              <a
                href="https://github.com/amlan-pattnayak/vaak"
                target="_blank"
                rel="noreferrer"
                className="hover:text-[#131417]"
              >
                GitHub
              </a>
            </div>
          </footer>
        </div>
      </section>
    </div>
  );
}
