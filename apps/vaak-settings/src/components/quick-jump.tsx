// Ctrl+K Quick Jump palette: instant keyboard jump to any page or key setting.
// Built strictly on Tally tokens, Gesso radii, and --spring (no overshoot).
import { useEffect, useMemo, useRef, useState } from "react";
import {
  BookA,
  Cpu,
  History,
  House,
  Info,
  Keyboard,
  Palette,
  Question,
  Search,
  ShieldCheck,
  Stethoscope,
  WandSparkles,
} from "@/components/icons";
import type { PageId } from "./shell";
import { cn } from "@/lib/utils";

type JumpItem = {
  id: string;
  title: string;
  sub: string;
  page: PageId;
  /** A sub-page of `page`, such as "apps" for #/modes/apps. */
  subPage?: string;
  icon: typeof House;
  keywords: string;
};

const ITEMS: JumpItem[] = [
  { id: "home", title: "Home", sub: "Active pipeline, live pill test, status", page: "home", icon: House, keywords: "status ready pipeline overview" },
  { id: "history", title: "History", sub: "Search, copy or replay past dictations", page: "history", icon: History, keywords: "transcripts log audio replay search" },
  { id: "modes", title: "Modes", sub: "Built-in & custom modes, app/terminal routing rules", page: "modes", icon: WandSparkles, keywords: "prose raw agent structured shell custom rules rex wezterm" },
  { id: "dictionary", title: "Dictionary", sub: "Teach pronunciation by voice, priming words, corrections", page: "dictionary", icon: BookA, keywords: "pronunciation koramangala voice sample phonetic map terms" },
  { id: "input", title: "Input", sub: "Hotkeys, microphone level, sounds, press Enter after pasting", page: "input", icon: Keyboard, keywords: "right alt hotkey mic microphone double tap enter" },
  { id: "models", title: "Models", sub: "Whisper speech model, clean-up LLM, graphics memory", page: "models", icon: Cpu, keywords: "whisper qwen groq vram gpu cpu unload language" },
  { id: "privacy", title: "Privacy & cloud", sub: "Local-only default, Groq API key, history retention", page: "privacy", icon: ShieldCheck, keywords: "byok key credential manager clipboard retention" },
  { id: "appearance", title: "Appearance", sub: "Window theme, light/dark ceramic pill, position, badges", page: "appearance", icon: Palette, keywords: "dark light auto ceramic theme pill white badges position" },
  { id: "diagnostics", title: "Diagnostics", sub: "Health checks, WSL bridge status, logs, reset", page: "diagnostics", icon: Stethoscope, keywords: "doctor check bridge wsl reset clear" },
  { id: "help", title: "Help & guide", sub: "Shortcuts, quick reference, searchable FAQ", page: "help", icon: Question, keywords: "faq guide help shortcuts how to troubleshoot" },
  { id: "about", title: "About & updates", sub: "Check for updates, version, Bengaluru, license", page: "about", icon: Info, keywords: "about update upgrade version bengaluru karnataka bangalore github license" },
  { id: "act-releases", title: "Release history", sub: "About · Changelog for every version", page: "about", subPage: "releases", icon: Info, keywords: "changelog releases whats new history versions" },
  { id: "act-hotkey", title: "See your hotkeys", sub: "Input · Hotkeys", page: "input", icon: Keyboard, keywords: "shortcut keybind change right alt shift esc" },
  { id: "act-teach", title: "Teach a word by voice", sub: "Dictionary · Pronunciation calibration", page: "dictionary", icon: BookA, keywords: "record accent name place calibration" },
  { id: "act-custom-mode", title: "Create a custom mode", sub: "Modes · Your modes", page: "modes", subPage: "list", icon: WandSparkles, keywords: "new mode prompt custom instructions" },
  { id: "act-app-rules", title: "Pick a mode for an app", sub: "Modes · Apps and terminals", page: "modes", subPage: "apps", icon: WandSparkles, keywords: "app rule terminal wezterm chrome slack routing" },
  { id: "act-pane-rules", title: "Pick a mode for a terminal command", sub: "Modes · Inside terminal panes", page: "modes", subPage: "panes", icon: WandSparkles, keywords: "claude codex nvim tmux herdr pane command wsl" },
  { id: "act-voice", title: "Voice actions", sub: "Modes · Spoken commands", page: "modes", subPage: "voice", icon: WandSparkles, keywords: "plugins youtube spotify search pause commands" },
  { id: "act-groq", title: "Configure Groq API key", sub: "Privacy & cloud · Optional cloud tier", page: "privacy", icon: ShieldCheck, keywords: "cloud api key groq" },
  { id: "act-vram", title: "Idle graphics memory unload", sub: "Models · Advanced timing & memory", page: "models", icon: Cpu, keywords: "vram timeout memory free" },
];

