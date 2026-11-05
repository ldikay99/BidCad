import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { page } from "vitest/browser";
import { ResponsiveHarness, settled } from "../components/responsiveHarness.tsx";
import { assertNoNativeControls } from "../testing/index.ts";
import { ColorPicker, type ColorPickerProps } from "./ColorPicker.tsx";
import { ColorSwatchButton } from "./ColorSwatchButton.tsx";
import {
  BY_BLOCK,
  BY_LAYER,
  type ColorValue,
  colorsEqual,
  hsvToRgb,
  indexColor,
  rgbColor,
} from "./colorModel.ts";
import { loadColorPicker } from "./lazyPicker.ts";

afterEach(async () => {
  await page.viewport(414, 896);
  // biome-ignore lint/suspicious/noExplicitAny: removes the stubbed platform API
  delete (window as any).EyeDropper;
});

/** The swatch's popover opens at once; the picker's code (its own chunk) fills it a moment later. */
const loaded = (dialog: HTMLElement) =>
  waitFor(() => expect(dialog.querySelector("[data-loading]")).toBeNull());

function Controlled({
  initial,
  spy,
  ...rest
}: {
  initial: ColorValue;
  spy?: { onChange?: (v: ColorValue) => void; onCommit?: (v: ColorValue, r: string) => void };
} & Partial<Omit<ColorPickerProps, "value" | "onChange" | "onCommit">>) {
  const [value, setValue] = useState(initial);
  const [preview, setPreview] = useState(initial);
  return (
    <ResponsiveHarness style={{ padding: 8 }}>
      <output data-testid="applied">{JSON.stringify(value)}</output>
      <output data-testid="preview">{JSON.stringify(preview)}</output>
      <ColorPicker
        value={value}
        onChange={(v) => {
          setPreview(v);
          spy?.onChange?.(v);
        }}
        onCommit={(v, reason) => {
          setValue(v);
          spy?.onCommit?.(v, reason);
        }}
        {...rest}
      />
    </ResponsiveHarness>
  );
}

function Host({ value }: { value: ColorValue }) {
  return (
    <ResponsiveHarness>
      <ColorPicker value={value} />
    </ResponsiveHarness>
  );
}

const applied = () => JSON.parse(screen.getByTestId("applied").textContent ?? "null") as ColorValue;
const preview = () => JSON.parse(screen.getByTestId("preview").textContent ?? "null") as ColorValue;
const header = () =>
  screen.getByRole("group", { name: "Colour" }).querySelector(".bc-color-current")?.textContent;

