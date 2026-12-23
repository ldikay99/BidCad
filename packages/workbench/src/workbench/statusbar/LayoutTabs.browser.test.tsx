import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { page } from "vitest/browser";
import "../../../test/styles.ts";
import { workbenchEngine } from "../../../test/engine.ts";
import { resetStorage } from "../../../test/helpers.ts";
import { paramsOf, renderWithEngine } from "../../../test/render.tsx";

const SHEETS = Array.from({ length: 12 }, (_, i) => `G-${String(i + 1).padStart(3, "0")} Plan`);

/** A drawing with Model and these sheets. */
function drawing(sheets: string[]) {
  const engine = workbenchEngine();
  engine.handle("query.tables", () => ({
    value: {
      layers: [],
      linetypes: [],
      textStyles: [],
      dimStyles: [],
      mleaderStyles: [],
      tableStyles: [],
      mlineStyles: [],
      blocks: [],
      layouts: ["Model", ...sheets].map((name, tabOrder) => ({ name, tabOrder })),
      current: { layer: "0", linetype: "ByLayer", textStyle: "Standard", dimStyle: "Standard" },
      revisions: { layers: 0, styles: 0, blocks: 0, layouts: 0 },
    },
  }));
  return engine;
}

beforeEach(resetStorage);
afterEach(() => page.viewport(1440, 900));

describe("LayoutTabs", () => {
  it("keeps each of many sheets on one line and lists them all behind a button", async () => {
    await page.viewport(1366, 768);
    const engine = drawing(SHEETS);
    await renderWithEngine(engine);
    const row = await screen.findByRole("tablist", { name: "Model and layouts" });
    await waitFor(() => expect(within(row).getAllByRole("tab")).toHaveLength(13));
    for (const tab of within(row).getAllByRole("tab")) {
      expect(tab.scrollWidth).toBeLessThanOrEqual(tab.clientWidth);
      expect(tab.getBoundingClientRect().height).toBeLessThan(24);
    }
    // Some of it is in sight, whatever else is in the bar.
    expect(row.clientWidth).toBeGreaterThan(60);

    await userEvent.click(await screen.findByRole("button", { name: "All the layouts" }));
    const list = await screen.findByRole("dialog", { name: "Model and layouts" });
    expect(within(list).getAllByRole("listitem")).toHaveLength(13);
    expect(within(list).getByRole("button", { name: "Model" }).getAttribute("aria-current")).toBe("true");
    await userEvent.click(within(list).getByRole("button", { name: "G-012 Plan" }));
    await waitFor(() =>
      expect(paramsOf(engine, "cmd.execute")).toEqual([{ id: "layout.set", params: { name: "G-012 Plan" } }]),
    );
    await waitFor(() => expect(screen.queryByRole("dialog", { name: "Model and layouts" })).toBeNull());
  });

  it("has no list while all of them fit", async () => {
    await page.viewport(1920, 1000);
    await renderWithEngine(drawing(["A-101"]));
    await screen.findByRole("tab", { name: "A-101" });
    expect(screen.queryByRole("button", { name: "All the layouts" })).toBeNull();
  });
});
