import type { MTextEdit, View } from "@bidcad/engine-client";
import { act, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import "../../../test/styles.ts";
import { resetStorage } from "../../../test/helpers.ts";
import { paramsOf, renderWithEngine } from "../../../test/render.tsx";
import { contentsToText } from "./MTextEditor.tsx";

beforeEach(() => resetStorage());

/** 800 x 600 px showing (-400,-300)..(400,300) at one unit per pixel. */
const VIEW: View = {
  center: { x: 0, y: 0 },
  height: 600,
  viewportWidth: 800,
  viewportHeight: 600,
  dpr: 1,
  pixelSize: 1,
};

const EDIT: MTextEdit = {
  at: { x: -100, y: 50 },
  width: 200,
  textHeight: 20,
  rotation: 0,
  attachment: 1,
  style: "Standard",
  contents: "",
};

async function opened() {
  const result = await renderWithEngine();
  act(() => void result.engine.pushDelta({ view: VIEW, running: "mtext", mtextEdit: EDIT }));
  const editor = await screen.findByRole("textbox", { name: "Multiline text" });
  return { ...result, editor };
}

describe("in-place MTEXT editor", () => {
  it("opens over the text box the engine reports, with the keyboard", async () => {
    const { editor } = await opened();
    await waitFor(() => expect(document.activeElement).toBe(editor));
    const box = screen.getByTestId("mtext-editor");
    // World (-100, 50) is pixel (300, 250); 200 units wide at one unit per pixel.
    expect(box.style.left).toBe("300px");
    expect(box.style.top).toBe("250px");
    expect(box.style.width).toBe("200px");
    expect(editor.style.fontSize).toBe("20px");
  });

  it("sends the draft while typing and the text on Ctrl+Enter", async () => {
    const { engine, editor } = await opened();
    const user = userEvent.setup();
    await user.click(editor);
    await user.keyboard("Room 101");
    await waitFor(() => expect(paramsOf(engine, "mtext.update").length).toBeGreaterThan(0));
    expect(paramsOf(engine, "mtext.update").at(-1)).toEqual({ contents: "Room 101" });
    await user.keyboard("{Control>}{Enter}{/Control}");
    await waitFor(() => expect(paramsOf(engine, "mtext.commit")).toEqual([{ contents: "Room 101" }]));
    expect(screen.queryByRole("textbox", { name: "Multiline text" })).toBeNull();
    // Typing went to the editor, not to the command line.
    expect(paramsOf(engine, "cmd.line")).toEqual([]);
  });

  it("dismisses on Esc and on Cancel, and closes when the engine says so", async () => {
    const { engine, editor } = await opened();
    const user = userEvent.setup();
    await user.click(editor);
    await user.keyboard("{Escape}");
    await waitFor(() => expect(engine.callsOf("mtext.cancel")).toHaveLength(1));
    expect(screen.queryByRole("textbox", { name: "Multiline text" })).toBeNull();

    act(() => void engine.pushDelta({ mtextEdit: EDIT }));
    await user.click(await screen.findByRole("button", { name: "Cancel" }));
    await waitFor(() => expect(engine.callsOf("mtext.cancel")).toHaveLength(2));

    act(() => void engine.pushDelta({ mtextEdit: EDIT }));
    await screen.findByRole("textbox", { name: "Multiline text" });
    act(() => void engine.pushDelta({ mtextEdit: null }));
    await waitFor(() => expect(screen.queryByRole("textbox", { name: "Multiline text" })).toBeNull());
  });

  it("shows paragraphs as lines", () => {
    expect(contentsToText("Room\\P101")).toBe("Room\n101");
  });
});
