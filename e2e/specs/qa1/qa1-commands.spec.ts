// QA-1 regression specs (command line, menus, help, empty state). Each asserts the EXPECTED behaviour of a bug
// found by exploratory testing (docs/qa/qa-1-exploratory.md) and is tracked with `bug(...)` = test.fixme
// until the issue is fixed (QA1_RUN_FIXME=1 runs them for real; they must fail until then).
import { expect, type Page, test } from "@playwright/test";
import { canvas } from "../../support/canvas.ts";
import { bug, clickMenu, historyText } from "../../support/qa1.ts";
import { entities, history, openWorkbench, typeCommand } from "../../support/workbench.ts";

const promptLog = (page: Page) => page.getByRole("log", { name: "Command prompt" });

/** Resolves once the history has text or a dialog is open: something visible happened. */
async function somethingHappened(page: Page): Promise<void> {
  await expect
    .poll(async () => (await historyText(page)) !== "" || (await page.getByRole("dialog").count()) > 0)
    .toBe(true);
}

test("QA1-008 a number typed at the HATCH main prompt is not read as a pattern name", async ({ page }) => {
  await openWorkbench(page);
  await typeCommand(page, "hatch");
  await expect(promptLog(page)).toContainText("Pick internal point");
  await typeCommand(page, "45");
  await expect(history(page)).toContainText(
    "Pick internal point or [Select objects/Undo/seTtings/Pattern/sCale/Angle/Origin/sEparate]: 45",
  );
  await expect(history(page)).not.toContainText("Unknown pattern");
  // It says what the prompt takes instead.
  await expect(history(page)).toContainText("45 is not a point");
});

const NEEDS_INPUT: ReadonlyArray<readonly string[]> = [
  ["Format", "Layer Tools", "Make Current"],
  ["Format", "Layer Tools", "Isolate Layer"],
  ["Dimension", "Align Text", "Home"],
  ["Modify", "Break At Point"],
  ["Format", "Drawing Limits"],
  ["Draw", "Block", "Base"],
  ["Insert", "Data Link..."],
  ["File", "Import..."],
  ["Tools", "Inquiry", "Radius"],
];
for (const path of NEEDS_INPUT) {
  test(`QA1-004 ${path.join(" > ")} asks for what it needs instead of showing an engine parameter error`, async ({
    page,
  }) => {
    await openWorkbench(page);
    await clickMenu(page, path);
    await somethingHappened(page);
    expect(await historyText(page)).not.toMatch(/invalid parameters for/);
    // It waits for the person's answer: a prompt (or a dialog) is up.
    await expect
      .poll(
        async () =>
          (await page.getByRole("dialog").count()) > 0 ||
          !/^Command:\s*$/.test(((await promptLog(page).locator("p").last().textContent()) ?? "").trim()),
      )
      .toBe(true);
  });
}

for (const command of ["plot", "exportpdf", "pagesetup", "stylesmanager"]) {
  bug(
    `QA1-003 ${command.toUpperCase()} does something visible (dialog, prompt, download or a clear message)`,
    async ({ page }) => {
      await openWorkbench(page);
      await typeCommand(page, command);
      const echo = `Command: ${command.toUpperCase()}`;
      await expect(history(page)).toContainText(echo);
      await expect
        .poll(
          async () => {
            if ((await page.getByRole("dialog").count()) > 0) return true;
            const after = (await historyText(page)).split(echo).pop() ?? "";
            if (after.trim() !== "") return true;
            // The live prompt is the last paragraph of the prompt log ("Command:" when idle).
            const lastPrompt = (await promptLog(page).locator("p").last().textContent()) ?? "";
            return !/^Command:\s*$/.test(lastPrompt.trim());
          },
          { timeout: 3_000 },
        )
        .toBe(true);
    },
  );
}

test("QA1-005 Help > Time prints the drawing time information to the command history", async ({ page }) => {
  await openWorkbench(page);
  await clickMenu(page, ["Help", "Time"]);
  await expect(history(page)).toContainText("Drawing revision");
});

test("QA1-005 Help > Status prints the drawing status to the command history", async ({ page }) => {
  await openWorkbench(page);
  await clickMenu(page, ["Help", "Status"]);
  await expect(history(page)).toContainText("Command: STATUS");
  await expect
    .poll(async () => (await historyText(page)).split("Command: STATUS").pop()?.trim() ?? "")
    .not.toBe("");
});

// The engine's SYSVARS answers with a map and no report text, so cmd.start echoes only the command name: the
// engine has to return a `message` like STATUS does (follow-up for the engine owner).
bug("QA1-005 Help > List System Variables prints the variables to the command history", async ({ page }) => {
  await openWorkbench(page);
  await clickMenu(page, ["Help", "List System Variables"]);
  await expect(history(page)).toContainText("Command: SYSVARS");
  await expect
    .poll(async () => (await historyText(page)).split("Command: SYSVARS").pop()?.trim() ?? "")
    .not.toBe("");
});