describe("ColorPicker: index colours", () => {
  it("is a named group that describes the current colour and offers all 255 index colours in one grid", () => {
    render(<Controlled initial={indexColor(1)} />);
    expect(screen.getByRole("group", { name: "Colour" })).toBeTruthy();
    expect(header()).toBe("Index 1, Red");
    const grid = screen.getByRole("grid", { name: "Index colours" });
    expect(within(grid).getAllByRole("gridcell")).toHaveLength(255);
    expect(within(grid).getAllByRole("rowgroup")).toHaveLength(3);
    expect(within(grid).getByRole("gridcell", { name: "Index 1, Red" }).getAttribute("aria-selected")).toBe(
      "true",
    );
    expect(within(grid).getByRole("gridcell", { name: "Index 20" })).toBeTruthy();
    expect(within(grid).getByRole("gridcell", { name: "Index 255" })).toBeTruthy();
    expect(
      within(grid)
        .getAllByRole("gridcell")
        .filter((c) => c.getAttribute("aria-selected") === "true"),
    ).toHaveLength(1);
  });

  it("paints each cell with its palette colour", () => {
    render(<Controlled initial={indexColor(1)} />);
    const grid = screen.getByRole("grid", { name: "Index colours" });
    expect(
      getComputedStyle(within(grid).getByRole("gridcell", { name: "Index 5, Blue" })).backgroundColor,
    ).toBe("rgb(0, 0, 255)");
    expect(getComputedStyle(within(grid).getByRole("gridcell", { name: "Index 12" })).backgroundColor).toBe(
      "rgb(165, 0, 0)",
    );
  });

  it("picks with a click: previews and applies once, as a pick", async () => {
    const onChange = vi.fn();
    const onCommit = vi.fn();
    render(<Controlled initial={indexColor(1)} spy={{ onChange, onCommit }} />);
    await userEvent.click(screen.getByRole("gridcell", { name: "Index 5, Blue" }));
    expect(onChange).toHaveBeenLastCalledWith({ kind: "index", index: 5 });
    expect(onCommit).toHaveBeenCalledTimes(1);
    expect(onCommit).toHaveBeenLastCalledWith({ kind: "index", index: 5 }, "pick");
    expect(applied()).toEqual({ kind: "index", index: 5 });
    expect(header()).toBe("Index 5, Blue");
  });

  it("has one tab stop, moves with the arrow keys across sections and picks with Enter or Space", async () => {
    const onCommit = vi.fn();
    render(<Controlled initial={indexColor(3)} spy={{ onCommit }} />);
    const grid = screen.getByRole("grid", { name: "Index colours" });
    const stops = within(grid)
      .getAllByRole("gridcell")
      .filter((c) => c.getAttribute("tabindex") === "0");
    expect(stops.map((c) => c.getAttribute("aria-label"))).toEqual(["Index 3, Green"]);

    stops[0]?.focus();
    await userEvent.keyboard("{ArrowRight}");
    expect(document.activeElement?.getAttribute("aria-label")).toBe("Index 4, Cyan");
    await userEvent.keyboard("{ArrowLeft}{ArrowLeft}{ArrowLeft}{ArrowLeft}");
    expect(document.activeElement?.getAttribute("aria-label")).toBe("Index 1, Red");
    // Down from the standard row lands in the greys, then in the generated range.
    await userEvent.keyboard("{ArrowDown}");
    expect(document.activeElement?.getAttribute("aria-label")).toBe("Index 250");
    await userEvent.keyboard("{ArrowDown}");
    expect(document.activeElement?.getAttribute("aria-label")).toBe("Index 10");
    await userEvent.keyboard("{ArrowDown}");
    expect(document.activeElement?.getAttribute("aria-label")).toBe("Index 11");
    await userEvent.keyboard("{ArrowRight}");
    expect(document.activeElement?.getAttribute("aria-label")).toBe("Index 21");
    await userEvent.keyboard("{ArrowUp}{ArrowUp}");
    expect(document.activeElement?.getAttribute("aria-label")).toBe("Index 251");
    await userEvent.keyboard("{ArrowUp}");
    expect(document.activeElement?.getAttribute("aria-label")).toBe("Index 2, Yellow");
    await userEvent.keyboard("{ArrowDown}");
    expect(document.activeElement?.getAttribute("aria-label")).toBe("Index 251");
    await userEvent.keyboard("{End}");
    expect(document.activeElement?.getAttribute("aria-label")).toBe("Index 255");
    await userEvent.keyboard("{Home}");
    expect(document.activeElement?.getAttribute("aria-label")).toBe("Index 250");
    await userEvent.keyboard("{Control>}{End}{/Control}");
    expect(document.activeElement?.getAttribute("aria-label")).toBe("Index 249");
    await userEvent.keyboard("{Enter}");
    expect(onCommit).toHaveBeenLastCalledWith({ kind: "index", index: 249 }, "pick");
    await userEvent.keyboard("{Control>}{Home}{/Control}");
    expect(document.activeElement?.getAttribute("aria-label")).toBe("Index 1, Red");
    await userEvent.keyboard(" ");
    expect(onCommit).toHaveBeenLastCalledWith({ kind: "index", index: 1 }, "pick");
    // Still a single tab stop after all the moving.
    expect(
      within(grid)
        .getAllByRole("gridcell")
        .filter((c) => c.getAttribute("tabindex") === "0"),
    ).toHaveLength(1);
  });

  it("uses 24 hue columns on a desktop and 12 on a phone", async () => {
    await page.viewport(1440, 900);
    const wide = render(<Controlled initial={indexColor(1)} />);
    const grid = screen.getByRole("grid", { name: "Index colours" });
    expect(grid.style.getPropertyValue("--bc-grid-columns")).toBe("24");
    const cell = within(grid).getByRole("gridcell", { name: "Index 40" }).getBoundingClientRect();
    expect(cell.width).toBeGreaterThanOrEqual(11);
    wide.unmount();
    await page.viewport(360, 740);
    render(<Controlled initial={indexColor(1)} />);
    const narrow = screen.getByRole("grid", { name: "Index colours" });
    expect(narrow.style.getPropertyValue("--bc-grid-columns")).toBe("12");
    const phoneCell = within(narrow).getByRole("gridcell", { name: "Index 40" }).getBoundingClientRect();
    expect(phoneCell.width).toBeGreaterThanOrEqual(22);
    expect(phoneCell.height).toBeGreaterThanOrEqual(22);
    expect(narrow.getBoundingClientRect().right).toBeLessThanOrEqual(360);
  });

  it("takes an index number, previews while typing, applies on Enter, and refuses nonsense", async () => {
    const onChange = vi.fn();
    const onCommit = vi.fn();
    render(<Controlled initial={indexColor(1)} spy={{ onChange, onCommit }} />);
    const field = screen.getByRole("textbox", { name: "Index" });
    await userEvent.clear(field);
    await userEvent.type(field, "300");
    expect(field.getAttribute("aria-invalid")).toBe("true");
    expect(onCommit).not.toHaveBeenCalled();
    await userEvent.clear(field);
    await userEvent.type(field, "20");
    expect(onChange).toHaveBeenLastCalledWith({ kind: "index", index: 20 });
    expect(onCommit).not.toHaveBeenCalled();
    await userEvent.keyboard("{Enter}");
    expect(onCommit).toHaveBeenCalledTimes(1);
    expect(onCommit).toHaveBeenLastCalledWith({ kind: "index", index: 20 }, "adjust");
    await userEvent.keyboard("{ArrowUp}");
    expect(onChange).toHaveBeenLastCalledWith({ kind: "index", index: 21 });
    await userEvent.keyboard("{Shift>}{ArrowDown}{/Shift}");
    expect(onChange).toHaveBeenLastCalledWith({ kind: "index", index: 11 });
  });
});

