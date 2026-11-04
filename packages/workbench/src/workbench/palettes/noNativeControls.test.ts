// R-40: the palettes and the colour, layer and style dialogs use no native control and no native `title`
// tooltip. The scanner and its rules are the UI kit's (`@bidcad/ui-kit/lint`); this test applies them to
// every directory this area owns.
import { fileURLToPath } from "node:url";
import { assertNoNativeControlsInSources, scanSourceForNativeControls } from "@bidcad/ui-kit/lint";
import { describe, expect, it } from "vitest";

const here = (relative: string) => fileURLToPath(new URL(relative, import.meta.url));

const OWNED = [
  "../palettes",
  "../dialogs/pickers",
  "../dialogs/layers",
  "../dialogs/dimstyle",
  "../dialogs/hatch",
  "../dialogs/mleaderstyle",
  "../dialogs/tables",
  "../statusbar",
];

describe("native controls (R-40) in the palettes and the colour, layer and style dialogs", () => {
  for (const dir of OWNED) {
    it(`${dir.replace("../", "")} has no native select, datalist, title tooltip or native input type`, () => {
      expect(() => assertNoNativeControlsInSources(here(dir))).not.toThrow();
    });
  }

  it("the scanner does flag a native select and a native colour input, so the checks above can fail", () => {
    const found = scanSourceForNativeControls(
      'export const x = <select><option /></select>; export const y = <input type="color" />;',
      "x.tsx",
    );
    expect(found.map((violation) => violation.rule)).toEqual(["select", "input-type"]);
  });
});
