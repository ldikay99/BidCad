// The commands whose first prompt asks for a file also open the browser's file chooser.
import { waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import type { EngineSession } from "../../engine/index.ts";
import type { DialogsApi } from "./DialogsProvider.tsx";
import { runCommandOrDialog } from "./runCommand.ts";

function start(id: string, running: string | null = id) {
  const session = {
    store: { getState: () => ({ running, commands: [] }) },
    shortcutCommand: vi.fn(async () => {}),
    submit: vi.fn(async (_: string) => {}),
    engine: { vfsPut: vi.fn(async (_path: string, _bytes: ArrayBuffer) => {}) },
  };
  // Nothing opens the chooser of the system in a test.
  const click = vi.spyOn(HTMLInputElement.prototype, "click").mockImplementation(() => {});
  runCommandOrDialog(session as unknown as EngineSession, {} as DialogsApi, id, true);
  click.mockRestore();
  return { session, input: document.querySelector<HTMLInputElement>('input[type="file"]') };
}

describe("commands that ask for a file", () => {
  it("puts the chosen picture where the engine reads it and answers the prompt", async () => {
    const { session, input } = start("picture.add");
    expect(session.shortcutCommand).toHaveBeenCalledWith("picture.add", true);
    expect(input?.accept).toBe("image/png,image/jpeg,image/webp");
    await userEvent.upload(
      input as HTMLInputElement,
      new File([new Uint8Array([1, 2, 3])], "Jazz & more.png", { type: "image/png" }),
    );
    await waitFor(() => expect(session.submit).toHaveBeenCalledWith("imports/Jazz _ more.png"));
    expect(session.engine.vfsPut.mock.lastCall?.[1].byteLength).toBe(3);
    expect(document.querySelector('input[type="file"]')).toBeNull();
  });

  it("answers nothing when the command is over, and asks only the commands that want a file", async () => {
    const { session, input } = start("import", null);
    expect(input?.accept).toBe(".dxf,.dwg");
    await userEvent.upload(input as HTMLInputElement, new File(["0"], "plan.dxf"));
    await waitFor(() => expect(session.engine.vfsPut).toHaveBeenCalledOnce());
    expect(session.submit).not.toHaveBeenCalled();
    expect(start("line").input).toBeNull();
  });
});
