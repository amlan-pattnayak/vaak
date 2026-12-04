import { createContext, useContext } from "react";
import { createMockBridge, SCENARIOS, type Scenario } from "./mock";
import type { Bridge } from "./bridge";
export * from "./bridge";
export { SCENARIOS, type Scenario };

// Mock-up only: the scenario comes from ?s= (default "ok"). The shipped app provides the Tauri-backed bridge here.
const q = new URLSearchParams(location.search).get("s") as Scenario | null;
export const scenario: Scenario = q && q in SCENARIOS ? q : "ok";
export const bridge: Bridge = createMockBridge(scenario);

export const BridgeContext = createContext<Bridge>(bridge);
export const useBridge = () => useContext(BridgeContext);
export { createMockBridge };
