import { afterEach, describe, expect, it } from "vitest";
import { readCanvasTheme } from "./canvasTheme.ts";

const made: HTMLElement[] = [];
afterEach(() => {
  for (const el of made.splice(0)) el.remove();
});

function element(style: string): HTMLElement {
  const el = document.createElement("div");
  el.setAttribute("style", style);
  document.body.append(el);
  made.push(el);
  return el;
}

describe("optional canvas colours", () => {
  it("are sent when the theme defines them", () => {
    const theme = readCanvasTheme(
      element(
        "--bc-canvas: #101820; --bc-paper: #fefefe; --bc-paper-surround: #404040; --bc-window-stroke: #0000ff; --bc-crossing-stroke: #00ff00; --bc-grip-hover: #ff00ff",
      ),
    );
    expect(theme.background).toBe("#101820");
    expect(theme).toMatchObject({
      paper: "#fefefe",
      paperSurround: "#404040",
      windowStroke: "#0000ff",
      crossingStroke: "#00ff00",
      gripHover: "#ff00ff",
    });
  });

  it("are left out when it does not, so the renderer keeps its own", () => {
    const theme = readCanvasTheme(element("--bc-canvas: #101820"));
    for (const key of ["paper", "paperSurround", "windowStroke", "crossingStroke", "gripHover"]) {
      expect(key in theme, key).toBe(false);
    }
  });
});
