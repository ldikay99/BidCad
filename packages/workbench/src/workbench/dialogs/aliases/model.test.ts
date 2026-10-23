import { describe, expect, it } from "vitest";
import { command } from "../../../../test/engine.ts";
import {
  aliasChanges,
  builtInAliases,
  normalizeAlias,
  pgpText,
  userAliasesFromEngine,
  validAlias,
  warningsFromEngine,
} from "./model.ts";

describe("userAliasesFromEngine", () => {
  it("reads the aliases sorted, with the warnings of a loaded file", () => {
    const answer = { aliases: { zz: "zoom", cc: "circle", bad: 1 }, warnings: ["line 3: skipped", 7] };
    expect(userAliasesFromEngine(answer)).toEqual([
      { alias: "cc", command: "circle" },
      { alias: "zz", command: "zoom" },
    ]);
    expect(warningsFromEngine(answer)).toEqual(["line 3: skipped"]);
    expect(userAliasesFromEngine(null)).toEqual([]);
  });
});

describe("builtInAliases", () => {
  it("lists each alias once, lower case, for the first command that has it", () => {
    const list = builtInAliases([
      command("line", "Line", { aliases: ["l"] }),
      command("circle", "Circle", { aliases: ["C", "ci"] }),
      command("copy", "Copy", { aliases: ["c", "co"] }),
    ]);
    expect(list).toEqual([
      { alias: "c", command: "circle" },
      { alias: "ci", command: "circle" },
      { alias: "co", command: "copy" },
      { alias: "l", command: "line" },
    ]);
  });
});

describe("aliasChanges", () => {
  const before = [
    { alias: "cc", command: "circle" },
    { alias: "zz", command: "zoom" },
  ];

  it("is null when nothing changed", () => {
    expect(aliasChanges(before, [...before])).toBeNull();
  });

  it("sets the new and changed aliases and removes the missing ones", () => {
    expect(
      aliasChanges(before, [
        { alias: "cc", command: "copy" },
        { alias: "NEW", command: "line" },
      ]),
    ).toEqual({ set: { cc: "copy", new: "line" }, remove: ["zz"] });
  });
});

describe("alias names", () => {
  it("accepts one word, in any case", () => {
    expect(normalizeAlias("  CC ")).toBe("cc");
    expect(validAlias("CC")).toBe(true);
    expect(validAlias("two words")).toBe(false);
    expect(validAlias("")).toBe(false);
  });

  it("writes the aliases as the lines of a pgp file", () => {
    expect(pgpText([{ alias: "cc", command: "circle" }])).toBe("CC, *CIRCLE\n");
  });
});
