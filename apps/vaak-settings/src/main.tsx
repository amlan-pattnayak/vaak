import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "./index.css";
import { App } from "./App";
import { applyAppearance, watchSystem } from "@/lib/appearance";
import { direction } from "@/lib/direction";
import { isTauri } from "@/data";
import { installHotkey } from "@/lib/sim";
import { installSidebarKey } from "@/lib/sidebar";
import { IconContext, type IconProps } from "@/components/icons";

document.documentElement.dataset.direction = direction;
applyAppearance();
watchSystem();
if (!isTauri) installHotkey();
installSidebarKey();

// Phosphor defaults to 1em and regular; vaak's icons are sized by their class, with 24 px as Lucide's old default,
// and are decorative (labels sit on their buttons), as Lucide's were.
const ICON_DEFAULTS: IconProps = { size: 24, weight: "regular", "aria-hidden": true };

createRoot(document.getElementById("root")!).render(
  <StrictMode><IconContext.Provider value={ICON_DEFAULTS}><App /></IconContext.Provider></StrictMode>,
);
