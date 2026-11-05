// Hatch and Gradient on a fake engine: what the dialog reads, how a boundary is picked on the drawing, and the
// exact commands OK sends (hatch, gradient, hatchedit) with the draw order and the remembered settings.
import type { FakeEngine } from "@bidcad/engine-client/testing";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import "../../../../test/styles.ts";
import {
  BATCH_B_REGISTRY,
  batchWrites,
  clickCanvas,
  closed,
  openFromMenu,
  serveCursor,
} from "../../../../test/batchb.ts";
import { serveCommands } from "../../../../test/dialogs.ts";
import { workbenchEngine } from "../../../../test/engine.ts";
import { findDialog, pickerLoaded, resetStorage } from "../../../../test/helpers.ts";
import { renderWithEngine } from "../../../../test/render.tsx";

beforeEach(() => resetStorage());

const PATTERNS = {
  standard: [
    { name: "SOLID", description: "Solid fill" },
    {
      name: "ANSI31",
      description: "Iron, brick, stone masonry",
      lines: [{ angle: 45, origin: [0, 0], delta: [0, 0.125], dashes: [] }],
    },
    {
      name: "BRICK",
      description: "Brick",
      lines: [{ angle: 0, origin: [0, 0], delta: [0, 0.25], dashes: [] }],
    },
  ],
  user: [],
};

async function start(
  handlers: Parameters<typeof serveCommands>[1] = {},
  configure: (e: FakeEngine) => void = () => undefined,
  selection: string[] = [],
) {
  const engine = workbenchEngine({ commands: BATCH_B_REGISTRY });
  serveCommands(engine, { "hatch.patterns": () => PATTERNS, ...handlers });
  configure(engine);
  const view = await renderWithEngine(engine);
  if (selection.length > 0) engine.pushDelta({ selection });
  await waitFor(() => expect(view.engine.callsOf("registry.commands").length).toBeGreaterThan(0));
  return { ...view, engine };
}

const ok = (dialog: HTMLElement) => userEvent.click(within(dialog).getByRole("button", { name: "OK" }));