describe("ColorPicker: ByLayer, ByBlock and recent colours", () => {
  it("offers ByLayer and ByBlock as pressed buttons that apply at once", async () => {
    const onCommit = vi.fn();
    render(<Controlled initial={BY_LAYER} spy={{ onCommit }} />);
    const byLayer = screen.getByRole("button", { name: "ByLayer" });
    const byBlock = screen.getByRole("button", { name: "ByBlock" });
    expect(byLayer.getAttribute("aria-pressed")).toBe("true");
    expect(byBlock.getAttribute("aria-pressed")).toBe("false");
    expect(header()).toBe("ByLayer");
    await userEvent.click(byBlock);
    expect(onCommit).toHaveBeenLastCalledWith({ kind: "byblock" }, "pick");
    expect(byBlock.getAttribute("aria-pressed")).toBe("true");
    expect(byLayer.getAttribute("aria-pressed")).toBe("false");
  });

  it("can hide either one", () => {
    render(<Controlled initial={indexColor(1)} allowByBlock={false} />);
    expect(screen.getByRole("button", { name: "ByLayer" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "ByBlock" })).toBeNull();
  });

  it("shows the resolved colour of ByLayer in the preview, and a checkerboard when unresolved", () => {
    const view = render(<Controlled initial={BY_LAYER} resolvedColor={indexColor(5)} />);
    const preview = () =>
      screen.getByRole("group", { name: "Colour" }).querySelector(".bc-color-preview") as HTMLElement;
    expect(getComputedStyle(preview()).backgroundColor).toBe("rgb(0, 0, 255)");
    view.unmount();
    render(<Controlled initial={BY_LAYER} />);
    expect(preview().hasAttribute("data-unresolved")).toBe(true);
  });

  it("lists recent colours (at most 12), applies one on click and moves with the arrow keys", async () => {
    const recent: ColorValue[] = [
      indexColor(1),
      indexColor(30),
      rgbColor({ r: 10, g: 20, b: 30 }),
      BY_LAYER,
      ...Array.from({ length: 12 }, (_, i) => indexColor(100 + i)),
    ];
    const onCommit = vi.fn();
    render(<Controlled initial={indexColor(7)} recent={recent} spy={{ onCommit }} />);
    const row = screen.getByRole("group", { name: "Recent colours" });
    const items = within(row).getAllByRole("button");
    expect(items).toHaveLength(12);
    expect(items[2]?.getAttribute("aria-label")).toBe("Red 10, green 20, blue 30 (#0A141E)");
    expect(items.filter((b) => b.getAttribute("tabindex") === "0")).toHaveLength(1);
    items[0]?.focus();
    await userEvent.keyboard("{ArrowRight}{ArrowRight}");
    expect(document.activeElement).toBe(items[2]);
    await userEvent.keyboard("{Enter}");
    expect(onCommit).toHaveBeenLastCalledWith({ kind: "rgb", r: 10, g: 20, b: 30 }, "pick");
    await userEvent.keyboard("{End}");
    expect(document.activeElement).toBe(items[11]);
  });

  it("shows no recent row without recent colours", () => {
    render(<Controlled initial={indexColor(7)} />);
    expect(screen.queryByRole("group", { name: "Recent colours" })).toBeNull();
  });
});

