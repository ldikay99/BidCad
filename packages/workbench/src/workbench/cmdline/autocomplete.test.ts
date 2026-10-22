import { describe, expect, it } from "vitest";
import { COMMANDS } from "../../../test/engine.ts";
import { splitKeywords, suggest, suggestible } from "./autocomplete.ts";

const ids = (value: string) => suggest(value, COMMANDS).map((s) => s.text);

describe("command suggestions", () => {
  it("ranks the exact id, then aliases, then id prefixes, then label words", () => {
    expect(ids("l")).toEqual(["line", "layer"]);
    expect(ids("la")).toEqual(["layer"]);
    expect(ids("c")).toEqual(["circle", "copy"]);
    expect(ids("co")).toEqual(["copy"]);
    expect(ids("prop")).toEqual(["layer"]);
    expect(ids("xyz")).toEqual([]);
  });

  it("reports the alias it matched", () => {
    const [first] = suggest("cp", COMMANDS);
    expect(first?.text).toBe("copy");
    expect(first?.alias).toBe("cp");
  });

  it("hides sub-form ids unless the query has a dot", () => {
    expect(ids("circle")).toEqual(["circle"]);
    expect(ids("circle.")).toEqual(["circle.2p"]);
  });

  it("keeps the transparent prefix and accepts the underscore form", () => {
    expect(ids("'z")).toEqual(["'zoom"]);
    expect(ids("_li")).toEqual(["line"]);
  });

  it("limits the list", () => {
    expect(suggest("c", COMMANDS, 1)).toHaveLength(1);
  });

  it("suggests only command names typed at Command: (or transparent ones)", () => {
    expect(suggestible("li", false)).toBe(true);
    expect(suggestible("li", true)).toBe(false);
    expect(suggestible("'zo", true)).toBe(true);
    expect(suggestible("", false)).toBe(false);
    expect(suggestible("line 0,0", false)).toBe(false);
    expect(suggestible("10,20", false)).toBe(false);
    expect(suggestible("@5<90", false)).toBe(false);
    expect(suggestible("(+ 1 2)", false)).toBe(false);
  });
});

describe("prompt keywords", () => {
  it("splits the prompt line around its keyword list", () => {
    expect(splitKeywords("LINE Specify next point or [Undo/Close]:", ["Undo", "Close"])).toEqual({
      before: "LINE Specify next point or ",
      keywords: ["Undo", "Close"],
      after: ":",
    });
    expect(splitKeywords("ZOOM Specify corner [All/Extents] <real time>:", ["All", "Extents"])?.after).toBe(
      " <real time>:",
    );
  });

  it("leaves a line without its list alone", () => {
    expect(splitKeywords("Command:", [])).toBeNull();
    expect(splitKeywords("Pick something:", ["Undo"])).toBeNull();
  });
});
