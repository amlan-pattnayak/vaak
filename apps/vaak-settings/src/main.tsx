import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "./index.css";
import { App } from "./App";
import { applyAppearance, watchSystem } from "@/lib/appearance";
import { direction } from "@/lib/direction";
import { isTauri } from "@/data";
import { installHotkey } from "@/lib/sim";
import { installSidebarKey } from "@/lib/sidebar";

document.documentElement.dataset.direction = direction;
applyAppearance();
watchSystem();
if (!isTauri) installHotkey();
installSidebarKey();

createRoot(document.getElementById("root")!).render(<StrictMode><App /></StrictMode>);
