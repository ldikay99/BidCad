import { act, fireEvent, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import "../../../test/styles.ts";
import { doc, IDLE, prompt, workbenchEngine } from "../../../test/engine.ts";
import { resetStorage } from "../../../test/helpers.ts";
import { paramsOf, renderWithEngine } from "../../../test/render.tsx";

beforeEach(() => resetStorage());

const canvas = () => document.getElementById("bc-canvas") as HTMLCanvasElement;

describe("canvas host", () => {
  it("transfers the canvas to the engine once and reports the size with the pixel ratio", async () => {
    const { engine } = await renderWithEngine();
    expect(engine.canvases).toHaveLength(1);
    await waitFor(() => expect(engine.callsOf("input.resize").length).toBeGreaterThan(0));
    const size = paramsOf(engine, "input.resize").at(-1) as { width: number; height: number; dpr: number };
    expect(size.width).toBeGreaterThan(0);
    expect(size.height).toBeGreaterThan(0);
    expect(size.dpr).toBe(window.devicePixelRatio);
  });

  it("gives the engine a new canvas when it restarted and needs one", async () => {
    const { engine } = await renderWithEngine();
    const first = canvas();
    act(() => {
      engine.emitCrash({ reason: "panic", message: "boom", respawning: true });
    });
    expect(screen.getByTestId("canvas-host").dataset.engine).toBe("recovering");
    expect(await screen.findByText("Recovering the drawing…")).toBeTruthy();
    act(() => {
      engine.emitRecovered({ replayed: 3, skipped: [], needsCanvas: true });
    });
    await waitFor(() => expect(engine.canvases).toHaveLength(2));
    expect(canvas()).not.toBe(first);
    expect(await screen.findByText(/was restarted; your work was restored/)).toBeTruthy();
  });

  it("forwards presses with buttons and modifiers, coalesced moves, and wheel zoom", async () => {
    const { engine } = await renderWithEngine();
    const c = canvas();
    fireEvent.pointerMove(c, { clientX: 10, clientY: 10, pointerId: 1 });
    fireEvent.pointerMove(c, { clientX: 20, clientY: 30, pointerId: 1 });
    await waitFor(() => expect(engine.callsOf("input.pointer")).toHaveLength(1));
    fireEvent.pointerDown(c, { button: 1, buttons: 4, shiftKey: true, pointerId: 1 });
    fireEvent.pointerUp(c, { button: 1, buttons: 0, pointerId: 1 });
    const kinds = () => paramsOf(engine, "input.pointer").map((p) => (p as { kind: string }).kind);
    await waitFor(() => expect(kinds()).toEqual(["move", "down", "up"]));
    const down = paramsOf(engine, "input.pointer")[1] as {
      button: number;
      buttons: number;
      modifiers: { shift: boolean };
    };
    expect(down).toMatchObject({ button: 1, buttons: 4, modifiers: { shift: true } });
    expect(document.activeElement).toBe(c);

    const wheel = new WheelEvent("wheel", { deltaY: 100, bubbles: true, cancelable: true });
    c.dispatchEvent(wheel);
    expect(wheel.defaultPrevented).toBe(true);
    await waitFor(() => expect(paramsOf(engine, "input.wheel")).toHaveLength(1));
    expect(paramsOf(engine, "input.wheel")[0]).toMatchObject({ deltaY: 100 });
  });

  it("makes a trackpad pinch (ctrl+wheel) zoom like a wheel", async () => {
    const { engine } = await renderWithEngine();
    canvas().dispatchEvent(
      new WheelEvent("wheel", { deltaY: -2, ctrlKey: true, bubbles: true, cancelable: true }),
    );
    await waitFor(() => expect(paramsOf(engine, "input.wheel")).toHaveLength(1));
    expect((paramsOf(engine, "input.wheel")[0] as { deltaY: number }).deltaY).toBeLessThan(-2);
  });

  it("suppresses the browser's context menu and hides the DOM cursor", async () => {
    await renderWithEngine();
    const menu = new MouseEvent("contextmenu", { bubbles: true, cancelable: true });
    canvas().dispatchEvent(menu);
    expect(menu.defaultPrevented).toBe(true);
    expect(getComputedStyle(canvas()).cursor).toBe("none");
  });

  it("mirrors the engine state for automation", async () => {
    const { engine } = await renderWithEngine();
    act(() => {
      engine.pushDelta({ docs: [doc(0, "Drawing1.dwg", { entities: 7 })] });
    });
    const host = screen.getByTestId("canvas-host");
    await waitFor(() => expect(host.dataset.entities).toBe("7"));
    expect(Number(host.dataset.revision)).toBeGreaterThan(0);
  });

  it("shows why the engine could not start", async () => {
    const engine = workbenchEngine({ startupError: new Error("no wasm here") });
    const { render } = await import("@testing-library/react");
    const { BidCadWorkbench } = await import("../../BidCadWorkbench.tsx");
    render(<BidCadWorkbench locale="en" engine={() => engine} />);
    expect(await screen.findByText("The drawing engine could not start.")).toBeTruthy();
    expect(screen.getByText("no wasm here")).toBeTruthy();
  });
});

describe("focus model", () => {
  it("sends printable keys pressed on the canvas to the command line", async () => {
    const { engine, input } = await renderWithEngine();
    canvas().focus();
    await userEvent.keyboard("li");
    expect(input).toHaveProperty("value", "li");
    expect(document.activeElement).toBe(input);
    await userEvent.keyboard("ne{Enter}");
    await waitFor(() => expect(paramsOf(engine, "cmd.line")).toEqual([{ text: "line" }]));
  });

  it("makes Enter and Space on the canvas submit (repeat the last command)", async () => {
    const { engine } = await renderWithEngine();
    canvas().focus();
    await userEvent.keyboard("{Enter}");
    await userEvent.keyboard(" ");
    await waitFor(() => expect(paramsOf(engine, "cmd.line")).toEqual([{ text: "" }, { text: "" }]));
    expect(document.activeElement).toBe(canvas());
  });

  it("cancels with Esc on the canvas, and a second Esc clears the selection", async () => {
    const { engine } = await renderWithEngine();
    act(() => {
      engine.pushDelta({ running: "line", prompt: prompt("LINE", "Specify next point"), selection: ["2B"] });
    });
    engine.handle("cmd.cancel", () => ({ delta: { running: null, prompt: IDLE } }));
    canvas().focus();
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(engine.callsOf("cmd.cancel")).toHaveLength(1));
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(paramsOf(engine, "selection.set")).toEqual([{ handles: [] }]));
  });

  it("toggles drafting modes with the function keys", async () => {
    const { engine } = await renderWithEngine();
    const ortho = screen.getByRole("button", { name: "ORTHO" });
    expect(ortho.getAttribute("aria-pressed")).toBe("false");
    canvas().focus();
    await userEvent.keyboard("{F8}");
    await waitFor(() => expect(ortho.getAttribute("aria-pressed")).toBe("true"));
    expect(paramsOf(engine, "settings.set")).toEqual([{ values: { orthomode: true } }]);
    await userEvent.keyboard("{F3}");
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "OSNAP" }).getAttribute("aria-pressed")).toBe("false"),
    );
  });

  it("runs Ctrl+Z as undo, cancelling a running command first", async () => {
    const { engine, input } = await renderWithEngine();
    act(() => {
      engine.pushDelta({ running: "circle", prompt: prompt("CIRCLE", "Specify radius") });
    });
    await userEvent.click(input);
    await userEvent.keyboard("{Control>}z{/Control}");
    await waitFor(() => expect(paramsOf(engine, "cmd.execute")).toEqual([{ id: "u", params: {} }]));
    expect(engine.callsOf("cmd.cancel")).toHaveLength(1);
    // With text in the command line, Ctrl+Z edits the text instead.
    await userEvent.keyboard("abc{Control>}z{/Control}");
    expect(paramsOf(engine, "cmd.execute")).toHaveLength(1);
  });

  it("leaves typing in other fields alone", async () => {
    const { input } = await renderWithEngine();
    await userEvent.click(screen.getByRole("menuitem", { name: "File" }));
    await userEvent.keyboard("x");
    expect(input).toHaveProperty("value", "");
    await userEvent.keyboard("{Escape}");
  });
});

