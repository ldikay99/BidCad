import { createI18n } from "@bidcad/i18n";
import { describe, expect, it } from "vitest";
import {
  buildSteps,
  changesColour,
  isDone,
  isTypedPoint,
  isUndo,
  NO_PROGRESS,
  type Progress,
  STEP_COUNT,
  STEP_IDS,
} from "./steps.ts";

const start: Progress = { ...NO_PROGRESS, docUid: "d1", entities: 2, layers: 1 };

describe("tour steps", () => {
  it("has seven steps, as many as the tour store counts, each with a title and at least one anchor with text", () => {
    const steps = buildSteps(createI18n({ locale: "en" }).t);
    expect(steps).toHaveLength(STEP_COUNT);
    expect(STEP_IDS).toHaveLength(STEP_COUNT);
    expect(steps.map((s) => s.id)).toEqual([...STEP_IDS]);
    for (const step of steps) {
      expect(step.title).not.toBe("");
      expect(step.anchors.length).toBeGreaterThan(0);
      for (const anchor of step.anchors) expect(anchor.body.length).toBeGreaterThan(10);
    }
  });

  it("completes the line step only once a drawn line's command has ended", () => {
    expect(isDone("line", start, start)).toBe(false);
    expect(isDone("line", { ...start, entities: 3, running: "LINE" }, start)).toBe(false);
    expect(isDone("line", { ...start, entities: 3 }, start)).toBe(true);
  });

  it("completes the typed step only when a typed point came with the new line", () => {
    const drew = { ...start, entities: 3 };
    expect(isDone("typed", drew, start)).toBe(false);
    expect(isDone("typed", { ...drew, typedPoints: 2 }, start)).toBe(true);
    expect(isDone("typed", { ...start, typedPoints: 2 }, start)).toBe(false);
  });

  it("completes the snap step with object snap on and a new line", () => {
    const drew = { ...start, entities: 3 };
    expect(isDone("snap", drew, start)).toBe(false);
    expect(isDone("snap", { ...drew, osnapOn: true }, start)).toBe(true);
  });

  it("completes colour, layer, undo and save from their own signals", () => {
    expect(isDone("colour", { ...start, colourChanges: 1 }, start)).toBe(true);
    expect(isDone("colour", start, start)).toBe(false);
    expect(isDone("layer", { ...start, layers: 2 }, start)).toBe(true);
    expect(isDone("layer", start, start)).toBe(false);
    expect(isDone("undo", { ...start, undos: 1 }, start)).toBe(true);
    expect(isDone("save", { ...start, saveAsOpen: true }, start)).toBe(true);
    expect(isDone("save", { ...start, savedNotice: 9 }, start)).toBe(true);
    expect(isDone("save", start, start)).toBe(false);
  });

  it("does not count what was already true before the step began", () => {
    const before = { ...start, undos: 3, savedNotice: 4, colourChanges: 2, layers: 5 };
    for (const id of ["colour", "layer", "undo", "save"] as const) {
      expect(isDone(id, before, before)).toBe(false);
    }
  });
});

describe("what counts as typed input and committed commands", () => {
  it("recognises typed points", () => {
    for (const text of ["20,20", "-5, 2.5", "@10,0", "@10<45", ".5,.5", "1,2,3"]) {
      expect(isTypedPoint(text), text).toBe(true);
    }
    for (const text of ["l", "line", "10", "c", "", "e"]) expect(isTypedPoint(text), text).toBe(false);
  });

  it("recognises colour and undo commands", () => {
    expect(changesColour("properties.set")).toBe(true);
    expect(changesColour("color")).toBe(true);
    expect(changesColour("line")).toBe(false);
    expect(isUndo("u")).toBe(true);
    expect(isUndo("UNDO")).toBe(true);
    expect(isUndo("undone")).toBe(false);
  });
});