describe("ColorPicker: true colour", () => {
  async function openTrueColor() {
    await userEvent.click(screen.getByRole("tab", { name: "True colour" }));
  }

  it("opens on the True colour tab for a true colour, on Index otherwise, and switches with the keyboard", async () => {
    const view = render(<Controlled initial={rgbColor({ r: 1, g: 2, b: 3 })} />);
    expect(screen.getByRole("tab", { name: "True colour" }).getAttribute("aria-selected")).toBe("true");
    view.unmount();
    render(<Controlled initial={indexColor(1)} />);
    expect(screen.getByRole("tab", { name: "Index colour" }).getAttribute("aria-selected")).toBe("true");
    screen.getByRole("tab", { name: "Index colour" }).focus();
    await userEvent.keyboard("{ArrowRight}");
    expect(screen.getByRole("tab", { name: "True colour" }).getAttribute("aria-selected")).toBe("true");
    expect(screen.getByRole("slider", { name: "Hue" })).toBeTruthy();
  });

  it("types a hex value: live preview while valid, applied on Enter, refused when malformed", async () => {
    const onChange = vi.fn();
    const onCommit = vi.fn();
    render(<Controlled initial={rgbColor({ r: 0, g: 0, b: 0 })} spy={{ onChange, onCommit }} />);
    const hex = screen.getByRole("textbox", { name: "Hex" });
    await userEvent.clear(hex);
    await userEvent.type(hex, "33669");
    expect(hex.getAttribute("aria-invalid")).toBe("true");
    await userEvent.type(hex, "9");
    expect(hex.getAttribute("aria-invalid")).toBeNull();
    expect(preview()).toEqual({ kind: "rgb", r: 0x33, g: 0x66, b: 0x99 });
    expect(onCommit).not.toHaveBeenCalled();
    await userEvent.keyboard("{Enter}");
    expect(onCommit).toHaveBeenCalledTimes(1);
    expect(onCommit).toHaveBeenLastCalledWith({ kind: "rgb", r: 0x33, g: 0x66, b: 0x99 }, "adjust");
    expect(applied()).toEqual({ kind: "rgb", r: 0x33, g: 0x66, b: 0x99 });
    await userEvent.clear(hex);
    await userEvent.type(hex, "#abc{Enter}");
    expect(applied()).toEqual({ kind: "rgb", r: 0xaa, g: 0xbb, b: 0xcc });
  });

  it("applies on blur too, and only once", async () => {
    const onCommit = vi.fn();
    render(<Controlled initial={rgbColor({ r: 0, g: 0, b: 0 })} spy={{ onCommit }} />);
    const red = screen.getByRole("textbox", { name: "Red" });
    await userEvent.clear(red);
    await userEvent.type(red, "128");
    await userEvent.tab();
    expect(onCommit).toHaveBeenCalledTimes(1);
    expect(onCommit).toHaveBeenLastCalledWith({ kind: "rgb", r: 128, g: 0, b: 0 }, "adjust");
    // Tabbing through a field without editing it applies nothing.
    screen.getByRole("textbox", { name: "Red" }).focus();
    await userEvent.tab();
    expect(onCommit).toHaveBeenCalledTimes(1);
  });

  it("edits RGB and HSL channels, which stay consistent with each other", async () => {
    render(<Controlled initial={rgbColor({ r: 255, g: 0, b: 0 })} />);
    expect((screen.getByRole("textbox", { name: "Hue" }) as HTMLInputElement).value).toBe("0");
    expect((screen.getByRole("textbox", { name: "Saturation" }) as HTMLInputElement).value).toBe("100");
    expect((screen.getByRole("textbox", { name: "Lightness" }) as HTMLInputElement).value).toBe("50");
    const green = screen.getByRole("textbox", { name: "Green" });
    await userEvent.clear(green);
    await userEvent.type(green, "255{Enter}");
    expect(applied()).toEqual({ kind: "rgb", r: 255, g: 255, b: 0 });
    expect((screen.getByRole("textbox", { name: "Hue" }) as HTMLInputElement).value).toBe("60");
    const lightness = screen.getByRole("textbox", { name: "Lightness" });
    await userEvent.clear(lightness);
    await userEvent.type(lightness, "100{Enter}");
    expect(applied()).toEqual({ kind: "rgb", r: 255, g: 255, b: 255 });
    // The hue survives a trip through white, so the area does not jump to red.
    expect((screen.getByRole("textbox", { name: "Hue" }) as HTMLInputElement).value).toBe("60");
  });

  it("steps a channel with the arrow keys (Shift = 10) and clamps at the ends", async () => {
    render(<Controlled initial={rgbColor({ r: 250, g: 0, b: 0 })} />);
    const red = screen.getByRole("textbox", { name: "Red" });
    red.focus();
    await userEvent.keyboard("{ArrowUp}");
    expect(preview()).toEqual({ kind: "rgb", r: 251, g: 0, b: 0 });
    await userEvent.keyboard("{Shift>}{ArrowUp}{/Shift}");
    expect(preview()).toEqual({ kind: "rgb", r: 255, g: 0, b: 0 });
    await userEvent.keyboard(
      "{Shift>}{ArrowDown}{ArrowDown}{ArrowDown}{ArrowDown}{ArrowDown}{ArrowDown}{/Shift}",
    );
    expect((preview() as { r: number }).r).toBe(195);
  });

  it("moves the saturation and brightness area with the keyboard and applies when the key is released", async () => {
    const onChange = vi.fn();
    const onCommit = vi.fn();
    render(<Controlled initial={rgbColor({ r: 255, g: 0, b: 0 })} spy={{ onChange, onCommit }} />);
    const area = screen.getByRole("slider", { name: "Saturation and brightness" });
    expect(area.getAttribute("aria-valuetext")).toBe("Saturation 100 %, brightness 100 %");
    area.focus();
    await userEvent.keyboard("{ArrowLeft}");
    expect(area.getAttribute("aria-valuetext")).toBe("Saturation 99 %, brightness 100 %");
    expect(onCommit).toHaveBeenCalledTimes(1);
    await userEvent.keyboard("{Shift>}{ArrowDown}{/Shift}");
    expect(area.getAttribute("aria-valuetext")).toBe("Saturation 99 %, brightness 90 %");
    expect(onChange).toHaveBeenCalled();
    expect(onCommit).toHaveBeenCalledTimes(2);
    expect(applied().kind).toBe("rgb");
  });

  it("drags the area: live preview on every move, one apply on release", async () => {
    const onChange = vi.fn();
    const onCommit = vi.fn();
    render(<Controlled initial={rgbColor({ r: 255, g: 0, b: 0 })} spy={{ onChange, onCommit }} />);
    const area = screen.getByRole("slider", { name: "Saturation and brightness" });
    const box = area.getBoundingClientRect();
    const at = (fx: number, fy: number) => ({
      pointerId: 7,
      pointerType: "mouse",
      button: 0,
      clientX: box.left + box.width * fx,
      clientY: box.top + box.height * fy,
    });
    fireEvent.pointerDown(area, at(0.25, 0.5));
    fireEvent.pointerMove(area, at(0.5, 0.5));
    fireEvent.pointerMove(area, at(0.75, 0.25));
    expect(onChange.mock.calls.length).toBeGreaterThanOrEqual(3);
    expect(onCommit).not.toHaveBeenCalled();
    fireEvent.pointerUp(area, at(0.75, 0.25));
    expect(onCommit).toHaveBeenCalledTimes(1);
    const expected = hsvToRgb({ h: 0, s: 0.75, v: 0.75 });
    expect(applied()).toEqual({ kind: "rgb", ...expected });
    // Moving after the release does nothing.
    const calls = onChange.mock.calls.length;
    fireEvent.pointerMove(area, at(0.1, 0.1));
    expect(onChange.mock.calls.length).toBe(calls);
  });

  it("clamps a drag that leaves the area", async () => {
    render(<Controlled initial={rgbColor({ r: 255, g: 0, b: 0 })} />);
    const area = screen.getByRole("slider", { name: "Saturation and brightness" });
    const box = area.getBoundingClientRect();
    fireEvent.pointerDown(area, {
      pointerId: 3,
      pointerType: "mouse",
      button: 0,
      clientX: box.left + 5,
      clientY: box.top + 5,
    });
    fireEvent.pointerMove(area, {
      pointerId: 3,
      pointerType: "mouse",
      clientX: box.left - 500,
      clientY: box.bottom + 500,
    });
    fireEvent.pointerUp(area, { pointerId: 3, pointerType: "mouse" });
    expect(applied()).toEqual({ kind: "rgb", r: 0, g: 0, b: 0 });
  });

  it("moves the hue slider with the keyboard", async () => {
    render(<Controlled initial={rgbColor({ r: 255, g: 0, b: 0 })} />);
    const hue = screen.getByRole("slider", { name: "Hue" });
    hue.focus();
    await userEvent.keyboard("{ArrowRight}{ArrowRight}");
    expect(hue.getAttribute("aria-valuetext")).toBe("2 degrees");
    await userEvent.keyboard("{End}");
    expect(hue.getAttribute("aria-valuetext")).toBe("359 degrees");
    await userEvent.keyboard("{Home}");
    expect(hue.getAttribute("aria-valuetext")).toBe("0 degrees");
    await userEvent.keyboard("{Shift>}{ArrowUp}{/Shift}");
    expect(hue.getAttribute("aria-valuetext")).toBe("10 degrees");
  });

  it("does not lose the hue when the colour becomes grey, and follows an index colour chosen elsewhere", async () => {
    render(<Controlled initial={indexColor(5)} />);
    await openTrueColor();
    expect((screen.getByRole("textbox", { name: "Blue" }) as HTMLInputElement).value).toBe("255");
    expect(screen.getByRole("slider", { name: "Hue" }).getAttribute("aria-valuetext")).toBe("240 degrees");
    const saturation = screen.getByRole("textbox", { name: "Saturation" });
    await userEvent.clear(saturation);
    await userEvent.type(saturation, "0{Enter}");
    expect(screen.getByRole("slider", { name: "Hue" }).getAttribute("aria-valuetext")).toBe("240 degrees");
  });

  it("accepts a new value from the host", () => {
    const view = render(<Host value={indexColor(1)} />);
    expect(header()).toBe("Index 1, Red");
    view.rerender(<Host value={indexColor(3)} />);
    expect(header()).toBe("Index 3, Green");
    view.rerender(<Host value={rgbColor({ r: 1, g: 2, b: 3 })} />);
    expect(header()).toBe("Red 1, green 2, blue 3 (#010203)");
  });

  it("round-trips every kind of value through the picker", async () => {
    render(<Controlled initial={indexColor(1)} />);
    const seen: ColorValue[] = [];
    await userEvent.click(screen.getByRole("gridcell", { name: "Index 40" }));
    seen.push(applied());
    await userEvent.click(screen.getByRole("button", { name: "ByBlock" }));
    seen.push(applied());
    await userEvent.click(screen.getByRole("button", { name: "ByLayer" }));
    seen.push(applied());
    await userEvent.click(screen.getByRole("tab", { name: "True colour" }));
    const hex = screen.getByRole("textbox", { name: "Hex" });
    await userEvent.clear(hex);
    await userEvent.type(hex, "0A141E{Enter}");
    seen.push(applied());
    expect(seen).toEqual([
      { kind: "index", index: 40 },
      BY_BLOCK,
      BY_LAYER,
      { kind: "rgb", r: 10, g: 20, b: 30 },
    ]);
    for (const value of seen) expect(colorsEqual(value, JSON.parse(JSON.stringify(value)))).toBe(true);
  });
});

