import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { page } from "vitest/browser";
import { Icon } from "../icons/Icon.tsx";
import { assertNoNativeControls, findNativeControls } from "../testing/index.ts";
import { Checkbox } from "./Checkbox.tsx";
import { ResponsiveHarness } from "./responsiveHarness.tsx";
import { Select } from "./Select.tsx";

afterEach(async () => {
  await page.viewport(414, 896);
});

const OPTIONS = Array.from({ length: 80 }, (_, i) => ({ value: String(i + 1), label: `Option ${i + 1}` }));

function SelectDemo({
  theme,
  onValueChange,
  inForm = false,
  fixed,
}: {
  theme?: "dark" | "light";
  onValueChange?: (value: string) => void;
  inForm?: boolean;
  fixed?: Record<string, number>;
}) {
  const [value, setValue] = useState("2");
  const select = (
    <div style={{ position: "fixed", width: 160, ...fixed }}>
      <Select
        aria-label="Style"
        value={value}
        onValueChange={(next) => {
          setValue(next);
          onValueChange?.(next);
        }}
        options={OPTIONS}
      />
    </div>
  );
  return (
    <ResponsiveHarness {...(theme === undefined ? {} : { theme })}>
      {inForm ? <form>{select}</form> : select}
    </ResponsiveHarness>
  );
}

describe("Select is fully custom", () => {
  it("is a button with a custom list, never a native select, inside or outside a form", async () => {
    for (const inForm of [false, true]) {
      const view = render(<SelectDemo inForm={inForm} fixed={{ left: 20, top: 20 }} />);
      const trigger = screen.getByRole("combobox", { name: "Style" });
      expect(trigger.localName).toBe("button");
      expect(trigger.textContent).toBe("Option 2");
      await userEvent.click(trigger);
      expect(await screen.findByRole("listbox")).toBeTruthy();
      expect(screen.getAllByRole("option")).toHaveLength(80);
      assertNoNativeControls(document.body);
      // Whatever shim exists in a form is invisible to the user and to assistive technology.
      for (const shim of document.querySelectorAll("select")) {
        expect(shim.getAttribute("aria-hidden")).toBe("true");
        expect(shim.getAttribute("tabindex")).toBe("-1");
      }
      await userEvent.keyboard("{Escape}");
      view.unmount();
    }
  });

  it("opens with the keyboard, moves with the arrows and picks with Enter", async () => {
    const onValueChange = vi.fn();
    render(<SelectDemo onValueChange={onValueChange} fixed={{ left: 20, top: 20 }} />);
    screen.getByRole("combobox", { name: "Style" }).focus();
    await userEvent.keyboard("{Enter}");
    await screen.findByRole("listbox");
    await userEvent.keyboard("{ArrowDown}{ArrowDown}{Enter}");
    expect(onValueChange).toHaveBeenLastCalledWith("4");
    await waitFor(() => expect(screen.queryByRole("listbox")).toBeNull());
  });

  it("is themed with the tokens in dark and light", async () => {
    const expected = { dark: "rgb(35, 40, 48)", light: "rgb(221, 226, 233)" } as const;
    for (const theme of ["dark", "light"] as const) {
      const view = render(<SelectDemo theme={theme} fixed={{ left: 20, top: 20 }} />);
      await userEvent.click(screen.getByRole("combobox", { name: "Style" }));
      const list = await screen.findByRole("listbox");
      expect(getComputedStyle(list).backgroundColor).toBe(expected[theme]);
      await userEvent.keyboard("{Escape}");
      view.unmount();
    }
  });

  for (const [width, height] of [
    [360, 740],
    [1440, 900],
  ] as const) {
    it(`keeps a long list inside a ${width}x${height} viewport and scrolls it, from the bottom edge too`, async () => {
      await page.viewport(width, height);
      for (const fixed of [
        { left: 8, bottom: 8 },
        { right: 8, top: 8 },
      ]) {
        const view = render(<SelectDemo fixed={fixed} />);
        await userEvent.click(screen.getByRole("combobox", { name: "Style" }));
        const list = await screen.findByRole("listbox");
        await new Promise((resolve) => setTimeout(resolve, 60));
        const rect = list.getBoundingClientRect();
        expect(rect.left).toBeGreaterThanOrEqual(0);
        expect(rect.top).toBeGreaterThanOrEqual(0);
        expect(rect.right).toBeLessThanOrEqual(width);
        expect(rect.bottom).toBeLessThanOrEqual(height);
        const viewport = list.querySelector(".bc-select-viewport") ?? list;
        expect(viewport.scrollHeight).toBeGreaterThan(viewport.clientHeight);
        await userEvent.keyboard("{Escape}");
        view.unmount();
      }
    });
  }
});