describe("Hatch and Gradient", () => {
  it("opens from the Draw menu with the pattern library and the drawing's settings, and OK waits for a boundary", async () => {
    const { engine } = await start({}, () => undefined);
    const dialog = await openFromMenu(["Draw", "Hatch..."], "Hatch and Gradient");
    expect(engine.callsOf("cmd.start")).toEqual([]);
    const patterns = within(dialog).getByRole("radiogroup", { name: "Hatch patterns" });
    expect(
      within(patterns)
        .getAllByRole("radio")
        .map((r) => r.getAttribute("aria-label")),
    ).toEqual(["SOLID", "ANSI31", "BRICK"]);
    expect(within(patterns).getByRole("radio", { name: "ANSI31" }).getAttribute("aria-checked")).toBe("true");
    expect(within(dialog).getByText(/Iron, brick, stone masonry/)).toBeTruthy();
    expect(within(dialog).getByRole("button", { name: "OK" })).toHaveProperty("disabled", true);
    expect(within(dialog).getByRole("button", { name: "Preview" })).toHaveProperty("disabled", true);
  });

  it("draws each swatch from the engine's definition of the pattern", async () => {
    await start();
    const dialog = await openFromMenu(["Draw", "Hatch..."], "Hatch and Gradient");
    const swatch = (name: string) =>
      within(dialog).getByRole("radio", { name }).querySelector("svg") as SVGElement;
    expect(swatch("SOLID").querySelector("rect")).not.toBeNull();
    // ANSI31 is one family of 45 degree lines, BRICK one of horizontal ones.
    const diagonal = [...swatch("ANSI31").querySelectorAll("line")];
    expect(diagonal.length).toBeGreaterThan(5);
    for (const l of diagonal) {
      const dx = Number(l.getAttribute("x2")) - Number(l.getAttribute("x1"));
      const dy = Number(l.getAttribute("y2")) - Number(l.getAttribute("y1"));
      expect(Math.abs(dx - dy)).toBeLessThan(1e-6);
    }
    const horizontal = [...swatch("BRICK").querySelectorAll("line")];
    expect(horizontal.length).toBeGreaterThan(5);
    for (const l of horizontal) expect(l.getAttribute("y1")).toBe(l.getAttribute("y2"));
  });

  it("names a pattern the engine gave no definition of in full, cut with an ellipsis where it does not fit (QA1-018)", async () => {
    await start({
      "hatch.patterns": () => ({ standard: ["SOLID", "AR-CONC", "ANSI31", "ANSI32"], user: [] }),
    });
    const dialog = await openFromMenu(["Draw", "Hatch..."], "Hatch and Gradient");
    const tile = (name: string) => within(dialog).getByRole("radio", { name });
    // The whole name is in the tile, so eight "ANSI3" tiles can no longer look alike.
    expect(tile("AR-CONC").textContent).toBe("AR-CONC");
    expect(tile("ANSI31").textContent).toBe("ANSI31");
    expect(tile("ANSI32").textContent).toBe("ANSI32");
    const label = tile("AR-CONC").querySelector('[data-testid="pattern-name"] > span') as HTMLElement;
    expect(getComputedStyle(label).textOverflow).toBe("ellipsis");
  });

  it("picks an internal point on the drawing, then OK sends hatch with the chosen pattern, scale and angle", async () => {
    const { engine } = await start(
      {
        hatchpick: () => ({ points: [[5, 5]], handles: [] }),
        hatch: () => ({ handle: "40", handles: ["40"] }),
        setvar: () => null,
      },
      (e) => serveCursor(e, 5, 5),
    );
    const dialog = await openFromMenu(["Draw", "Hatch..."], "Hatch and Gradient");
    await userEvent.click(within(dialog).getByRole("radio", { name: "BRICK" }));
    const scale = within(dialog).getByRole("textbox", { name: "Scale" });
    await userEvent.clear(scale);
    await userEvent.type(scale, "2");
    const angle = within(dialog).getByRole("textbox", { name: "Angle" });
    await userEvent.clear(angle);
    await userEvent.type(angle, "45");
    await userEvent.click(within(dialog).getByRole("button", { name: "Pick points" }));
    // The dialog gives way to the pick bar; a click on the drawing is the point.
    const bar = await screen.findByRole("region", { name: "Pick in the drawing" });
    expect(screen.queryByRole("dialog")).toBeNull();
    clickCanvas();
    await waitFor(() => expect(within(bar).getByText("1 point picked")).toBeTruthy());
    await userEvent.click(within(bar).getByRole("button", { name: "Done" }));
    const back = await findDialog("Hatch and Gradient");
    expect(within(back).getByText("1 point and 0 objects")).toBeTruthy();
    await ok(back);
    await closed();
    expect(batchWrites(engine)).toEqual([
      { id: "hatchpick", params: { points: [[5, 5]] } },
      {
        id: "hatch",
        params: {
          points: [[5, 5]],
          associative: true,
          separate: false,
          style: "normal",
          originMode: "current",
          pattern: "BRICK",
          scale: 2,
          angle: 45,
        },
      },
      { id: "setvar", params: { name: "HPNAME", value: "BRICK" } },
      { id: "setvar", params: { name: "HPSCALE", value: 2 } },
      { id: "setvar", params: { name: "HPANG", value: 45 } },
    ]);
  });

  it("shows why a point was refused and keeps the ones that were taken", async () => {
    let n = 0;
    const { engine } = await start(
      {
        hatchpick: () => {
          n += 1;
          return n === 1 ? { refuse: "no closed boundary around [5, 5]" } : { points: [[5, 5]], handles: [] };
        },
      },
      (e) => serveCursor(e, 5, 5),
    );
    const dialog = await openFromMenu(["Draw", "Hatch..."], "Hatch and Gradient");
    await userEvent.click(within(dialog).getByRole("button", { name: "Pick points" }));
    const bar = await screen.findByRole("region", { name: "Pick in the drawing" });
    clickCanvas();
    expect((await within(bar).findByRole("alert")).textContent).toContain("no closed boundary");
    expect(within(bar).getByRole("button", { name: "Done" })).toHaveProperty("disabled", true);
    clickCanvas();
    await waitFor(() => expect(within(bar).getByText("1 point picked")).toBeTruthy());
    expect(within(bar).queryByRole("alert")).toBeNull();
    expect(batchWrites(engine).map((c) => c.id)).toEqual(["hatchpick", "hatchpick"]);
  });

  it("Escape in the pick bar returns to the dialog without a boundary", async () => {
    const { engine } = await start();
    const dialog = await openFromMenu(["Draw", "Hatch..."], "Hatch and Gradient");
    await userEvent.click(within(dialog).getByRole("button", { name: "Select objects" }));
    await screen.findByRole("region", { name: "Pick in the drawing" });
    await userEvent.keyboard("{Escape}");
    const back = await findDialog("Hatch and Gradient");
    expect(within(back).getByRole("button", { name: "OK" })).toHaveProperty("disabled", true);
    expect(batchWrites(engine)).toEqual([]);
  });

  it("takes the selected objects as the boundary and sends them as handles with the draw order", async () => {
    const { engine } = await start({
      hatch: () => ({ handle: "41", handles: ["41"] }),
      draworder: () => ({ moved: 1 }),
      setvar: () => null,
    });
    const dialog = await openFromMenu(["Draw", "Hatch..."], "Hatch and Gradient");
    await userEvent.click(within(dialog).getByRole("button", { name: "Select objects" }));
    await screen.findByRole("region", { name: "Pick in the drawing" });
    engine.pushDelta({ selection: ["2A", "2B"] });
    await waitFor(() => expect(screen.getByRole("button", { name: "Done" })).toBeTruthy());
    await userEvent.keyboard("{Enter}");
    const back = await findDialog("Hatch and Gradient");
    expect(within(back).getByText("0 points and 2 objects")).toBeTruthy();
    await userEvent.click(within(back).getByRole("combobox", { name: "Draw order" }));
    await userEvent.click(await screen.findByRole("option", { name: "Bring to front" }));
    await userEvent.click(within(back).getByRole("checkbox", { name: "Create separate hatches" }));
    await ok(back);
    await closed();
    const sent = batchWrites(engine);
    expect(sent[0]).toEqual({
      id: "hatch",
      params: {
        handles: ["2A", "2B"],
        associative: true,
        separate: true,
        style: "normal",
        originMode: "current",
        pattern: "ANSI31",
        scale: 1,
        angle: 0,
      },
    });
    expect(sent[1]).toEqual({ id: "draworder", params: { handles: ["41"], order: "front" } });
  });

  it("the Gradient command opens on the Gradient tab and sends gradient with the colours", async () => {
    const { engine } = await start({ gradient: () => ({ handle: "42", handles: ["42"] }) });
    const dialog = await openFromMenu(["Draw", "Gradient..."], "Hatch and Gradient");
    expect(within(dialog).getByRole("tab", { name: "Gradient" }).getAttribute("aria-selected")).toBe("true");
    await userEvent.click(within(dialog).getByRole("radio", { name: "Spherical" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Red to yellow" }));
    await userEvent.click(within(dialog).getByRole("checkbox", { name: "Invert colors" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Select objects" }));
    await screen.findByRole("region", { name: "Pick in the drawing" });
    engine.pushDelta({ selection: ["2C"] });
    await waitFor(() => expect(engine.callsOf("cmd.start")).toEqual([]));
    await userEvent.click(screen.getByRole("button", { name: "Done" }));
    const back = await findDialog("Hatch and Gradient");
    await ok(back);
    await closed();
    expect(batchWrites(engine)).toEqual([
      {
        id: "gradient",
        params: {
          handles: ["2C"],
          associative: true,
          separate: false,
          style: "normal",
          originMode: "current",
          name: "INVSPHERICAL",
          color1: "1",
          color2: "2",
          angle: 0,
          centered: true,
        },
      },
    ]);
  });

  it("the two gradient colours are swatches that open the colour picker and go into the gradient command", async () => {
    const { engine } = await start({ gradient: () => ({ handle: "42", handles: ["42"] }) });
    const dialog = await openFromMenu(["Draw", "Gradient..."], "Hatch and Gradient");
    const second = within(dialog).getByRole("button", { name: "Color 2: Index 7, White" });
    await userEvent.click(second);
    const picker = await pickerLoaded(await screen.findByRole("dialog", { name: "Color 2" }));
    // A gradient colour is a real colour: ByLayer and ByBlock are not offered.
    expect(within(picker).queryByRole("button", { name: "ByLayer" })).toBeNull();
    await userEvent.click(within(picker).getByRole("gridcell", { name: "Index 3, Green" }));
    await waitFor(() =>
      expect(within(dialog).getByRole("button", { name: "Color 2: Index 3, Green" })).toBeTruthy(),
    );
    await userEvent.click(within(dialog).getByRole("button", { name: "Select objects" }));
    await screen.findByRole("region", { name: "Pick in the drawing" });
    engine.pushDelta({ selection: ["2C"] });
    await userEvent.click(screen.getByRole("button", { name: "Done" }));
    await ok(await findDialog("Hatch and Gradient"));
    await closed();
    expect(batchWrites(engine)[0]).toMatchObject({ id: "gradient", params: { color1: "5", color2: "3" } });
  });

  it("previews the hatch in the drawing: Back takes it away with undo, Accept keeps it", async () => {
    const { engine } = await start(
      { hatch: () => ({ handle: "43", handles: ["43"] }), u: () => null, setvar: () => null },
      (e) => serveCursor(e, 5, 5),
    );
    const dialog = await openFromMenu(["Draw", "Hatch..."], "Hatch and Gradient");
    await userEvent.click(within(dialog).getByRole("button", { name: "Select objects" }));
    await screen.findByRole("region", { name: "Pick in the drawing" });
    engine.pushDelta({ selection: ["2A"] });
    await userEvent.click(screen.getByRole("button", { name: "Done" }));
    const back = await findDialog("Hatch and Gradient");
    await userEvent.click(within(back).getByRole("button", { name: "Preview" }));
    const bar = await screen.findByRole("region", { name: "Pick in the drawing" });
    await userEvent.click(within(bar).getByRole("button", { name: "Back" }));
    await findDialog("Hatch and Gradient");
    expect(batchWrites(engine).map((c) => c.id)).toEqual(["hatch", "u"]);

    await userEvent.click(screen.getByRole("button", { name: "Preview" }));
    await userEvent.click(await screen.findByRole("button", { name: "Accept" }));
    await closed();
    expect(batchWrites(engine).map((c) => c.id)).toEqual([
      "hatch",
      "u",
      "hatch",
      "setvar",
      "setvar",
      "setvar",
    ]);
  });

  it("shows the engine's refusal and stays open", async () => {
    const { engine } = await start({ hatch: () => ({ refuse: "Valid hatch boundary not found." }) });
    const dialog = await openFromMenu(["Draw", "Hatch..."], "Hatch and Gradient");
    await userEvent.click(within(dialog).getByRole("button", { name: "Select objects" }));
    await screen.findByRole("region", { name: "Pick in the drawing" });
    engine.pushDelta({ selection: ["2A"] });
    await userEvent.click(screen.getByRole("button", { name: "Done" }));
    const back = await findDialog("Hatch and Gradient");
    await ok(back);
    expect((await screen.findByRole("alert")).textContent).toBe("Valid hatch boundary not found.");
    expect(screen.getByRole("dialog", { name: "Hatch and Gradient" })).toBeTruthy();
  });
});

describe("Hatch Edit", () => {
  const HATCH = {
    count: 1,
    objects: [
      {
        handle: "50",
        type: "Hatch",
        geometry: {
          pattern: "ANSI31",
          solid: false,
          scale: 1,
          angle: 0,
          associative: true,
          style: 0,
          gradient: null,
        },
      },
    ],
  };

  it("opens on the selected hatch and sends only what changed to hatchedit", async () => {
    const { engine } = await start({ properties: () => HATCH, hatchedit: () => ({ edited: 1 }) }, undefined, [
      "50",
    ]);
    const dialog = await openFromMenu(["Modify", "Object", "Hatch..."], "Hatch Edit");
    expect(within(dialog).getByText("1 hatch selected")).toBeTruthy();
    expect(within(dialog).getByRole("button", { name: "OK" })).toHaveProperty("disabled", false);
    await userEvent.click(within(dialog).getByRole("radio", { name: "BRICK" }));
    const scale = within(dialog).getByRole("textbox", { name: "Scale" });
    await userEvent.clear(scale);
    await userEvent.type(scale, "3");
    await ok(dialog);
    await closed();
    expect(batchWrites(engine)).toEqual([
      { id: "hatchedit", params: { handles: ["50"], pattern: "BRICK", scale: 3 } },
    ]);
  });

  it("does nothing on OK when nothing was edited", async () => {
    const { engine } = await start({ properties: () => HATCH, hatchedit: () => null }, undefined, ["50"]);
    const dialog = await openFromMenu(["Modify", "Object", "Hatch..."], "Hatch Edit");
    await ok(dialog);
    await closed();
    expect(batchWrites(engine)).toEqual([]);
  });

  it("asks for a hatch to edit when none is selected", async () => {
    await start({ properties: () => ({ count: 0, objects: [] }) });
    const dialog = await openFromMenu(["Modify", "Object", "Hatch..."], "Hatch Edit");
    expect(within(dialog).getByText("0 hatches selected")).toBeTruthy();
    expect(within(dialog).getByRole("button", { name: "OK" })).toHaveProperty("disabled", true);
    expect(within(dialog).getByRole("button", { name: "Select hatches" })).toBeTruthy();
  });
});
