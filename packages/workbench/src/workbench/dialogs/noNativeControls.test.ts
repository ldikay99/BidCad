// R-40: no dialog uses a native control or a native `title` tooltip. The scanner and its rules are the UI
// kit's (`@bidcad/ui-kit/lint`); this test applies them to the dialog directories and to the engine and
// context-menu dialogs. Dialogs with another owner are checked in their own tasks.
import { fileURLToPath } from "node:url";
import { assertNoNativeControlsInSources, scanSourceForNativeControls } from "@bidcad/ui-kit/lint";
import { describe, expect, it } from "vitest";

const here = (relative: string) => fileURLToPath(new URL(relative, import.meta.url));

const OWNED = [
  "aliases",
  "blocks",
  "common",
  "drafting",
  "export",
  "find",
  "help",
  "linetypes",
  "options",
  "pagesetup",
  "plot",
  "plotstyles",
  "pointstyle",
  "qselect",
  "shortcuts",
  "textstyle",
  "units",
  "../../engine",
  "../contextmenu",
];

describe("native controls (R-40) in the dialog sources", () => {
  for (const dir of OWNED) {
    it(`${dir.replace(/^(\.\.\/)+/, "")} has no native select, datalist, title tooltip or native input type`, () => {
      expect(() => assertNoNativeControlsInSources(here(dir))).not.toThrow();
    });
  }

  it("the scanner does flag a datalist and a native select, so the checks above can fail", () => {
    const found = scanSourceForNativeControls(
      'export const x = <div><select /><datalist id="a" /></div>;',
      "x.tsx",
    );
    expect(found.map((violation) => violation.rule).sort()).toEqual(["datalist", "select"]);
  });
});
