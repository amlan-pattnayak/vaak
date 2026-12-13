import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "./index.css";
import { InstallerApp } from "./installer/InstallerApp";
import { applyAppearance, watchSystem } from "@/lib/appearance";
import { IconContext, type IconProps } from "@/components/icons";

document.documentElement.dataset.direction = "tally";
applyAppearance();
watchSystem();

const ICON_DEFAULTS: IconProps = { size: 24, weight: "regular", "aria-hidden": true };

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <IconContext.Provider value={ICON_DEFAULTS}>
      <InstallerApp />
    </IconContext.Provider>
  </StrictMode>,
);
