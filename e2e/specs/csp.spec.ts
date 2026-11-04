// The production bundle must run under the strict Content-Security-Policy of an embedding host:
//   default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self'; worker-src 'self'; img-src 'self' data:
// support/csp-server.ts serves apps/web/dist with that header. No violation may be reported, either as a
// console error or as a `securitypolicyviolation` event.
import { expect, type Page, test } from "@playwright/test";
import { isConsoleError } from "../support/console.ts";
import { CSP } from "../support/csp.ts";

const ORIGIN = `http://127.0.0.1:${process.env.BIDCAD_CSP_PORT ?? 47313}`;

test.use({ baseURL: ORIGIN });

/** Records every CSP violation the page reports, and every console error. */
async function watch(page: Page): Promise<{
  /** Violations of the current document; call before navigating away and keep what it returns. */
  violations: () => Promise<string[]>;
  problems: string[];
}> {
  const problems: string[] = [];
  page.on("pageerror", (error) => problems.push(error.message));
  page.on("console", (message) => {
    if (isConsoleError(message)) problems.push(message.text());
  });
  await page.addInitScript(() => {
    const seen: string[] = [];
    Object.defineProperty(window, "__cspViolations", { value: seen });
    document.addEventListener("securitypolicyviolation", (event) => {
      seen.push(`${event.violatedDirective} ${event.blockedURI}`);
    });
  });
  const violations = () =>
    page.evaluate(() => (window as unknown as { __cspViolations: string[] }).__cspViolations.slice());
  return { violations, problems };
}

test("serves the bundle with the strict policy", async ({ page }) => {
  const response = await page.goto("/");
  expect(response?.headers()["content-security-policy"]).toBe(CSP);
  await expect(page.getByRole("menubar", { name: "Main menu" })).toBeVisible();
});

test("the violation detector really detects an inline style (negative control)", async ({ page }) => {
  const { violations } = await watch(page);
  await page.goto("/");
  await page.evaluate(() => {
    const style = document.createElement("style");
    style.textContent = "body { outline: 1px solid red }";
    document.head.append(style);
  });
  await expect.poll(violations).not.toEqual([]);
});

test("runs the whole shell with no CSP violation", async ({ page }) => {
  const { violations, problems } = await watch(page);
  await page.goto("/");
  await expect(page).toHaveTitle("BidCad");
  const root = page.locator(".bidcad-root:not(.bidcad-portal)");
  await expect(root).toBeVisible();

  // The external stylesheet applied (style-src 'self'): tokens exist and the layout is the grid.
  expect(
    await root.evaluate((element) => getComputedStyle(element).getPropertyValue("--bc-text").trim()),
  ).not.toBe("");
  const canvasBox = await page.locator("canvas#bc-canvas").boundingBox();
  expect(canvasBox?.width).toBeGreaterThan(300);
  // The engine worker (worker-src 'self') runs its wasm ('wasm-unsafe-eval') and answers.
  await expect(page.getByTestId("canvas-host")).toHaveAttribute("data-engine", "ready", { timeout: 30_000 });

  // Menus and tooltips (Radix portals, positioned through CSSOM).
  await page.getByRole("menuitem", { name: "File" }).click();
  await expect(page.getByRole("menu")).toBeVisible();
  await page.keyboard.press("Escape");
  await page.getByRole("button", { name: "Change language" }).hover();
  await expect(page.getByRole("tooltip")).toBeVisible();

  // Theme, lazy catalog chunk (same-origin dynamic import), persistence.
  const initial = await root.getAttribute("data-theme");
  const next = initial === "light" ? "dark" : "light";
  await page.getByRole("button", { name: `Switch to ${next} theme` }).click();
  await expect(root).toHaveAttribute("data-theme", next);
  await page.getByRole("button", { name: "Change language" }).click();
  await expect(page.getByRole("menuitem", { name: "Archivo" })).toBeVisible();
  // Back to English: the rest of the run (and the stored choice) is in the launch language.
  await page.getByRole("button", { name: "Cambiar idioma" }).click();
  await expect(page.getByRole("menuitem", { name: "File" })).toBeVisible();

  // Splitter resize writes inline sizes through CSSOM, not through style attributes in markup.
  const splitter = page.getByRole("separator", { name: "Resize tool sets" });
  await splitter.focus();
  await page.keyboard.press("ArrowRight");

  const reported = await violations();
  await page.reload();
  await expect(root).toHaveAttribute("data-theme", next);
  // Let the reloaded page finish starting its engine before leaving it: navigating away while the worker
  // or the wasm is still downloading makes WebKit log a cancelled load as an "access control checks"
  // console error, which is the browser reporting the abort, not a policy problem.
  await expect(page.getByTestId("canvas-host")).toHaveAttribute("data-engine", "ready", { timeout: 30_000 });

  reported.push(...(await violations()));
  await page.goto("/no-such-page");
  await expect(page.getByRole("heading", { name: "Page not found" })).toBeVisible();

  reported.push(...(await violations()));
  expect(reported).toEqual([]);
  expect(problems).toEqual([]);
});
