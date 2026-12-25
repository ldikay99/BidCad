// R-40: no dialog uses a native control or a native `title` tooltip. The scanner and its rules are the UI
// kit's (`@bidcad/ui-kit/lint`); this test applies them to the dialog directories and to the engine and
// context-menu dialogs. Dialogs with another owner are checked in their own tasks.
import { fileURLToPath } from "node:url";
import {
  assertCspSafeSources,
  assertNoNativeControlsInSources,
  scanSourceForCspHazards,
  scanSourceForNativeControls,
} from "@bidcad/ui-kit/lint";
import { describe, expect, it } from "vitest";

const here = (relative: string) => fileURLToPath(new URL(relative, import.meta.url));

const OWNED = [
  "aliases",
  "blocks",
  "common",
  "constraints",
  "drafting",
  "export",
  "find",
  "fonts",
  "help",
  "linetypes",
  "options",
  "pagesetup",
  "parameters",
  "plot",
  "plotstyles",
  "pointstyle",
  "qselect",
  "quickcalc",
  "shortcuts",
  "textstyle",
  "units",
  "views",
  "xrefs",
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

// A strict content security policy (`style-src 'self'`) forbids what Radix's overlay, select and modal menus
// inject. Dialogs use the UI kit's components, which wrap them correctly; no workbench source may use them raw.
describe("content security policy: no Radix overlay, select or modal menu in the workbench sources", () => {
  it("the whole workbench source tree is clean", () => {
    expect(() => assertCspSafeSources(here("../.."))).not.toThrow();
  }, 30_000); // reads every source file: slow from a cold disk

  it("the scanner does fail on a bad import, so the check above can fail", () => {
    const found = scanSourceForCspHazards(
      'import { Dialog, Select } from "radix-ui";\nexport const x = <Dialog.Overlay />;',
      "x.tsx",
    );
    expect(found.map((violation) => violation.rule).sort()).toEqual(["radix-overlay", "radix-select"]);
  });
});