export function QuickJump({
  open,
  onClose,
  onSelect,
}: {
  open: boolean;
  onClose: () => void;
  onSelect: (p: PageId, sub?: string) => void;
}) {
  const [query, setQuery] = useState("");
  const [idx, setIdx] = useState(0);
  const inputRef = useRef<HTMLInputElement>(null);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return ITEMS.slice(0, 11);
    return ITEMS.filter(
      (i) =>
        i.title.toLowerCase().includes(q) ||
        i.sub.toLowerCase().includes(q) ||
        i.keywords.includes(q),
    );
  }, [query]);

  useEffect(() => {
    if (open) {
      setQuery("");
      setIdx(0);
      requestAnimationFrame(() => inputRef.current?.focus());
    }
  }, [open]);

  useEffect(() => {
    if (idx >= filtered.length) setIdx(0);
  }, [filtered.length, idx]);

  if (!open) return null;

  const pick = (item: JumpItem) => {
    onSelect(item.page, item.subPage);
    onClose();
  };

  return (
    <div className="qj-backdrop" onMouseDown={onClose} role="dialog" aria-modal="true" aria-label="Quick jump">
      <div className="qj-dialog" onMouseDown={(e) => e.stopPropagation()}>
        <div className="qj-input-row">
          <Search className="size-4 shrink-0 text-subtle-foreground" />
          <input
            ref={inputRef}
            value={query}
            onChange={(e) => { setQuery(e.target.value); setIdx(0); }}
            onKeyDown={(e) => {
              if (e.key === "Escape") { e.preventDefault(); onClose(); }
              else if (e.key === "ArrowDown") { e.preventDefault(); setIdx((i) => (filtered.length ? (i + 1) % filtered.length : 0)); }
              else if (e.key === "ArrowUp") { e.preventDefault(); setIdx((i) => (filtered.length ? (i - 1 + filtered.length) % filtered.length : 0)); }
              else if (e.key === "Enter" && filtered[idx]) { e.preventDefault(); pick(filtered[idx]); }
            }}
            placeholder="Jump to a page or setting…"
            aria-label="Jump to a page or setting"
            className="qj-input"
          />
          <span className="key-chip">Esc</span>
        </div>
        <div className="qj-list">
          {filtered.length === 0 ? (
            <p className="px-4 py-6 text-center text-sm text-muted-foreground">No matching settings for “{query}”.</p>
          ) : (
            filtered.map((item, i) => {
              const Icon = item.icon;
              return (
                <button
                  key={item.id}
                  type="button"
                  className={cn("qj-item", i === idx && "qj-item-active")}
                  onMouseEnter={() => setIdx(i)}
                  onClick={() => pick(item)}
                >
                  <Icon className="size-[17px] shrink-0 text-muted-foreground" />
                  <span className="flex min-w-0 flex-1 flex-col text-left">
                    <span className="text-[13.5px] font-medium text-foreground">{item.title}</span>
                    <span className="truncate text-xs text-muted-foreground">{item.sub}</span>
                  </span>
                </button>
              );
            })
          )}
        </div>
      </div>
    </div>
  );
}
