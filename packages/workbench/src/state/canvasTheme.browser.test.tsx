import type { CanvasTheme } from "@bidcad/engine-client";
import { type CANVAS_TOKENS, cssVar } from "@bidcad/ui-kit";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import "../../test/styles.ts";
import { workbenchEngine } from "../../test/engine.ts";
import { resetStorage, storedUi } from "../../test/helpers.ts";
import { BidCadWorkbench } from "../BidCadWorkbench.tsx";

beforeEach(() => resetStorage());

const root = () => {
  const el = document.querySelector<HTMLElement>(".bidcad-root:not(.bidcad-portal)");
  if (el === null) throw new Error("no workbench root");
  return el;
};

/** The colours the canvas was told to use, one entry per `settings.set` that carried a theme. */
function themes(engine: ReturnType<typeof workbenchEngine>): CanvasTheme[] {
  return engine
    .callsOf("settings.set")
    .map((c) => (c.params as { theme?: CanvasTheme }).theme)
    .filter((t): t is CanvasTheme => t !== undefined);
}

const token = (name: (typeof CANVAS_TOKENS)[number]) =>
  getComputedStyle(root()).getPropertyValue(cssVar(name)).trim();

describe("canvas theme", () => {
  it("is dark by default, whatever the system prefers, and the canvas is told so", async () => {
    const engine = workbenchEngine();
    render(<BidCadWorkbench locale="en" engine={() => engine} />);
    await waitFor(() => expect(themes(engine).length).toBeGreaterThan(0));
    expect(root().dataset.theme).toBe("dark");
    expect(themes(engine)[0]).toMatchObject({ background: token("canvas"), crosshair: token("crosshair") });
    expect(themes(engine)[0]?.background).toMatch(/^#[0-9a-f]{6}$/i);
  });

  it("sends every colour the renderer draws with, from the design tokens", async () => {
    const engine = workbenchEngine();
    render(<BidCadWorkbench locale="en" theme="dark" engine={() => engine} />);
    await waitFor(() => expect(themes(engine).length).toBeGreaterThan(0));
    expect(themes(engine)[0]).toEqual({
      background: token("canvas"),
      gridMinor: token("grid-minor"),
      gridMajor: token("grid-major"),
      axisX: token("axis-x"),
      axisY: token("axis-y"),
      selection: token("selection"),
      hover: token("hover"),
      grip: token("grip"),
      gripHot: token("grip-hot"),
      snap: token("snap"),
      crosshair: token("crosshair"),
    });
    for (const value of Object.values(themes(engine)[0] ?? {})) expect(value).not.toBe("");
  });

  it("sends the light colours when the theme switches, and the dark ones again when it switches back", async () => {
    const engine = workbenchEngine();
    render(<BidCadWorkbench locale="en" engine={() => engine} />);
    await waitFor(() => expect(themes(engine).length).toBe(1));
    const dark = themes(engine)[0];
    await userEvent.click(screen.getByRole("button", { name: "Switch to light theme" }));
    await waitFor(() => expect(themes(engine).length).toBe(2));
    const light = themes(engine)[1];
    expect(root().dataset.theme).toBe("light");
    expect(light?.background).toBe(token("canvas"));
    expect(light?.background).not.toBe(dark?.background);
    expect(light?.crosshair).not.toBe(dark?.crosshair);
    expect(storedUi()?.state.theme).toBe("light");
    await userEvent.click(screen.getByRole("button", { name: "Switch to dark theme" }));
    await waitFor(() => expect(themes(engine).length).toBe(3));
    expect(themes(engine)[2]).toEqual(dark);
  });

  it("sends nothing new when nothing about the theme changed", async () => {
    const engine = workbenchEngine();
    render(<BidCadWorkbench locale="en" engine={() => engine} />);
    await waitFor(() => expect(themes(engine).length).toBe(1));
    engine.pushDelta({ selection: ["1"] });
    await userEvent.click(screen.getByRole("button", { name: "Change language" }));
    expect(themes(engine)).toHaveLength(1);
  });

  it("sends the colours again to an engine that restarted", async () => {
    const engine = workbenchEngine();
    render(<BidCadWorkbench locale="en" engine={() => engine} />);
    await waitFor(() => expect(themes(engine).length).toBe(1));
    engine.emitCrash({ reason: "trap", message: "boom", respawning: true } as never);
    await waitFor(() => expect(screen.getByTestId("canvas-host").dataset.engine).toBe("recovering"));
    engine.emitRecovered({ replayed: 0, skipped: [], needsCanvas: false } as never);
    await waitFor(() => expect(themes(engine).length).toBe(2));
  });
});