test("QA1-005 Help > About BidCad opens the About window", async ({ page }) => {
  await openWorkbench(page);
  await clickMenu(page, ["Help", "About BidCad"]);
  await expect(page.getByRole("dialog", { name: /About/ })).toBeVisible();
});

test("QA1-005 Help > Keyboard Shortcuts opens the shortcuts dialog", async ({ page }) => {
  await openWorkbench(page);
  await clickMenu(page, ["Help", "Keyboard Shortcuts"]);
  await expect(page.getByRole("dialog", { name: "Keyboard Shortcuts" })).toBeVisible();
});

test("QA1-006 closing the last drawing leaves the workbench usable (no 'no drawing open' cascade)", async ({
  page,
}) => {
  await openWorkbench(page);
  await clickMenu(page, ["File", "Close All"]);
  await expect(page.getByRole("button", { name: /New Drawing/ }).first()).toBeVisible();
  await typeCommand(page, "line 0,0 5,5");
  await somethingHappened(page);
  expect(await historyText(page)).not.toMatch(/no drawing open|unknown command/);
});

test("QA1-009 MTEXT opens an in-place text editor after the two corners", async ({ page }) => {
  await openWorkbench(page);
  await typeCommand(page, "mtext 0,0 40,10");
  await expect(promptLog(page)).toContainText("MTEXT");
  await expect(page.locator('[contenteditable="true"]')).toBeVisible();
});

test("QA1-009 text typed in the in-place editor becomes the MTEXT (Ctrl+Enter), one undo step", async ({
  page,
}) => {
  await openWorkbench(page);
  const before = await entities(page);
  await typeCommand(page, "mtext 0,0 40,10");
  const editor = page.getByRole("textbox", { name: "Multiline text" });
  await expect(editor).toBeFocused();
  await page.keyboard.type("Room 101");
  await page.keyboard.press("Enter");
  await page.keyboard.type("Kitchen");
  await page.keyboard.press("Control+Enter");
  await expect(editor).toHaveCount(0);
  await expect.poll(() => entities(page)).toBe(before + 1);
  await expect(history(page)).toContainText("Room 101\\PKitchen");
  await typeCommand(page, "u");
  await expect.poll(() => entities(page)).toBe(before);
});

test("QA1-009 Esc in the in-place editor ends MTEXT without creating the text", async ({ page }) => {
  await openWorkbench(page);
  const before = await entities(page);
  await typeCommand(page, "mtext 0,0 40,10");
  const editor = page.getByRole("textbox", { name: "Multiline text" });
  await expect(editor).toBeFocused();
  await page.keyboard.type("Draft");
  await page.keyboard.press("Escape");
  await expect(editor).toHaveCount(0);
  await expect(history(page)).toContainText("*Cancel*");
  expect(await entities(page)).toBe(before);
});

test("QA1-013 the prompt names the command, not its internal id (no ARC.SCE)", async ({ page }) => {
  await openWorkbench(page);
  await clickMenu(page, ["Draw", "Arc", "Start, Center, End"]);
  await expect(promptLog(page)).toContainText("Specify start point of arc");
  await expect(promptLog(page)).not.toContainText("ARC.SCE");
});

test("QA1-013 the echo names the command, not its internal id (no ERASE.SELECTION)", async ({ page }) => {
  await openWorkbench(page);
  await typeCommand(page, "erase.selection");
  await expect(history(page)).toContainText("Command: ERASE");
  await expect(history(page)).not.toContainText("ERASE.SELECTION");
});

test("QA1-027 a drafting mode toggled from the keyboard says so on the command line", async ({ page }) => {
  await openWorkbench(page);
  await canvas(page).focus();
  await page.keyboard.press("F8");
  await expect(history(page)).toContainText(/<Ortho (on|off)>/);
  const first = (await historyText(page)).includes("<Ortho on>") ? "on" : "off";
  await page.keyboard.press("F8");
  await expect(history(page)).toContainText(`<Ortho ${first === "on" ? "off" : "on"}>`);
});

test("QA1-020 File > New shows the browser-safe shortcut Alt+N, never Ctrl+N", async ({ page }) => {
  await openWorkbench(page);
  await page.getByRole("menubar").getByRole("menuitem", { name: "File", exact: true }).click();
  const file = page.getByRole("menu").last();
  await expect(file).toContainText("Alt+N");
  await expect(file).not.toContainText("Ctrl+N");
  await expect(file).not.toContainText("Ctrl+W");
});

test("QA1-017 Delete with nothing selected is silent instead of printing an engine message", async ({
  page,
}) => {
  await openWorkbench(page);
  await canvas(page).focus();
  await page.keyboard.press("Delete");
  // The engine handles input in order: once ZOOM shows up, any answer to Delete is already in the history.
  await typeCommand(page, "zoom e");
  await expect(history(page)).toContainText("Command: ZOOM");
  await expect(history(page)).not.toContainText("is not available right now");
});