describe("ColorPicker: eyedropper, cancel, native controls", () => {
  it("shows no eyedropper where the platform has none", () => {
    render(<Controlled initial={indexColor(1)} />);
    expect(screen.queryByRole("button", { name: "Pick a colour from the screen" })).toBeNull();
  });

  it("shows the eyedropper where window.EyeDropper exists and applies the sampled colour", async () => {
    // biome-ignore lint/suspicious/noExplicitAny: stubs the platform API under test
    (window as any).EyeDropper = class {
      open() {
        return Promise.resolve({ sRGBHex: "#12ab34" });
      }
    };
    const onCommit = vi.fn();
    render(<Controlled initial={indexColor(1)} spy={{ onCommit }} />);
    await userEvent.click(screen.getByRole("button", { name: "Pick a colour from the screen" }));
    await waitFor(() => expect(onCommit).toHaveBeenCalled());
    expect(onCommit).toHaveBeenLastCalledWith({ kind: "rgb", r: 0x12, g: 0xab, b: 0x34 }, "pick");
  });

  it("keeps quiet when the eyedropper is cancelled, and can be hidden", async () => {
    // biome-ignore lint/suspicious/noExplicitAny: stubs the platform API under test
    (window as any).EyeDropper = class {
      open() {
        return Promise.reject(new DOMException("cancelled", "AbortError"));
      }
    };
    const onCommit = vi.fn();
    const view = render(<Controlled initial={indexColor(1)} spy={{ onCommit }} />);
    await userEvent.click(screen.getByRole("button", { name: "Pick a colour from the screen" }));
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 20));
    });
    expect(onCommit).not.toHaveBeenCalled();
    expect(
      screen.getByRole("button", { name: "Pick a colour from the screen" }).hasAttribute("disabled"),
    ).toBe(false);
    view.unmount();
    render(<Controlled initial={indexColor(1)} eyeDropper={false} />);
    expect(screen.queryByRole("button", { name: "Pick a colour from the screen" })).toBeNull();
  });

  it("reports Escape as a cancel", async () => {
    const onCancel = vi.fn();
    render(
      <ResponsiveHarness>
        <ColorPicker value={indexColor(1)} onCancel={onCancel} />
      </ResponsiveHarness>,
    );
    screen.getByRole("gridcell", { name: "Index 1, Red" }).focus();
    await userEvent.keyboard("{Escape}");
    expect(onCancel).toHaveBeenCalledOnce();
  });

  it("uses no native control in either tab", async () => {
    render(<Controlled initial={indexColor(1)} recent={[indexColor(2)]} />);
    assertNoNativeControls(document.body);
    await userEvent.click(screen.getByRole("tab", { name: "True colour" }));
    assertNoNativeControls(document.body);
  });

  it("takes every string from the labels (translation)", () => {
    render(
      <Controlled
        initial={indexColor(1)}
        labels={{
          title: "Color",
          byLayer: "PorCapa",
          byBlock: "PorBloque",
          indexColor: "Indice {n}",
          names: { red: "Rojo" } as never,
        }}
      />,
    );
    const group = screen.getByRole("group", { name: "Color" });
    expect(screen.getByRole("button", { name: "PorCapa" })).toBeTruthy();
    expect(group.querySelector(".bc-color-current")?.textContent).toBe("Indice 1, Rojo");
  });

  it("is themed with the tokens in dark and light", () => {
    const expected = { dark: "rgb(98, 166, 255)", light: "rgb(27, 100, 217)" } as const;
    for (const theme of ["dark", "light"] as const) {
      const view = render(
        <ResponsiveHarness theme={theme}>
          <ColorPicker value={BY_LAYER} />
        </ResponsiveHarness>,
      );
      expect(getComputedStyle(screen.getByRole("button", { name: "ByLayer" })).backgroundColor).toBe(
        expected[theme],
      );
      view.unmount();
    }
  });

  it("opens fast: mounting the picker is cheap, and choosing a colour touches only a few nodes", async () => {
    // Structural guards only: wall-clock budgets are measured by the performance suite on a quiet machine (TAREAS Q.15),
    // because a timing assertion here fails whenever the shared machine is busy. Mounting cost follows the number of
    // elements the picker creates, so that number is bounded.
    const view = render(
      <ResponsiveHarness>
        <ColorPicker value={indexColor(7)} recent={[indexColor(1), indexColor(2)]} />
      </ResponsiveHarness>,
    );
    const elements = view.container.querySelectorAll("*").length;
    expect(elements, `${elements} elements`).toBeLessThan(MAX_PICKER_ELEMENTS);
    view.unmount();

    render(<Controlled initial={indexColor(1)} />);
    const grid = screen.getByRole("grid", { name: "Index colours" });
    let mutations = 0;
    const observer = new MutationObserver((records) => {
      mutations += records.length;
    });
    observer.observe(grid, { subtree: true, attributes: true, childList: true });
    await userEvent.click(screen.getByRole("gridcell", { name: "Index 40" }));
    await new Promise((resolve) => setTimeout(resolve, 20));
    observer.disconnect();
    expect(mutations).toBeLessThan(12);
  });
});

