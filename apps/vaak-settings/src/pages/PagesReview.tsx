// Review sheet (mock-up only, ?view=pages): each settings page at its full length, at half size, in its own mock vaak,
// so one screenshot shows everything below the fold too. The sidebar is left out: it doesn't change between pages.
import { useMemo } from "react";
import { BridgeContext, createMockBridge, SCENARIOS, type Scenario } from "@/data";
import { TooltipProvider } from "@/components/ui/tooltip";
import { PageView } from "@/App";
import type { PageId } from "@/components/shell";
import { useEffect } from "react";

const FRAMES: { s: Scenario; page: PageId }[] = [
  { s: "ok", page: "modes" }, { s: "ok", page: "dictionary" }, { s: "ok", page: "models" },
  { s: "ok", page: "privacy" }, { s: "ok", page: "appearance" }, { s: "ok", page: "diagnostics" },
  { s: "wsl-off", page: "modes" }, { s: "no-gpu", page: "models" }, { s: "speech-stopped", page: "diagnostics" },
];

function Frame({ s, page }: { s: Scenario; page: PageId }) {
  const b = useMemo(() => createMockBridge(s), [s]);
  return (
    <figure className="flex flex-col gap-1.5">
      <figcaption className="text-xs font-medium text-muted-foreground">{page} · {SCENARIOS[s]}</figcaption>
      <div className="review-frame" style={{ width: 390 }}>
        <div style={{ width: 780, zoom: 0.5 }} className="bg-background">
          <BridgeContext.Provider value={b}>
            <div className="page-col">{<PageView page={page} go={() => {}} />}</div>
          </BridgeContext.Provider>
        </div>
      </div>
    </figure>
  );
}

export function PagesReview() {
  useEffect(() => { document.body.style.overflow = "auto"; document.getElementById("root")!.style.height = "auto"; }, []);
  return (
    <TooltipProvider>
      <div className="min-h-dvh bg-background p-8 text-foreground">
        <h1 className="mb-6 text-xl font-semibold">vaak settings · the pages</h1>
        <div className="grid grid-cols-3 items-start gap-x-6 gap-y-8" style={{ width: 390 * 3 + 48 }}>
          {FRAMES.map((f, i) => <Frame key={i} {...f} />)}
        </div>
      </div>
    </TooltipProvider>
  );
}
