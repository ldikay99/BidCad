import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { App } from "./app/App.tsx";
import { startThemeSync } from "./state/theme.ts";
import "./styles/app.css";

const container = document.getElementById("root");
if (container === null) throw new Error("Missing #root element");

// Apply the stored theme before the first paint of the React tree.
startThemeSync();

createRoot(container).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