/** Upper bound on the elements one picker mounts (the 255-colour index grid plus controls), with headroom. */
const MAX_PICKER_ELEMENTS = 360;

function SwatchHarness({
  spy,
  position,
  initial = indexColor(1),
}: {
  spy?: {
    onCommit?: (v: ColorValue, r: string) => void;
    onCancel?: () => void;
    onChange?: (v: ColorValue) => void;
  };
  position?: Record<string, number | string>;
  initial?: ColorValue;
}) {
  const [value, setValue] = useState(initial);
  return (
    <ResponsiveHarness>
      <div style={{ position: "fixed", ...position }}>
        <ColorSwatchButton
          label="Layer colour"
          value={value}
          onChange={(v) => spy?.onChange?.(v)}
          onCommit={(v, reason) => {
            setValue(v);
            spy?.onCommit?.(v, reason);
          }}
          {...(spy?.onCancel === undefined ? {} : { onCancel: spy.onCancel })}
        />
      </div>
    </ResponsiveHarness>
  );
}

function OpenControlled({ onOpenChange }: { onOpenChange: (open: boolean) => void }) {
  const [open, setOpen] = useState(false);
  return (
    <ResponsiveHarness>
      <button type="button" onClick={() => setOpen(true)}>
        Open it
      </button>
      <ColorSwatchButton
        label="Layer colour"
        value={indexColor(30)}
        paintColor={rgbColor({ r: 255, g: 127, b: 0 })}
        valueText="Varies"
        tabIndex={-1}
        open={open}
        onOpenChange={(next) => {
          onOpenChange(next);
          setOpen(next);
        }}
        onCommit={() => {}}
      />
    </ResponsiveHarness>
  );
}

