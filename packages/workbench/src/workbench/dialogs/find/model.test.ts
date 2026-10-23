import { describe, expect, it } from "vitest";
import { findParams, replaceCall, replaceText, resultFromEngine, targetFromProperties } from "./model.ts";

const ANY = { matchCase: false, wholeWord: false };

describe("findParams", () => {
  it("searches without a replacement and replaces with one", () => {
    expect(findParams("door", null, ANY)).toEqual({ find: "door", matchCase: false, wholeWord: false });
    expect(findParams("door", "gate", { matchCase: true, wholeWord: true })).toEqual({
      find: "door",
      replace: "gate",
      matchCase: true,
      wholeWord: true,
    });
    expect(findParams("x", "", ANY).replace).toBe("");
  });
});

describe("resultFromEngine", () => {
  it("reads the matches", () => {
    expect(
      resultFromEngine({ matches: [{ handle: "2A", type: "Text", count: 2 }, { type: "Text" }], total: 2 }),
    ).toEqual({ matches: [{ handle: "2A", type: "Text", count: 2 }], total: 2 });
    expect(resultFromEngine(null)).toEqual({ matches: [], total: 0 });
  });
});

describe("replaceText", () => {
  it("replaces every occurrence, ignoring case unless asked", () => {
    expect(replaceText("Door and DOOR and door", "door", "gate", ANY)).toEqual({
      text: "gate and gate and gate",
      count: 3,
    });
    expect(replaceText("Door and door", "door", "gate", { ...ANY, matchCase: true })).toEqual({
      text: "Door and gate",
      count: 1,
    });
  });

  it("counts only whole words when asked", () => {
    expect(replaceText("door doorway indoor door.", "door", "X", { ...ANY, wholeWord: true })).toEqual({
      text: "X doorway indoor X.",
      count: 2,
    });
  });

  it("leaves a text without the search alone", () => {
    expect(replaceText("nothing", "door", "x", ANY)).toEqual({ text: "nothing", count: 0 });
    expect(replaceText("abc", "", "x", ANY)).toEqual({ text: "abc", count: 0 });
  });

  it("does not search the replacement again", () => {
    expect(replaceText("aa", "a", "aa", ANY)).toEqual({ text: "aaaa", count: 2 });
  });
});

describe("replaceCall", () => {
  it("changes a TEXT with properties.set", () => {
    const target = targetFromProperties({
      objects: [{ handle: "1", type: "Text", geometry: { value: "Door 1" } }],
    });
    expect(replaceCall("1", target, "door", "Gate", ANY)).toEqual({
      id: "properties.set",
      params: { handles: ["1"], text: "Gate 1" },
    });
    expect(replaceCall("1", target, "window", "Gate", ANY)).toBeNull();
  });

  it("turns the line breaks of an MTEXT back into new lines", () => {
    const target = targetFromProperties({
      objects: [{ handle: "2", type: "MText", geometry: { contents: "Door\\Pone" } }],
    });
    expect(replaceCall("2", target, "one", "two", ANY)?.params).toEqual({
      handles: ["2"],
      text: "Door\ntwo",
    });
  });

  it("changes only the attributes that hold the text, with attedit", () => {
    const target = targetFromProperties({
      objects: [
        {
          handle: "3",
          type: "Block Reference",
          geometry: {
            type: "insert",
            attribs: [
              { tag: "A", text: { value: "door" } },
              { tag: "B", text: { value: "wall" } },
            ],
          },
        },
      ],
    });
    expect(replaceCall("3", target, "door", "gate", ANY)).toEqual({
      id: "attedit",
      params: { handle: "3", values: { A: "gate" } },
    });
  });

  it("leaves other kinds to Replace All", () => {
    const target = targetFromProperties({ objects: [{ handle: "4", type: "Table", geometry: {} }] });
    expect(target).toEqual({ kind: "other" });
    expect(replaceCall("4", target, "a", "b", ANY)).toBeNull();
  });
});
