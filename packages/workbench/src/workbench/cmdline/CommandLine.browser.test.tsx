import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import "../../../test/styles.ts";
import { IDLE, prompt } from "../../../test/engine.ts";
import { resetStorage } from "../../../test/helpers.ts";
import { paramsOf, renderWithEngine } from "../../../test/render.tsx";

beforeEach(() => resetStorage());
afterEach(() => vi.restoreAllMocks());

const history = () => screen.getByRole("log", { name: "Command history" });
const lineTexts = () => [...history().querySelectorAll("p")].map((p) => p.textContent);

describe("command line", () => {
  it("sends what is typed to the engine on Enter and on Space", async () => {
    const { engine, input } = await renderWithEngine();
    await userEvent.click(input);
    await userEvent.keyboard("line{Enter}");
    await userEvent.keyboard("0,0 10,0 ");
    await waitFor(() =>
      expect(paramsOf(engine, "cmd.line")).toEqual([{ text: "line" }, { text: "0,0" }, { text: "10,0" }]),
    );
    expect(input).toHaveProperty("value", "");
  });

  it("submits an empty line as Enter (repeat the last command)", async () => {
    const { engine, input } = await renderWithEngine();
    await userEvent.click(input);
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(paramsOf(engine, "cmd.line")).toEqual([{ text: "" }]));
  });

  it("types spaces at free-text prompts", async () => {
    const { engine, input } = await renderWithEngine();
    act(() => {
      engine.pushDelta({
        running: "text",
        prompt: prompt("TEXT", "Enter text", { text: true, point: false }),
      });
    });
    await userEvent.click(input);
    await userEvent.keyboard("two words{Enter}");
    await waitFor(() => expect(paramsOf(engine, "cmd.line")).toEqual([{ text: "two words" }]));
  });

  it("shows the prompt with clickable keywords that answer it", async () => {
    const { engine, input } = await renderWithEngine();
    act(() => {
      engine.pushDelta({
        running: "line",
        prompt: prompt("LINE", "Specify next point", { keywords: ["Undo", "Close"] }),
        logAppend: ["Command: LINE"],
      });
    });
    // The engine echoes the answered prompt with the keyword (the interface writes nothing itself).
    engine.handle("cmd.input", () => ({
      delta: { logAppend: ["LINE Specify next point or [Undo/Close]: Close"], running: null, prompt: IDLE },
    }));
    const close = await screen.findByRole("button", { name: "Close" });
    expect(input.parentElement?.textContent).toContain("LINE Specify next point or [Undo/Close]:");
    await userEvent.click(close);
    await waitFor(() =>
      expect(paramsOf(engine, "cmd.input")).toEqual([{ input: { kind: "keyword", value: "Close" } }]),
    );
    await waitFor(() =>
      expect(lineTexts()).toEqual(["Command: LINE", "LINE Specify next point or [Undo/Close]: Close"]),
    );
  });

  it("shows each answered prompt once: as the engine echoes it", async () => {
    const { engine, input } = await renderWithEngine();
    act(() => {
      engine.pushDelta({
        running: "line",
        prompt: prompt("LINE", "Specify first point"),
        logAppend: ["Command: LINE"],
      });
    });
    engine.handle("cmd.line", ({ text }) => ({
      delta: {
        prompt: prompt("LINE", "Specify next point", { keywords: ["Undo"] }),
        logAppend: [`LINE Specify first point: ${text}`],
      },
    }));
    await userEvent.click(input);
    await userEvent.keyboard("0,0{Enter}");
    await waitFor(() => expect(lineTexts()).toEqual(["Command: LINE", "LINE Specify first point: 0,0"]));
    // A click answers the next prompt: the engine's echo is the only line written.
    act(() => {
      engine.pushDelta({
        prompt: prompt("LINE", "Specify next point", { keywords: ["Undo", "Close"] }),
        logAppend: ["LINE Specify next point or [Undo]:"],
      });
    });
    await waitFor(() =>
      expect(lineTexts()).toEqual([
        "Command: LINE",
        "LINE Specify first point: 0,0",
        "LINE Specify next point or [Undo]:",
      ]),
    );
    // The live region mirrors the new prompt for screen readers.
    await waitFor(() =>
      expect(screen.getByRole("log", { name: "Command prompt" }).textContent).toContain(
        "LINE Specify next point or [Undo]:",
      ),
    );
  });

  it("shows refused input as an error line", async () => {
    const { engine, input } = await renderWithEngine();
    engine.handle("cmd.line", () => ({
      error: { code: "unknownCommand", message: 'Unknown command "FOO".', command: null },
    }));
    await userEvent.click(input);
    await userEvent.keyboard("foo{Enter}");
    await waitFor(() => expect(lineTexts()).toContain('Unknown command "FOO".'));
  });

  it("suggests commands by id and alias, with arrow navigation and Tab completion", async () => {
    const { engine, input } = await renderWithEngine();
    await userEvent.click(input);
    await userEvent.keyboard("l");
    const list = await screen.findByRole("listbox", { name: "Matching commands" });
    expect(
      within(list)
        .getAllByRole("option")
        .map((o) => o.textContent),
    ).toEqual(["LINE(L)Line", "LAYERLayer Properties Manager"]);
    await userEvent.keyboard("{ArrowDown}{ArrowDown}");
    const layer = within(list).getAllByRole("option")[1];
    expect(layer?.getAttribute("aria-selected")).toBe("true");
    expect(input.getAttribute("aria-activedescendant")).toBe(layer?.id);
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(paramsOf(engine, "cmd.line")).toEqual([{ text: "layer" }]));

    await userEvent.keyboard("ci{Tab}");
    expect(input).toHaveProperty("value", "circle");
    expect(screen.queryByRole("listbox")).toBeNull();
  });

  it("accepts a suggestion with the pointer", async () => {
    const { engine, input } = await renderWithEngine();
    await userEvent.click(input);
    await userEvent.keyboard("co");
    await userEvent.click(await screen.findByRole("option", { name: /COPY/ }));
    await waitFor(() => expect(paramsOf(engine, "cmd.line")).toEqual([{ text: "copy" }]));
  });

  it("does not suggest commands while a command asks for input", async () => {
    const { engine, input } = await renderWithEngine();
    act(() => {
      engine.pushDelta({
        running: "circle",
        prompt: prompt("CIRCLE", "Specify radius", { keywords: ["Diameter"] }),
      });
    });
    await userEvent.click(input);
    await userEvent.keyboard("l");
    expect(screen.queryByRole("listbox")).toBeNull();
  });

  it("recalls earlier inputs with Up and Down", async () => {
    const { input } = await renderWithEngine();
    await userEvent.click(input);
    await userEvent.keyboard("line{Enter}circle{Enter}");
    await userEvent.keyboard("{ArrowUp}");
    expect(input).toHaveProperty("value", "circle");
    await userEvent.keyboard("{ArrowUp}");
    expect(input).toHaveProperty("value", "line");
    await userEvent.keyboard("{ArrowUp}");
    expect(input).toHaveProperty("value", "line");
    await userEvent.keyboard("{ArrowDown}");
    expect(input).toHaveProperty("value", "circle");
    await userEvent.keyboard("{ArrowDown}");
    expect(input).toHaveProperty("value", "");
  });

  it("cancels with Esc, then clears the selection", async () => {
    const { engine, input } = await renderWithEngine();
    act(() => {
      engine.pushDelta({ running: "move", prompt: prompt("MOVE", "Specify base point"), selection: ["1A"] });
    });
    engine.handle("cmd.cancel", () => ({ delta: { running: null, prompt: IDLE } }));
    await userEvent.click(input);
    await userEvent.keyboard("12{Escape}");
    expect(input).toHaveProperty("value", "");
    await waitFor(() => expect(engine.callsOf("cmd.cancel")).toHaveLength(1));
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(paramsOf(engine, "selection.set")).toEqual([{ handles: [] }]));
  });

  it("virtualizes a long history and follows the newest line", async () => {
    const { engine } = await renderWithEngine();
    act(() => {
      engine.pushDelta({ logAppend: Array.from({ length: 3000 }, (_, i) => `line ${i}`) });
    });
    await waitFor(() => expect(lineTexts()).toContain("line 2999"));
    expect(lineTexts().length).toBeLessThan(60);
  });

  it("expands the history with F2 and copies it", async () => {
    const { engine, input } = await renderWithEngine();
    const write = vi.fn(() => Promise.resolve());
    vi.spyOn(navigator, "clipboard", "get").mockReturnValue({ writeText: write } as unknown as Clipboard);
    act(() => {
      engine.pushDelta({ logAppend: ["Command: LINE", "*Cancel*"] });
    });
    const expand = screen.getByRole("button", { name: "Expand history (F2)" });
    expect(expand.getAttribute("aria-expanded")).toBe("false");
    const before = history().getBoundingClientRect().height;
    await userEvent.click(input);
    await userEvent.keyboard("{F2}");
    const collapse = await screen.findByRole("button", { name: "Collapse history (F2)" });
    expect(collapse.getAttribute("aria-expanded")).toBe("true");
    expect(history().getBoundingClientRect().height).toBeGreaterThan(before);
    await userEvent.click(screen.getByRole("button", { name: "Copy history" }));
    expect(write).toHaveBeenCalledWith("Command: LINE\n*Cancel*");
  });
});
