// R-40: nothing in the shell uses a native control or a native `title` tooltip. The scanner and its rules
// are the UI kit's (`@bidcad/ui-kit/lint`); this test applies them to the directories the shell owns.
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { assertNoNativeControlsInSources, scanSourceForNativeControls } from "@bidcad/ui-kit/lint";
import { describe, expect, it } from "vitest";

const here = (relative: string) => fileURLToPath(new URL(relative, import.meta.url));

/** Directories of the responsive shell. Palettes and dialogs have other owners and are checked in their tasks. */
const OWNED = [
  "../shell",
  "../menus",
  "../statusbar",
  "../toolbars",
  "../tabs",
  "../cmdline",
  "../dialogs/options",
];

describe("native controls (R-40) in the shell sources", () => {
  for (const dir of OWNED) {
    it(`${dir.replace("../", "")} has no native select, datalist, title tooltip or native input type`, () => {
      expect(() => assertNoNativeControlsInSources(here(dir))).not.toThrow();
    });
  }

  it("Workbench.tsx has none", () => {
    const source = readFileSync(here("../Workbench.tsx"), "utf8");
    expect(scanSourceForNativeControls(source, "Workbench.tsx")).toEqual([]);
  });

  it("the scanner does flag a native title tooltip, so the checks above can fail", () => {
    const found = scanSourceForNativeControls(
      'export const x = <button type="button" title="Save" />;',
      "x.tsx",
    );
    expect(found.map((violation) => violation.rule)).toEqual(["title-attribute"]);
  });
});
