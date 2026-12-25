import { describe, expect, it } from "vitest";
import { inOneRow, rowsOf } from "./oneRow.ts";

const tools = (n: number, used: number[] = []) =>
  Array.from({ length: n }, (_, i) => ({ width: 30, used: used.includes(i) }));
const shown = (fit: boolean[]) => fit.flatMap((x, i) => (x ? [i] : []));

describe("the tools of a low view in one row", () => {
  it("are all there where all fit, without the button for the others", () => {
    expect(shown(inOneRow(tools(4), 126, 2, 30))).toEqual([0, 1, 2, 3]);
  });

  it("are as many as fit beside that button", () => {
    expect(shown(inOneRow(tools(4), 125, 2, 30))).toEqual([0, 1]);
  });

  it("keep the ones in use, in their place", () => {
    expect(shown(inOneRow(tools(6, [4]), 130, 2, 30))).toEqual([0, 1, 4]);
  });

  it("take no room for the lines that are not shown", () => {
    const list = [...tools(2), { width: 0, used: false }, ...tools(2)];
    expect(inOneRow(list, 126, 2, 30)).toEqual([true, true, true, true, true]);
  });
});

it("counts the rows they take when none is hidden", () => {
  const widths = Array.from({ length: 6 }, () => 30);
  expect([190, 189, 94, 93, 20].map((room) => rowsOf(widths, room, 2))).toEqual([1, 2, 2, 3, 6]);
  expect(rowsOf([30, 0, 30], 62, 2)).toBe(1);
});