describe("themed scrollbars and no system colours", () => {
  const SCROLLBAR = {
    dark: { thumb: "rgb(106, 118, 144)", track: "rgb(35, 40, 48)", accent: "rgb(98, 166, 255)" },
    light: { thumb: "rgb(111, 122, 141)", track: "rgb(221, 226, 233)", accent: "rgb(27, 100, 217)" },
  } as const;

  for (const theme of ["dark", "light"] as const) {
    it(`colours a scroll container with the ${theme} scrollbar tokens, thin`, () => {
      render(
        <ResponsiveHarness theme={theme}>
          <div data-testid="scroller" style={{ height: 40, overflow: "auto" }}>
            <div style={{ height: 400 }}>tall</div>
          </div>
        </ResponsiveHarness>,
      );
      const style = getComputedStyle(screen.getByTestId("scroller"));
      expect(style.scrollbarWidth).toBe("thin");
      expect(style.scrollbarColor).toBe(`${SCROLLBAR[theme].thumb} ${SCROLLBAR[theme].track}`);
    });

    it(`sets accent and caret colours from the ${theme} theme, not from the system`, () => {
      render(
        <ResponsiveHarness theme={theme}>
          <input aria-label="Name" />
        </ResponsiveHarness>,
      );
      const input = getComputedStyle(screen.getByRole("textbox", { name: "Name" }));
      expect(input.accentColor).toBe(SCROLLBAR[theme].accent);
      expect(input.caretColor).toBe(SCROLLBAR[theme].accent);
    });
  }

  it("a scroll container in the portal gets the same scrollbars", async () => {
    render(<SelectDemo fixed={{ left: 20, top: 20 }} />);
    await userEvent.click(screen.getByRole("combobox", { name: "Style" }));
    const list = await screen.findByRole("listbox");
    const viewport = list.querySelector(".bc-select-viewport") ?? list;
    expect(getComputedStyle(viewport).scrollbarWidth).toBe("thin");
  });
});

describe("assertNoNativeControls", () => {
  const found = (markup: string) => {
    const host = document.createElement("div");
    host.innerHTML = markup;
    return findNativeControls(host).map((f) => f.kind);
  };

  it("finds each native control and native tooltip", () => {
    expect(found("<select><option>a</option></select>")).toEqual(["select"]);
    expect(found('<input list="x"><datalist id="x"></datalist>')).toEqual(["datalist", "input-list"]);
    expect(found('<input type="color">')).toEqual(["input-color"]);
    expect(found('<input type="date"><input type="time"><input type="datetime-local">')).toEqual([
      "input-date",
      "input-date",
      "input-date",
    ]);
    expect(found('<input type="number">')).toEqual(["input-number"]);
    expect(found('<input type="range">')).toEqual(["input-range"]);
    expect(found('<input type="checkbox"><input type="radio">')).toEqual([
      "input-checkbox-radio",
      "input-checkbox-radio",
    ]);
    expect(found('<button title="Save">S</button>')).toEqual(["title-attribute"]);
    expect(found("<svg><title>Icon</title><path/></svg>")).toEqual(["svg-title"]);
  });

  it("accepts BidCad's own controls and hidden form shims", () => {
    expect(found('<input type="text"><input type="search"><button aria-label="Save">S</button>')).toEqual([]);
    expect(found('<select aria-hidden="true" tabindex="-1"></select>')).toEqual([]);
    expect(found('<input type="checkbox" aria-hidden="true" tabindex="-1">')).toEqual([]);
  });

  it("lets a screen opt out of a kind while it is being migrated, and names what it found", () => {
    const host = document.createElement("div");
    host.innerHTML = '<input type="number" aria-label="Width"><select></select>';
    expect(() => assertNoNativeControls(host, { allow: ["input-number"] })).toThrow(/select/);
    expect(() => assertNoNativeControls(host)).toThrow(/input-number: <input type="number" "Width">/);
    expect(() => assertNoNativeControls(host, { allow: ["input-number", "select"] })).not.toThrow();
  });

  it("the kit's own components render none", async () => {
    render(
      <ResponsiveHarness>
        <Checkbox>Snap</Checkbox>
        <Icon name="line" title="Line" size={16} />
        <Select value="1" onValueChange={() => {}} options={[{ value: "1", label: "One" }]} />
      </ResponsiveHarness>,
    );
    assertNoNativeControls(document.body);
    const icon = screen.getByRole("img", { name: "Line" });
    expect(icon.querySelector("title")).toBeNull();
  });
});