describe("status bar", () => {
  it("shows the cursor's world coordinates from the deltas", async () => {
    const { engine } = await renderWithEngine();
    act(() => {
      engine.pushDelta({
        cursor: {
          world: { x: 1.23456, y: -7 },
          snapped: { x: 1.5, y: -7.25 },
          snap: null,
          tracking: false,
          wait: false,
          cycling: false,
        },
      });
    });
    expect(screen.getByRole("status", { name: "Cursor coordinates" }).textContent).toBe(
      "1.5000, -7.2500, 0.0000",
    );
  });

  it("binds the mode toggles to the engine settings", async () => {
    const { engine } = await renderWithEngine();
    const grid = screen.getByRole("button", { name: "GRID" });
    expect(grid.getAttribute("aria-pressed")).toBe("true");
    await userEvent.click(grid);
    await waitFor(() => expect(grid.getAttribute("aria-pressed")).toBe("false"));
    expect(paramsOf(engine, "settings.set")).toEqual([{ values: { gridmode: false } }]);
    // Settings changed elsewhere (a command) are fetched again.
    engine.setDrafting({ lwdisplay: true });
    act(() => {
      engine.pushDelta({ settingsChanged: true });
    });
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "LWT" }).getAttribute("aria-pressed")).toBe("true"),
    );
  });

  it("shows the model and layout tabs and switches with layout.set", async () => {
    const engine = workbenchEngine();
    engine.handle("query.tables", () => ({
      value: {
        layers: [],
        linetypes: [],
        textStyles: [],
        dimStyles: [],
        mleaderStyles: [],
        tableStyles: [],
        mlineStyles: [],
        blocks: [],
        layouts: [
          { name: "Layout2", tabOrder: 2 },
          { name: "Model", tabOrder: 0 },
          { name: "Layout1", tabOrder: 1 },
        ],
        current: { layer: "0", linetype: "ByLayer", textStyle: "Standard", dimStyle: "Standard" },
        revisions: { layers: 0, styles: 0, blocks: 0, layouts: 0 },
      },
    }));
    await renderWithEngine(engine);
    const tabs = await screen.findByRole("tablist", { name: "Model and layouts" });
    await waitFor(() => expect(tabs.querySelectorAll('[role="tab"]')).toHaveLength(3));
    expect([...tabs.querySelectorAll('[role="tab"]')].map((t) => t.textContent)).toEqual([
      "Model",
      "Layout1",
      "Layout2",
    ]);
    await userEvent.click(screen.getByRole("tab", { name: "Layout1" }));
    await waitFor(() =>
      expect(paramsOf(engine, "cmd.execute")).toEqual([{ id: "layout.set", params: { name: "Layout1" } }]),
    );
  });
});
