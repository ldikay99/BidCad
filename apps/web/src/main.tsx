import "@bidcad/workbench/style.css";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { Shell } from "./app/Shell.tsx";
import { browserEnvironment, pwa } from "./pwa/pwa.ts";
import "./styles/shell.css";

const container = document.getElementById("root");
if (container === null) throw new Error("Missing #root element");

// Offline support, the install offer and the files the installed app was launched with. The embeddable
// workbench never does this; only the standalone shell does.
void pwa.start(browserEnvironment());

createRoot(container).render(
  <StrictMode>
    <Shell pathname={location.pathname} />
  </StrictMode>,
);
