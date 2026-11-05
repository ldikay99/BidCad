// A dialog command typed before the command registry has arrived still opens its dialog (QA1-003): the word is
// tried as a command id, and anything the handler does not take goes to the engine as before.
import { describe, expect, it, vi } from "vitest";
import { EngineSession } from "./session.ts";

function session(): EngineSession {
  return new EngineSession({} as never, true);
}

describe("words typed at Command:", () => {
  it("go to the dialog handler by id while the registry is still empty", async () => {
    const s = session();
    const taken: string[] = [];
    s.setTypedCommandHandler((id) => {
      taken.push(id);
      return id === "pagesetup";
    });
    await s.submit("PageSetup");
    expect(taken).toEqual(["pagesetup"]);
    expect(s.store.getState().history.at(-1)?.text).toBe("Command: PAGESETUP");
  });

  it("with the registry loaded, aliases and ids are matched as before and unknown words are not offered", async () => {
    const s = session();
    s.store.setState({
      commands: [
        {
          id: "plot",
          label: "Print...",
          menu: [],
          shortcut: null,
          aliases: ["print"],
          params: "",
          interactive: false,
          enabled: true,
          disabledReason: null,
        },
      ],
    });
    const handler = vi.fn(() => true);
    s.setTypedCommandHandler(handler);
    await s.submit("print");
    await s.submit("nonsense").catch(() => undefined);
    expect(handler.mock.calls).toEqual([["plot"]]);
  });
});
