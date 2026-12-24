import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "@fontsource-variable/inter";
import "@fontsource-variable/jetbrains-mono";
import { APP_META } from "./app.meta";
import App from "./App";
import "./index.css";
import { applyThemeAttr, readCachedThemeMode, resolveTheme } from "./shell";

// Apply initial theme before first paint to prevent light/dark flash
applyThemeAttr(
  resolveTheme(readCachedThemeMode(), APP_META.surfacePreset),
  APP_META.surfacePreset
);

const rootEl = document.getElementById("root");
if (!rootEl) {
  throw new Error("Root element #root not found");
}

createRoot(rootEl).render(
  <StrictMode>
    <App />
  </StrictMode>
);
