// QA-2 regression specs, dialogs on small viewports (docs/qa/qa-2-responsive.md). A dialog is opened in a
// desktop-size window and the window is then resized to the viewport under test (a phone turned sideways, a
// browser zoomed to 200 %): the dialog must stay fully inside the viewport, with its buttons reachable.
import { expect, type Page, test } from "@playwright/test";
import {
  BREAKPOINTS,
  bug,
  clickMenu,
  closeDialogs,
  dialogProblems,
  dialogReady,
  openAt,
  resizeTo,
  type Size,
} from "../../support/qa2.ts";

const DESKTOP = { width: 1440, height: 900 };

interface DialogCase {
  readonly name: string;
  readonly menu: readonly string[];
  readonly title: RegExp;
}

const DIALOGS: readonly DialogCase[] = [
  { name: "Layers", menu: ["Format", "Layers"], title: /Layer Properties Manager/ },
  { name: "Lineweight", menu: ["Format", "Lineweight..."], title: /^Lineweight$/ },
  { name: "Text Style", menu: ["Format", "Text Style..."], title: /^Text Style$/ },
  { name: "Dimension Style", menu: ["Format", "Dimension Style..."], title: /Dimension Style Manager/ },
  { name: "Table Style", menu: ["Format", "Table Style..."], title: /^Table Style$/ },
  { name: "Drafting Settings", menu: ["Tools", "Drafting Settings..."], title: /^Drafting Settings$/ },
  { name: "Keyboard Shortcuts", menu: ["Tools", "Keyboard Shortcuts..."], title: /^Keyboard Shortcuts$/ },
  { name: "Options", menu: ["Tools", "Options..."], title: /^Options$/ },
  { name: "Hatch", menu: ["Draw", "Hatch..."], title: /Hatch and Gradient/ },
  { name: "Insert Table", menu: ["Draw", "Table..."], title: /^Insert Table$/ },
  { name: "Insert Block", menu: ["Insert", "Block..."], title: /^Insert Block$/ },
  { name: "Command Reference", menu: ["Help", "Command Reference"], title: /^Command Reference$/ },
];

/** Opens a dialog in a desktop window, then resizes to `size` and returns what is wrong with its fit. */
async function problemsAt(page: Page, dialog: DialogCase, size: Size): Promise<string[]> {
  await resizeTo(page, DESKTOP);
  await clickMenu(page, dialog.menu);
  await dialogReady(page, dialog.title);
  await resizeTo(page, size);
  const problems = await dialogProblems(page);
  await closeDialogs(page);
  return problems;
}

for (const dialog of DIALOGS) {
  bug(
    `QA2-010 the ${dialog.name} dialog fits a phone held sideways (740x360) and a 200 % zoomed window (720x450)`,
    async ({ page }) => {
      await openAt(page, DESKTOP);
      expect(await problemsAt(page, dialog, { width: 740, height: 360 }), "740x360").toEqual([]);
      expect(await problemsAt(page, dialog, { width: 720, height: 450 }), "720x450").toEqual([]);
    },
  );
}

test.describe("Spanish", () => {
  test.use({ locale: "es-ES" });
  bug(
    "QA2-010 the Spanish Keyboard Shortcuts dialog fits a phone held sideways (740x360)",
    async ({ page }) => {
      await openAt(page, DESKTOP);
      await clickMenu(page, ["Herramientas", "Atajos de teclado..."]);
      await dialogReady(page, /Atajos de teclado/);
      await resizeTo(page, { width: 740, height: 360 });
      expect(await dialogProblems(page)).toEqual([]);
    },
  );
});

// The contract per breakpoint: every dialog opened there is fully inside the viewport, or scrolls inside it
// with its buttons reachable. `dialogsHold` marks the breakpoints where the current build already satisfies it.
const SAMPLE = ["Layers", "Lineweight", "Keyboard Shortcuts", "Hatch", "Table Style"];
// One test per breakpoint and dialog: a single slow dialog (the engine answers late on a busy machine) can
// then only use its own test budget, never the budget of the other dialogs.
for (const bp of BREAKPOINTS) {
  const run = bp.dialogsHold ? test : bug;
  for (const dialog of DIALOGS.filter((d) => SAMPLE.includes(d.name))) {
    run(
      `QA2-BP ${bp.id} (${bp.width}x${bp.height}) the ${dialog.name} dialog fits the viewport`,
      async ({ page }) => {
        await openAt(page, DESKTOP);
        expect(await problemsAt(page, dialog, bp)).toEqual([]);
      },
    );
  }
}
