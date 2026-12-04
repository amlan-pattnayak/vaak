import { createContext, useContext } from "react";
import { createMockBridge, SCENARIOS, type Scenario } from "./mock";
import { createTauriBridge } from "./tauri";
import type { Bridge } from "./bridge";
export * from "./bridge";
export { SCENARIOS, type Scenario };

export const isTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

const q = new URLSearchParams(location.search).get("s") as Scenario | null;
export const scenario: Scenario = q && q in SCENARIOS ? q : "ok";
export const bridge: Bridge = isTauri ? createTauriBridge() : createMockBridge(scenario);

export const BridgeContext = createContext<Bridge>(bridge);
export const useBridge = () => useContext(BridgeContext);
export { createMockBridge };
