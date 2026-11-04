import { render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { page } from "vitest/browser";
import {
  type Breakpoint,
  BreakpointProvider,
  shellLayoutFor,
  useAtLeast,
  useBreakpoint,
} from "./useBreakpoint.tsx";

let renders = 0;

function Probe() {
  const bp = useBreakpoint();
  renders += 1;
  return (
    <output aria-label="breakpoint">
      {bp.width}|{bp.short ? "short" : "tall"}|{bp.coarse ? "coarse" : "fine"}|{bp.large ? "large" : "normal"}
    </output>
  );
}

function AtLeastProbe() {
  return <output aria-label="docked">{useAtLeast("l") ? "docked" : "drawer"}</output>;
}

const reading = () => screen.getByLabelText("breakpoint").textContent;

afterEach(async () => {
  await page.viewport(414, 896);
});

describe("useBreakpoint", () => {
  it("reports the width class of the viewport and follows resizes", async () => {
    const cases: readonly [number, number, string][] = [
      [360, 740, "xs|tall"],
      [600, 800, "s|tall"],
      [800, 900, "m|tall"],
      [1200, 900, "l|tall"],
      [1600, 900, "xl|tall"],
      [2200, 1200, "xl|tall"],
    ];
    render(<Probe />);
    for (const [width, height, expected] of cases) {
      await page.viewport(width, height);
      await waitFor(() =>
        expect(reading()?.startsWith(expected), `${width}x${height}: ${reading()}`).toBe(true),
      );
    }
  });

  it("flags short heights and large widths", async () => {
    render(<Probe />);
    await page.viewport(740, 360);
    await waitFor(() => expect(reading()).toBe("s|short|fine|normal"));
    await page.viewport(1000, 479);
    await waitFor(() => expect(reading()).toBe("m|short|fine|normal"));
    await page.viewport(1000, 480);
    await waitFor(() => expect(reading()).toBe("m|tall|fine|normal"));
    await page.viewport(1920, 1080);
    await waitFor(() => expect(reading()).toBe("xl|tall|fine|large"));
    await page.viewport(1919, 1080);
    await waitFor(() => expect(reading()).toBe("xl|tall|fine|normal"));
  });

  it("changes at the exact breakpoint widths", async () => {
    render(<Probe />);
    const edges: readonly [number, string][] = [
      [479, "xs"],
      [480, "s"],
      [767, "s"],
      [768, "m"],
      [1099, "m"],
      [1100, "l"],
      [1439, "l"],
      [1440, "xl"],
    ];
    for (const [width, expected] of edges) {
      await page.viewport(width, 800);
      await waitFor(() => expect(reading()?.split("|")[0], `${width}`).toBe(expected));
    }
  });

  it("re-renders only when a class changes, not on every resized pixel", async () => {
    await page.viewport(900, 800);
    render(<Probe />);
    await waitFor(() => expect(reading()).toContain("m|"));
    const before = renders;
    for (const width of [910, 920, 930, 940, 950]) await page.viewport(width, 800);
    expect(reading()).toContain("m|");
    expect(renders).toBe(before);
  });

  it("exposes `useAtLeast` for the dock decision", async () => {
    render(<AtLeastProbe />);
    await page.viewport(1000, 800);
    await waitFor(() => expect(screen.getByLabelText("docked").textContent).toBe("drawer"));
    await page.viewport(1200, 800);
    await waitFor(() => expect(screen.getByLabelText("docked").textContent).toBe("docked"));
  });

  it("can be overridden for a subtree", () => {
    render(
      <BreakpointProvider value={{ width: "s", coarse: true, short: true }}>
        <Probe />
      </BreakpointProvider>,
    );
    expect(reading()).toBe("s|short|coarse|normal");
  });
});

describe("shellLayoutFor", () => {
  const at = (width: Breakpoint["width"], extra: Partial<Breakpoint> = {}): Breakpoint => ({
    width,
    short: false,
    coarse: false,
    large: false,
    ...extra,
  });

  it("docks everything on XL and collapses the tool sets to a rail on L", () => {
    expect(shellLayoutFor(at("xl"))).toEqual({
      menu: "bar",
      quickAccess: "row",
      fileTabs: "strip",
      tools: "dock",
      palettes: "dock",
      commandLine: "floating",
      statusBar: "full",
      dialogs: "dialog",
      splitters: true,
    });
    const l = shellLayoutFor(at("l"));
    expect(l.tools).toBe("rail");
    expect(l.palettes).toBe("dock");
    expect(l.statusBar).toBe("compact");
    expect(l.menu).toBe("bar");
  });

  it("moves palettes to a drawer and the menu to a button on M", () => {
    expect(shellLayoutFor(at("m"))).toEqual({
      menu: "button",
      quickAccess: "row",
      fileTabs: "strip",
      tools: "rail",
      palettes: "drawer",
      commandLine: "floating",
      statusBar: "compact",
      dialogs: "dialog",
      splitters: false,
    });
  });

  it("uses header controls and drawers on S", () => {
    expect(shellLayoutFor(at("s"))).toEqual({
      menu: "button",
      quickAccess: "header",
      fileTabs: "dropdown",
      tools: "drawer",
      palettes: "drawer",
      commandLine: "docked-row",
      statusBar: "aids",
      dialogs: "dialog",
      splitters: false,
    });
  });

  it("uses a bottom bar and sheets on XS", () => {
    expect(shellLayoutFor(at("xs"))).toMatchObject({
      tools: "bottom-bar",
      palettes: "bottom-drawer",
      statusBar: "bottom-bar",
      commandLine: "docked-row",
      dialogs: "sheet",
    });
  });

  it("drops rows and the bottom bar on short viewports", () => {
    const xsShort = shellLayoutFor(at("xs", { short: true }));
    expect(xsShort).toMatchObject({
      tools: "drawer",
      palettes: "drawer",
      statusBar: "aids",
      dialogs: "sheet",
    });
    const mShort = shellLayoutFor(at("m", { short: true }));
    expect(mShort).toMatchObject({ quickAccess: "header", fileTabs: "dropdown", commandLine: "docked-row" });
    expect(mShort.dialogs).toBe("sheet");
  });

  it("never offers splitters to a coarse pointer", () => {
    expect(shellLayoutFor(at("xl", { coarse: true })).splitters).toBe(false);
  });
});
