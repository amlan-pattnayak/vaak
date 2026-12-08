import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "./index.css";
import { App } from "./App";
import { IconContext, type IconProps } from "./components/icons";

// Phosphor defaults to 1em and regular; icons here are sized by class, 24 px otherwise (Lucide's old default),
// and are decorative, as Lucide's were.
const ICON_DEFAULTS: IconProps = { size: 24, weight: "regular", "aria-hidden": true };

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <IconContext.Provider value={ICON_DEFAULTS}>
      <App />
    </IconContext.Provider>
  </StrictMode>
);
