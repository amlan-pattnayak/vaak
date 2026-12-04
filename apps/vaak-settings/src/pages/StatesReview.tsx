// Review sheet (mock-up only, ?view=states): the unhappy states side by side, each a whole window in its own scenario,
// drawn at half size. Each frame has its own mock vaak (BridgeContext), so nothing is faked per page.
import { useEffect, useMemo } from "react";
import { BridgeContext, createMockBridge, SCENARIOS, type Scenario } from "@/data";
import { Shell, type PageId } from "@/components/shell";
import { Home } from "@/pages/Home";
import { Input } from "@/pages/Input";
import { History } from "@/pages/History";

const q = new URLSearchParams(location.search);
const FW = Number(q.get("fw")) || 1000, FH = Number(q.get("fh")) || 680;

const FRAMES: { s: Scenario; page: PageId; open?: string }[] = [
  { s: "first-run", page: "home" },
  { s: "downloading", page: "home" },
  { s: "speech-stopped", page: "home" },
  { s: "no-gpu", page: "home" },
  { s: "vaak-off", page: "home" },
  { s: "mic-missing", page: "home" },
  { s: "mic-missing", page: "input" },
  { s: "vaak-off", page: "input" },
  { s: "first-run", page: "history" },
  { s: "history-off", page: "history" },
  { s: "long", page: "history", open: "d11" },
  { s: "ok", page: "home" },
];

function Frame({ s, page, open }: { s: Scenario; page: PageId; open?: string }) {
  const b = useMemo(() => createMockBridge(s), [s]);
  const noop = () => {};
  return (
    <figure className="flex flex-col gap-1.5">
      <figcaption className="text-xs font-medium text-muted-foreground">{SCENARIOS[s]} · {page} · {FW}×{FH}</figcaption>
      <div className="review-frame" style={{ width: FW / 2, height: FH / 2 }}>
        <div style={{ width: FW, height: FH, zoom: 0.5 }}>
          <BridgeContext.Provider value={b}>
            <Shell page={page} onPage={noop}>
              {page === "home" ? <Home go={noop} /> : page === "input" ? <Input /> : <History go={noop} initialOpen={open} />}
            </Shell>
          </BridgeContext.Provider>
        </div>
      </div>
    </figure>
  );
}

export function StatesReview() {
  // the sheet scrolls as a page (the app itself never does), so a full-page screenshot sees every frame
  useEffect(() => { document.body.style.overflow = "auto"; document.getElementById("root")!.style.height = "auto"; }, []);
  return (
    <div className="min-h-dvh bg-background p-8 text-foreground">
      <h1 className="mb-1 text-xl font-semibold">vaak settings · unhappy states</h1>
      <p className="mb-6 text-sm text-muted-foreground">Each frame is the whole window at half size, in its own scenario. Open one full size with ?s=&lt;scenario&gt;.</p>
      <div className="grid grid-cols-2 gap-x-8 gap-y-6" style={{ width: FW + 40 }}>
        {FRAMES.map((f, i) => <Frame key={i} {...f} />)}
      </div>
    </div>
  );
}
