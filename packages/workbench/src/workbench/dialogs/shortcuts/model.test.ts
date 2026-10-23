import { describe, expect, it } from "vitest";
import { COMMANDS } from "../../../../test/engine.ts";
import { listShortcuts } from "../../shortcuts/keymap.ts";
import { commandFromInput, describeAction, filterRows } from "./model.ts";

describe("commandFromInput", () => {
  it("finds a command by id, label or alias, in any case", () => {
    expect(commandFromInput("zoom", COMMANDS)?.id).toBe("zoom");
    expect(commandFromInput(" Circle, 2 Points ", COMMANDS)?.id).toBe("circle.2p");
    expect(commandFromInput("CO", COMMANDS)?.id).toBe("copy");
    expect(commandFromInput("nothing", COMMANDS)).toBeUndefined();
    expect(commandFromInput("", COMMANDS)).toBeUndefined();
  });
});

describe("describeAction", () => {
  it("names the workbench's own actions, the modes and the commands", () => {
    expect(describeAction("history", COMMANDS)).toEqual({ kind: "fixed", label: "Command history" });
    expect(describeAction("file:saveAs", COMMANDS)).toEqual({ kind: "fixed", label: "Save As" });
    expect(describeAction("mode:ORTHO", COMMANDS)).toEqual({ kind: "mode", mode: "ORTHO" });
    expect(describeAction("command:zoom", COMMANDS)).toEqual({ kind: "command", id: "zoom", label: "Zoom" });
    expect(describeAction("command:gone", COMMANDS)).toEqual({ kind: "command", id: "gone", label: "gone" });
  });
});

describe("filterRows", () => {
  const rows = listShortcuts(COMMANDS, {});
  const label = (r: { action: string }) => r.action;

  it("keeps the rows whose chord, action or label has the text", () => {
    expect(filterRows(rows, "f8", label).map((r) => r.chord)).toEqual(["F8"]);
    expect(filterRows(rows, "redo", label).length).toBeGreaterThan(0);
    expect(filterRows(rows, "", label)).toHaveLength(rows.length);
    expect(filterRows(rows, "no such thing", label)).toEqual([]);
  });
});
