// Smoke test of the production bundle: the shell loads with its engine, the 11 menus exist, the theme
// toggle works and persists, cross-origin isolation headers are served, and nothing logs errors.
import { expect, test } from "@playwright/test";
import { isConsoleError } from "../support/console.ts";

const MENUS = [
  "File",
  "Edit",
  "View",
  "Insert",
  "Format",
  "Tools",
  "Draw",
  "Dimension",
  "Modify",
  "3D",
  "Window",
  "Help",
];

test("serves the app with cross-origin isolation headers", async ({ page }) => {
  const response = await page.goto("/");
  expect(response).not.toBeNull();
  const headers = response?.headers() ?? {};
  expect(headers["cross-origin-opener-policy"]).toBe("same-origin");
  expect(headers["cross-origin-embedder-policy"]).toBe("require-corp");
  expect(await page.evaluate(() => crossOriginIsolated)).toBe(true);
  expect(await page.evaluate(() => typeof SharedArrayBuffer)).toBe("function");
});

test("loads the workbench shell without console errors", async ({ page }) => {
  const problems: string[] = [];
  page.on("pageerror", (error) => problems.push(error.message));
  page.on("console", (message) => {
    if (isConsoleError(message)) problems.push(message.text());
  });
  await page.goto("/");
  await expect(page).toHaveTitle("BidCad");

  const menubar = page.getByRole("menubar", { name: "Main menu" });
  await expect(menubar.getByRole("menuitem")).toHaveText(MENUS);

  await expect(page.locator("canvas#bc-canvas")).toBeVisible();
  await expect(page.getByTestId("canvas-host")).toHaveAttribute("data-engine", "ready", { timeout: 30_000 });
  await expect(page.getByRole("log", { name: "Command history" })).toBeVisible();
  await expect(page.getByRole("textbox", { name: "Command line" })).toBeVisible();
  await expect(page.getByRole("group", { name: "Drafting modes" }).getByRole("button")).toHaveText([
    "SNAP",
    "GRID",
    "ORTHO",
    "POLAR",
    "OSNAP",
    "OTRACK",
    "DYN",
    "LWT",
    "QP",
  ]);
  await expect(page.getByRole("heading", { name: "Layers" })).toBeVisible();
  await expect(page.getByRole("heading", { name: "Properties" })).toBeVisible();
  expect(problems).toEqual([]);
});

test("opens a menu generated from the engine's registry", async ({ page }) => {
  await page.goto("/");
  await expect(page.getByTestId("canvas-host")).toHaveAttribute("data-engine", "ready", { timeout: 30_000 });
  await page.getByRole("menuitem", { name: "Edit" }).click();
  await expect(page.getByRole("menu")).toBeVisible();
  await expect(page.getByRole("menuitem", { name: /Select All/ })).toBeEnabled();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("menu")).toBeHidden();
});

test("theme toggle switches and persists across reloads, on the workbench root only", async ({ page }) => {
  await page.emulateMedia({ colorScheme: "dark" });
  await page.goto("/");
  const root = page.locator(".bidcad-root:not(.bidcad-portal)");
  // Nothing is stored yet: the workbench is dark, whatever the system prefers.
  const first = "light";
  const second = "dark";
  await expect(root).toHaveAttribute("data-theme", second);
  const readCanvas = () =>
    root.evaluate((element) => getComputedStyle(element).getPropertyValue("--bc-canvas").trim());
  const canvasBefore = await readCanvas();

  await page.getByRole("button", { name: `Switch to ${first} theme` }).click();
  await expect(root).toHaveAttribute("data-theme", first);
  expect(await readCanvas()).not.toBe(canvasBefore);
  // The host document is never themed by the workbench.
  await expect(page.locator("html")).not.toHaveAttribute("data-theme", /.+/);

  await page.reload();
  await expect(root).toHaveAttribute("data-theme", first);
  await page.getByRole("button", { name: `Switch to ${second} theme` }).click();
  await expect(root).toHaveAttribute("data-theme", second);
  expect(await readCanvas()).toBe(canvasBefore);
});

// A Spanish browser still opens BidCad in English (R-43); Spanish is an optional language in Options.
test.describe("language with a Spanish browser", () => {
  test.use({ locale: "es-ES" });

  test("opens in English, switches to Spanish in Options and back", async ({ page }) => {
    const scope = page.locator(".bidcad-root:not(.bidcad-portal)");
    await page.goto("/");
    await expect(page.getByRole("menuitem", { name: "File", exact: true })).toBeVisible();
    await expect(page.getByRole("textbox", { name: "Command line" })).toBeVisible();
    await expect(scope).toHaveAttribute("lang", "en");
    await expect(page.getByTestId("canvas-host")).toHaveAttribute("data-engine", "ready", {
      timeout: 30_000,
    });

    const openOptions = async (menu: string, item: string, title: string, tab: string) => {
      await page.getByRole("menuitem", { name: menu, exact: true }).click();
      await page.getByRole("menuitem", { name: item }).click();
      const dialog = page.getByRole("dialog", { name: title });
      await dialog.getByRole("tab", { name: tab }).click();
      return dialog;
    };

    let dialog = await openOptions("Tools", "Options...", "Options", "User Preferences");
    await dialog.getByRole("combobox", { name: "Language" }).click();
    await page.getByRole("option", { name: "Español" }).click();
    await dialog.getByRole("button", { name: "OK" }).click();
    await expect(scope).toHaveAttribute("lang", "es");
    // <html lang> belongs to the page, not to the workbench.
    await expect(page.locator("html")).toHaveAttribute("lang", "en");
    await expect(page.getByRole("menuitem", { name: "Archivo", exact: true })).toBeVisible();
    await expect(page.getByRole("textbox", { name: "Línea de comandos" })).toBeVisible();

    dialog = await openOptions("Herramientas", "Opciones...", "Opciones", "Preferencias de usuario");
    await dialog.getByRole("combobox", { name: "Idioma" }).click();
    await page.getByRole("option", { name: "English" }).click();
    await dialog.getByRole("button", { name: "Aceptar" }).click();
    await expect(scope).toHaveAttribute("lang", "en");
    await expect(page.getByRole("menuitem", { name: "File", exact: true })).toBeVisible();
  });
});

test("shows the 404 page for unknown routes", async ({ page }) => {
  await page.goto("/no-such-page");
  await expect(page.getByRole("heading", { name: "Page not found" })).toBeVisible();
  await page.getByRole("link", { name: "Back to the workbench" }).click();
  await expect(page.locator("canvas#bc-canvas")).toBeVisible();
});

test("resizes the tool sets panel with the keyboard", async ({ page }) => {
  await page.goto("/");
  const splitter = page.getByRole("separator", { name: "Resize tool sets" });
  const before = Number(await splitter.getAttribute("aria-valuenow"));
  await splitter.focus();
  await page.keyboard.press("ArrowRight");
  await expect(splitter).toHaveAttribute("aria-valuenow", String(before + 8));
  await page.reload();
  await expect(page.getByRole("separator", { name: "Resize tool sets" })).toHaveAttribute(
    "aria-valuenow",
    String(before + 8),
  );
});
