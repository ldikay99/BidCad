import { createI18n } from "@bidcad/i18n";
import { describe, expect, it } from "vitest";
import type { Finding, Option, Question } from "./data.ts";
import { lengthsFor } from "./lengths.ts";
import { wordsFor } from "./words.ts";

const metric = lengthsFor("en", { lengthType: 2, precision: 4, insunits: 4 });
const imperial = lengthsFor("en", { lengthType: 4, precision: 4, insunits: 1 });
const words = wordsFor(createI18n({ locale: "en" }), metric);

const PARAMS = {
  count: 2,
  title: "A",
  name: "A",
  below: -1,
  level: 1,
  height: 2.7,
  number: 1,
  direction: "up",
  from: 2,
  to: 3,
  names: ["A", "B"],
  percent: 50,
  distance: 1,
  low: 1,
  lowIn: "A",
  high: 2,
  highIn: "B",
  next: "B",
  rooms: ["A"],
  times: 2,
  corner: "lower left",
  storey: "A",
  now: 10,
  best: 90,
  right: 1,
  up: -1,
  climbs: 3,
  by: 0.2,
  room: "A",
  needed: 2,
  area: 4,
  first: "A",
  second: "B",
  floor: 0,
  mark: 0.1,
  nth: 2,
  marks: [1, 2],
  top: 3,
  wall: 2,
  thing: "wall",
  length: 1.2,
  width: 0.5,
  thickness: 0.1,
  written: 20,
  out: 0.2,
  properties: ["height"],
  property: "width",
  layer: "0",
  reason: "no",
  opening: "door",
  kept: "hand",
};

/** Every code the engine can answer with, as its documentation lists them. */
const REASONS = `answered set removed area-walls used-no-floor-plan used-twin used-title used-asked
  used-not-asked used-chosen-before used-crowded same-size used-walls used-outside order-twice order-level
  order-stairs order-sheet but-level order-among order-unknown order-only order-title order-typical
  order-asked name-title name-no-title repeat-title repeat-levels repeat-gap repeat-typical-titles
  repeat-typical-levels repeat-typical repeat-one align-axes align-walls align-few-walls but-also
  align-lowest align-outline and-stairs align-matched height-levels height-between height-like height-floors
  height-floor height-asked unusual height-impossible height-usual floor-rooms floor-ground-level
  floor-ground floor-over floor-under part-level`;
const FINDINGS = `outdated unsupported-air unsupported-column unsupported-out misaligned stair-nowhere
  stair-to-nothing stair-no-floor stair-short stair-long stair-opening stair-headroom slab-missing
  roof-missing slab-overlap roof-overlap level-mark level-mark-repeat level-mark-room two-plans two-titles
  no-plan opening-above door-low shaft-gap shaft-ends riser-drain riser-vent sign-white
  maybe-wall maybe-walls unknown-shape unknown-shapes room-area
  door-blocked door-stair doors-meet door-way window-escape window-escape-small
  same-place same-place-many`;
const QUESTIONS = "storey-used storey-order storey-repeat storey-height storey-align";
const OPTIONS =
  "used-yes used-no order repeat height height-one height-two align-proposed align-walls align-corners";
const CONFLICTS = `taken-over plan-moved not-as-the-plan changed-on-both-sides locked could-not-follow
  not-made opening-gone opening-added opening-no-room opening-too-high openings-met gone-but-locked gone`;

const list = (codes: string) => codes.split(/\s+/).map((code) => ({ code, params: PARAMS }));
const ENGINE = "the engine's text";

describe("the words of the engine's codes", () => {
  it("has its own for every code", () => {
    const missing = [
      ...list(REASONS).filter((c) => words.reasons([c], ENGINE).includes(ENGINE)),
      ...list(QUESTIONS).filter(
        (c) => words.question({ ...c, text: ENGINE } as unknown as Question) === ENGINE,
      ),
      ...list(OPTIONS).filter((c) => words.option({ ...c, text: ENGINE } as unknown as Option) === ENGINE),
      ...list(FINDINGS).filter(
        (c) =>
          words.finding({ ...c, message: ENGINE, suggestion: ENGINE } as unknown as Finding).message ===
          ENGINE,
      ),
      ...list(CONFLICTS).filter(
        (c) => words.conflict({ ...c, message: ENGINE, suggestion: ENGINE }).message === ENGINE,
      ),
    ];
    expect(missing.map((c) => c.code)).toEqual([]);
  });

  it("leaves no parameter unfilled", () => {
    const texts = [
      ...list(REASONS).flatMap((c) => words.reasons([c], ENGINE)),
      ...list(FINDINGS).flatMap((c) =>
        Object.values(words.finding({ ...c, message: ENGINE, suggestion: ENGINE } as unknown as Finding)),
      ),
      ...list(CONFLICTS).flatMap((c) =>
        Object.values(words.conflict({ ...c, message: ENGINE, suggestion: ENGINE })),
      ),
    ];
    expect(texts.filter((text) => /\{\w+\}|undefined|NaN/.test(text))).toEqual([]);
  });

  it("keeps the engine's text for a code it does not know", () => {
    const unknown = { code: "something-new", params: {} };
    expect(words.reasons([unknown, ...list("answered")], ENGINE)).toEqual([ENGINE]);
    expect(words.option({ ...unknown, text: ENGINE, proposed: false })).toBe(ENGINE);
  });
});

describe("lengths of a building", () => {
  it("writes metres, with signed floor levels", () => {
    expect(metric.length(2.7)).toBe("2.70 m");
    expect([metric.level(0), metric.level(2.7), metric.level(-2.7)]).toEqual([
      "±0.00 m",
      "+2.70 m",
      "-2.70 m",
    ]);
    expect(metric.param(" 3,1 ")).toBe("3.1");
    expect(metric.param("2700mm")).toBe("2700mm");
    expect(metric.param(" ")).toBeNull();
  });

  it("writes feet and inches, and takes a number alone as inches", () => {
    expect(imperial.length(2.7432)).toContain("9'");
    expect(imperial.unit).toBe("in");
    expect(imperial.param("108")).toBe('108"');
    expect(imperial.param("8' 6\"")).toBe("8' 6\"");
  });
});
