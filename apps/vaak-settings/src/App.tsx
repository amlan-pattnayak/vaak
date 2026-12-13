import { useEffect, useState } from "react";
import { TooltipProvider } from "@/components/ui/tooltip";
import { AnswerPopup, type AnswerData } from "@/components/answer-popup";
import { FirstRunWelcome } from "@/components/first-run-welcome";
import { PAGES, Shell, type PageId } from "@/components/shell";
import { Home } from "@/pages/Home";
import { Input } from "@/pages/Input";
import { History } from "@/pages/History";
import { Modes } from "@/pages/Modes";
import { Dictionary } from "@/pages/Dictionary";
import { Models } from "@/pages/Models";
import { Privacy } from "@/pages/Privacy";
import { Appearance } from "@/pages/Appearance";
import { Diagnostics } from "@/pages/Diagnostics";
import { Help } from "@/pages/Help";
import { About } from "@/pages/About";
import { PagesReview } from "@/pages/PagesReview";
import { PillReview } from "@/pages/PillReview";
import { MeterReview } from "@/pages/MeterReview";
import { StatesReview } from "@/pages/StatesReview";
import { invoke } from "@tauri-apps/api/core";
import { view } from "@/lib/direction";
import { isTauri, SCENARIOS, scenario, type Scenario } from "@/data";
import { useLoad } from "@/lib/use";

const WELCOME_DISMISSED_KEY = "vaak:welcome-dismissed";

/** #/page or #/page/sub (a page's own sub-page, such as #/modes/apps). */
type Route = { page: PageId; sub?: string };
const fromHash = (): Route => {
  const [page, sub] = location.hash.slice(2).split("/");
  return PAGES.some((p) => p.id === page) ? { page: page as PageId, sub: sub || undefined } : { page: "home" };
};

/** Mock-up only: switch scenario (reloads with ?s=). Hidden in Tauri and with ?dock=0. */
function ScenarioDock() {
  if (isTauri || new URLSearchParams(location.search).get("dock") === "0") return null;
  const pick = (s: Scenario) => { const q = new URLSearchParams(location.search); q.set("s", s); location.search = q.toString(); };
  return (
    <label className="scenario-dock">
      <span>Mock-up scenario</span>
      <select value={scenario} onChange={(e) => pick(e.target.value as Scenario)}>
        {(Object.keys(SCENARIOS) as Scenario[]).map((s) => <option key={s} value={s}>{SCENARIOS[s]}</option>)}
      </select>
    </label>
  );
}

export function PageView({ page, sub, go, historyOpen, onReplayWelcome }: { page: PageId; sub?: string; go: (p: PageId, sub?: string) => void; historyOpen?: string; onReplayWelcome?: () => void }) {
  switch (page) {
    case "home": return <Home go={go} />;
    case "history": return <History go={go} initialOpen={historyOpen} />;
    case "modes": return <Modes sub={sub} go={go} />;
    case "dictionary": return <Dictionary />;
    case "input": return <Input />;
    case "models": return <Models sub={sub} go={go} />;
    case "privacy": return <Privacy sub={sub} go={go} />;
    case "appearance": return <Appearance />;
    case "diagnostics": return <Diagnostics />;
    case "help": return <Help go={go} onReplayWelcome={onReplayWelcome ?? (() => {})} />;
    case "about": return <About sub={sub} go={go} onReplayWelcome={onReplayWelcome ?? (() => {})} />;
  }
}

export function App() {
  const [{ page, sub }, setRoute] = useState<Route>(fromHash);
  const [answer, setAnswer] = useState<AnswerData | null | undefined>(isTauri ? undefined : null);
  const [status] = useLoad((x) => x.status());
  const [models] = useLoad((x) => x.models());
  const [privacy] = useLoad((x) => x.privacy());
  const forceWelcome = new URLSearchParams(location.search).get("welcome") === "1";
  const [welcomeDismissed, setWelcomeDismissed] = useState(() => {
    if (forceWelcome) return false;
    try { return localStorage.getItem(WELCOME_DISMISSED_KEY) === "1"; } catch { return false; }
  });
  // Latch first-run welcome open once triggered so downloading a model doesn't unmount the tour mid-flow.
  const [welcomeActive, setWelcomeActive] = useState(forceWelcome);

  useEffect(() => { const f = () => setRoute(fromHash()); window.addEventListener("hashchange", f); return () => window.removeEventListener("hashchange", f); }, []);
  useEffect(() => {
    if (isTauri) {
      invoke<AnswerData | null>("get_answer_popup")
        .then((res) => setAnswer(res ?? null))
        .catch(() => setAnswer(null))
        .finally(() => {
          requestAnimationFrame(() => { invoke("show_window").catch(() => {}); });
        });
    }
  }, []);

  useEffect(() => {
    if (welcomeDismissed || welcomeActive || !models || !privacy) return;
    const anyLocalReady = models.speech.options.some((o) => o.state === "ready");
    const anyCloudStt =
      (models.speech.provider !== "local" && models.speech.provider !== "") ||
      privacy.providers.some((p) => p.enabled && p.supportsStt);
    if (!anyLocalReady && !anyCloudStt) {
      setWelcomeActive(true);
    }
  }, [models, privacy, welcomeDismissed, welcomeActive]);

  const dismissWelcome = () => {
    setWelcomeDismissed(true);
    setWelcomeActive(false);
    try { localStorage.setItem(WELCOME_DISMISSED_KEY, "1"); } catch { /* ignore */ }
  };

  const go = (p: PageId, s?: string) => { location.hash = s ? `/${p}/${s}` : `/${p}`; };
  if (answer === undefined) return null;
  if (answer) return <AnswerPopup data={answer} />;
  if (view === "pill") return <PillReview />;
  if (view === "meter") return <MeterReview />;
  if (view === "states") return <StatesReview />;
  if (view === "pages") return <PagesReview />;
  if (welcomeActive && status && models) {
    return (
      <TooltipProvider>
        <FirstRunWelcome
          status={status}
          models={models}
          onDone={dismissWelcome}
          onOpenProviders={(p, s) => {
            dismissWelcome();
            go(p, s);
          }}
        />
        <ScenarioDock />
      </TooltipProvider>
    );
  }
  return (
    <TooltipProvider>
      <Shell page={page} route={`${page}/${sub ?? ""}`} onPage={go}>
        <div key={`${page}/${sub ?? ""}`} className="page-enter">
          <PageView page={page} sub={sub} go={go} historyOpen={scenario === "long" ? "d11" : "d8"} onReplayWelcome={() => setWelcomeActive(true)} />
        </div>
      </Shell>
      <ScenarioDock />
    </TooltipProvider>
  );
}
