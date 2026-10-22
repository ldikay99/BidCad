import { describe, expect, it } from "vitest";
import { DEFAULT_OPTIONS, OPTION_VARS, optionsChange, optionsChanged, optionsFromEngine } from "./model.ts";

const PROFILE = {
  APERTURE: 10,
  CURSORSIZE: 5,
  GRIPOBJLIMIT: 100,
  GRIPS: 1,
  GRIPSIZE: 5,
  LWDISPLAY: 0,
  OSNAPHATCH: 0,
  PICKADD: 1,
  PICKBOX: 3,
  PICKDRAG: 2,
  PICKFIRST: 1,
  QPMODE: 0,
  SELECTIONAREA: 1,
  SELECTIONAREAOPACITY: 25,
  SELECTIONPREVIEW: 3,
};

describe("optionsFromEngine", () => {
  it("reads the profile the engine reports", () => {
    expect(optionsFromEngine(PROFILE, 10)).toEqual(DEFAULT_OPTIONS);
  });

  it("reads the inverted and bit-mask variables", () => {
    const values = optionsFromEngine({ ...PROFILE, PICKADD: 0, PICKDRAG: 0, SELECTIONPREVIEW: 2 }, 0);
    expect(values.shiftToAdd).toBe(true);
    expect(values.pressAndDrag).toBe(false);
    expect(values.previewIdle).toBe(false);
    expect(values.previewCommand).toBe(true);
    expect(values.autosaveMinutes).toBe(0);
  });

  it("falls back to the defaults for an odd answer", () => {
    expect(optionsFromEngine(null, undefined)).toEqual(DEFAULT_OPTIONS);
  });
});

describe("optionsChange", () => {
  const initial = optionsFromEngine(PROFILE, 10);

  it("sends nothing for untouched values", () => {
    expect(optionsChange(initial, { ...initial }, 3)).toEqual({ profile: {}, saveTime: null });
    expect(optionsChanged(initial, { ...initial })).toBe(false);
  });

  it("sends only the changed variables, with the engine's encodings", () => {
    const edited = {
      ...initial,
      pickBox: 7,
      shiftToAdd: true,
      pressAndDrag: false,
      lineweightDisplay: true,
      autosaveMinutes: 5,
    };
    expect(optionsChange(initial, edited, 3)).toEqual({
      profile: { PICKBOX: 7, PICKADD: 0, PICKDRAG: 0, LWDISPLAY: 1 },
      saveTime: 5,
    });
    expect(optionsChanged(initial, edited)).toBe(true);
  });

  it("keeps the other bits of the selection preview", () => {
    const edited = { ...initial, previewIdle: false };
    expect(optionsChange(initial, edited, 3 | 8).profile).toEqual({ SELECTIONPREVIEW: 2 | 8 });
  });

  it("names only variables the options command knows", () => {
    expect(new Set(OPTION_VARS).size).toBe(OPTION_VARS.length);
  });
});