describe("ColorSwatchButton", () => {
  it("is a button named by its purpose and colour that opens the picker", async () => {
    await page.viewport(1440, 900);
    render(<SwatchHarness position={{ left: 100, top: 100 }} />);
    const button = screen.getByRole("button", { name: "Layer colour: Index 1, Red" });
    expect(button.getAttribute("aria-haspopup")).toBe("dialog");
    expect(getComputedStyle(button.querySelector(".bc-swatch") as Element).backgroundColor).toBe(
      "rgb(255, 0, 0)",
    );
    await userEvent.click(button);
    const dialog = await screen.findByRole("dialog", { name: "Layer colour" });
    await loaded(dialog);
    expect(within(dialog).getByRole("grid", { name: "Index colours" })).toBeTruthy();
    assertNoNativeControls(document.body);
  });

  it("applies a pick, closes, returns the focus, and shows the new colour", async () => {
    await page.viewport(1440, 900);
    const onCommit = vi.fn();
    render(<SwatchHarness spy={{ onCommit }} position={{ left: 100, top: 100 }} />);
    const button = screen.getByRole("button", { name: "Layer colour: Index 1, Red" });
    await userEvent.click(button);
    await userEvent.click(await screen.findByRole("gridcell", { name: "Index 5, Blue" }));
    expect(onCommit).toHaveBeenCalledWith({ kind: "index", index: 5 }, "pick");
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(document.activeElement).toBe(screen.getByRole("button", { name: "Layer colour: Index 5, Blue" }));
  });

  it("stays open while adjusting a true colour and applies each finished adjustment", async () => {
    await page.viewport(1440, 900);
    const onCommit = vi.fn();
    render(<SwatchHarness spy={{ onCommit }} position={{ left: 100, top: 100 }} />);
    await userEvent.click(screen.getByRole("button", { name: /Layer colour/ }));
    await userEvent.click(await screen.findByRole("tab", { name: "True colour" }));
    const hex = screen.getByRole("textbox", { name: "Hex" });
    await userEvent.clear(hex);
    await userEvent.type(hex, "112233{Enter}");
    expect(onCommit).toHaveBeenLastCalledWith({ kind: "rgb", r: 0x11, g: 0x22, b: 0x33 }, "adjust");
    expect(screen.getByRole("dialog", { name: "Layer colour" })).toBeTruthy();
  });

  it("reports a cancel when closed with a preview that was never applied, and only then", async () => {
    await page.viewport(1440, 900);
    const onCancel = vi.fn();
    const onChange = vi.fn();
    render(<SwatchHarness spy={{ onCancel, onChange }} position={{ left: 100, top: 100 }} />);
    await userEvent.click(screen.getByRole("button", { name: /Layer colour/ }));
    await screen.findByRole("dialog");
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(onCancel).not.toHaveBeenCalled();
    await userEvent.click(screen.getByRole("button", { name: /Layer colour/ }));
    await userEvent.click(await screen.findByRole("tab", { name: "True colour" }));
    const red = screen.getByRole("textbox", { name: "Red" });
    await userEvent.clear(red);
    await userEvent.type(red, "9");
    expect(onChange).toHaveBeenCalled();
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(onCancel).toHaveBeenCalledOnce();
  });

  it("keeps the popover inside a 1440x900 viewport when the swatch is in the bottom right corner", async () => {
    await page.viewport(1440, 900);
    render(<SwatchHarness position={{ right: 4, bottom: 4 }} />);
    await userEvent.click(screen.getByRole("button", { name: /Layer colour/ }));
    const dialog = await screen.findByRole("dialog", { name: "Layer colour" });
    await loaded(dialog);
    await settled(dialog);
    const rect = dialog.getBoundingClientRect();
    expect(rect.left).toBeGreaterThanOrEqual(0);
    expect(rect.top).toBeGreaterThanOrEqual(0);
    expect(rect.right).toBeLessThanOrEqual(1440);
    expect(rect.bottom).toBeLessThanOrEqual(900);
  });

  it("keeps the popover inside a short 1440x500 window by scrolling inside", async () => {
    await page.viewport(1440, 500);
    render(<SwatchHarness position={{ left: 700, top: 440 }} />);
    await userEvent.click(screen.getByRole("button", { name: /Layer colour/ }));
    // Short viewports present a bottom sheet; either way it is inside.
    const dialog = await screen.findByRole("dialog", { name: "Layer colour" });
    await loaded(dialog);
    await settled(dialog);
    const rect = dialog.getBoundingClientRect();
    expect(rect.top).toBeGreaterThanOrEqual(0);
    expect(rect.bottom).toBeLessThanOrEqual(500);
    expect(rect.right).toBeLessThanOrEqual(1440);
  });

  it("rises as a bottom sheet on a 360x740 phone, inside the viewport, with the full picker reachable", async () => {
    await page.viewport(360, 740);
    render(<SwatchHarness position={{ left: 8, top: 8 }} />);
    await userEvent.click(screen.getByRole("button", { name: /Layer colour/ }));
    const dialog = await screen.findByRole("dialog", { name: "Layer colour" });
    await loaded(dialog);
    await settled(dialog);
    const rect = dialog.getBoundingClientRect();
    expect(rect.left).toBeGreaterThanOrEqual(0);
    expect(rect.right).toBeLessThanOrEqual(360);
    expect(rect.top).toBeGreaterThanOrEqual(0);
    expect(rect.bottom).toBeLessThanOrEqual(740);
    const picker = within(dialog).getByRole("group", { name: "Colour" });
    expect(picker.getBoundingClientRect().right).toBeLessThanOrEqual(360);
    expect(picker.getBoundingClientRect().left).toBeGreaterThanOrEqual(0);
    await userEvent.click(within(dialog).getByRole("gridcell", { name: "Index 3, Green" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  });

  it("draws the swatch at once and loads the picker's code once, shared by every caller", async () => {
    await page.viewport(1440, 900);
    render(<SwatchHarness position={{ left: 100, top: 100 }} />);
    // The swatch is there without any picker in the page.
    const button = screen.getByRole("button", { name: "Layer colour: Index 1, Red" });
    expect(screen.queryByRole("grid", { name: "Index colours" })).toBeNull();
    // Hover and focus start the load; asking again gives the same request.
    await userEvent.hover(button);
    const first = loadColorPicker();
    expect(loadColorPicker()).toBe(first);
    expect(typeof (await first).ColorPicker).toBe("function");
    // Loaded before the click: the picker is in the popover as soon as it opens.
    await userEvent.click(button);
    expect(await screen.findByRole("grid", { name: "Index colours" })).toBeTruthy();
    expect(document.querySelector("[data-loading]")).toBeNull();
  });

  it("bare mode draws no frame", () => {
    render(
      <ResponsiveHarness>
        <ColorSwatchButton label="Cell colour" value={indexColor(2)} onCommit={() => {}} bare size="sm" />
      </ResponsiveHarness>,
    );
    const button = screen.getByRole("button", { name: "Cell colour: Index 2, Yellow" });
    expect(button.hasAttribute("data-bare")).toBe(true);
    expect(getComputedStyle(button).borderTopColor).toBe("rgba(0, 0, 0, 0)");
  });

  it("is disabled when asked and does not open", async () => {
    render(
      <ResponsiveHarness>
        <ColorSwatchButton label="Locked colour" value={BY_LAYER} onCommit={() => {}} disabled />
      </ResponsiveHarness>,
    );
    const button = screen.getByRole("button", { name: "Locked colour: ByLayer" });
    expect(button.hasAttribute("disabled")).toBe(true);
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("can be controlled, left out of the tab order, painted with another colour and named 'Varies'", async () => {
    await page.viewport(1440, 900);
    const onOpenChange = vi.fn();
    render(<OpenControlled onOpenChange={onOpenChange} />);
    const swatch = screen.getByRole("button", { name: "Layer colour: Varies" });
    expect(swatch.getAttribute("tabindex")).toBe("-1");
    expect(getComputedStyle(swatch.querySelector(".bc-swatch") as Element).backgroundColor).toBe(
      "rgb(255, 127, 0)",
    );
    await userEvent.click(screen.getByRole("button", { name: "Open it" }));
    const dialog = await screen.findByRole("dialog", { name: "Layer colour" });
    await loaded(dialog);
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(dialog.isConnected).toBe(false));
    expect(onOpenChange).toHaveBeenLastCalledWith(false);
  });
});
