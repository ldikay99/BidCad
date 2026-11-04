import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { type CSSProperties, useState } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { page } from "vitest/browser";
import { assertNoNativeControls } from "../testing/index.ts";
import { Combobox, type ComboboxOption } from "./Combobox.tsx";
import { Dialog } from "./Dialog.tsx";
import { ResponsiveHarness } from "./responsiveHarness.tsx";

afterEach(async () => {
  await page.viewport(414, 896);
});

const FONTS: ComboboxOption[] = [
  { value: "Arial" },
  { value: "Courier New", description: "Monospace" },
  { value: "Georgia" },
  { value: "Roboto", label: "Roboto (UI)" },
  { value: "Verdana", disabled: true },
];

function Harness({
  options = FONTS,
  initial = "",
  onCommit,
  style,
  theme,
  emptyText,
  openOnFocus,
}: {
  options?: ComboboxOption[];
  initial?: string;
  onCommit?: (value: string, option: ComboboxOption | null) => void;
  style?: CSSProperties;
  theme?: "dark" | "light";
  emptyText?: string;
  openOnFocus?: boolean;
}) {
  const [value, setValue] = useState(initial);
  return (
    <ResponsiveHarness {...(theme === undefined ? {} : { theme })} style={{ padding: 40 }}>
      <div style={style}>
        <Combobox
          aria-label="Font"
          value={value}
          onValueChange={setValue}
          options={options}
          {...(onCommit === undefined ? {} : { onCommit })}
          {...(emptyText === undefined ? {} : { emptyText })}
          {...(openOnFocus === undefined ? {} : { openOnFocus })}
        />
      </div>
    </ResponsiveHarness>
  );
}

function ModalHarness({ onOpenChange }: { onOpenChange: (open: boolean) => void }) {
  const [value, setValue] = useState("");
  return (
    <ResponsiveHarness>
      <Dialog open onOpenChange={onOpenChange} title="Style" description="Pick a font." presentation="dialog">
        <Combobox aria-label="Font" value={value} onValueChange={setValue} options={FONTS} />
      </Dialog>
    </ResponsiveHarness>
  );
}

const field = () => screen.getByRole("combobox", { name: "Font" }) as HTMLInputElement;

describe("Combobox", () => {
  it("is a combobox with a collapsed list until the user types or asks", async () => {
    render(<Harness />);
    expect(field().getAttribute("aria-expanded")).toBe("false");
    expect(field().getAttribute("aria-autocomplete")).toBe("list");
    expect(screen.queryByRole("listbox")).toBeNull();
    await userEvent.type(field(), "o");
    expect(await screen.findByRole("listbox")).toBeTruthy();
    expect(field().getAttribute("aria-expanded")).toBe("true");
    expect(field().getAttribute("aria-controls")).toBe(screen.getByRole("listbox").id);
  });

  it("filters while typing and keeps free text that matches nothing", async () => {
    const onCommit = vi.fn();
    render(<Harness onCommit={onCommit} emptyText="No match" />);
    await userEvent.type(field(), "geo");
    expect(screen.getAllByRole("option").map((o) => o.textContent)).toEqual(["Georgia"]);
    await userEvent.clear(field());
    await userEvent.type(field(), "zzz");
    expect(screen.queryAllByRole("option")).toHaveLength(0);
    expect(screen.getByText("No match")).toBeTruthy();
    await userEvent.keyboard("{Enter}");
    expect(field().value).toBe("zzz");
    expect(onCommit).toHaveBeenLastCalledWith("zzz", null);
  });

  it("matches the shown label as well as the value", async () => {
    render(<Harness />);
    await userEvent.type(field(), "(ui)");
    expect(screen.getAllByRole("option").map((o) => o.textContent)).toEqual(["Roboto (UI)"]);
  });

  it("moves with the arrow keys, skips disabled options, and picks with Enter", async () => {
    const onCommit = vi.fn();
    render(<Harness onCommit={onCommit} />);
    await userEvent.click(field());
    await userEvent.keyboard("{ArrowDown}");
    expect(screen.getAllByRole("option")).toHaveLength(5);
    await userEvent.keyboard("{ArrowDown}");
    const first = screen.getAllByRole("option")[0] as HTMLElement;
    expect(field().getAttribute("aria-activedescendant")).toBe(first.id);
    expect(first.getAttribute("aria-selected")).toBe("true");
    await userEvent.keyboard("{ArrowDown}{ArrowDown}");
    expect(screen.getAllByRole("option")[2]?.getAttribute("aria-selected")).toBe("true");
    await userEvent.keyboard("{ArrowUp}{ArrowUp}{ArrowUp}");
    // From the first option, ArrowUp wraps to the last enabled one (Verdana is disabled).
    expect(screen.getAllByRole("option")[3]?.getAttribute("aria-selected")).toBe("true");
    await userEvent.keyboard("{Enter}");
    expect(field().value).toBe("Roboto");
    expect(onCommit).toHaveBeenLastCalledWith("Roboto", FONTS[3]);
    expect(screen.queryByRole("listbox")).toBeNull();
  });

  it("a disabled option cannot be picked with the pointer", async () => {
    render(<Harness />);
    await userEvent.type(field(), "v");
    await userEvent.click(screen.getByRole("option", { name: "Verdana" }));
    expect(field().value).toBe("v");
  });

  it("Escape closes the list and stops there, so a dialog around it stays open", async () => {
    const outer = vi.fn();
    render(
      // biome-ignore lint/a11y/noStaticElementInteractions: a bubbling spy standing in for a dialog's Escape handler.
      <div onKeyDown={outer}>
        <Harness />
      </div>,
    );
    await userEvent.type(field(), "a");
    await screen.findByRole("listbox");
    await userEvent.keyboard("{Escape}");
    expect(screen.queryByRole("listbox")).toBeNull();
    expect(outer).not.toHaveBeenCalledWith(expect.objectContaining({ key: "Escape" }));
    // With the list closed, Escape is not consumed.
    await userEvent.keyboard("{Escape}");
    expect(outer).toHaveBeenCalledWith(expect.objectContaining({ key: "Escape" }));
  });

  it("picks with the pointer without taking the focus from the field", async () => {
    const onCommit = vi.fn();
    render(<Harness onCommit={onCommit} />);
    await userEvent.click(field());
    await userEvent.click(screen.getByRole("button", { name: "Show suggestions" }));
    await userEvent.click(await screen.findByRole("option", { name: /Georgia/ }));
    expect(field().value).toBe("Georgia");
    expect(onCommit).toHaveBeenCalledWith("Georgia", FONTS[2]);
    expect(document.activeElement).toBe(field());
  });

  it("the button shows every suggestion again after a pick, and opens on focus when asked", async () => {
    render(<Harness initial="Georgia" />);
    await userEvent.click(screen.getByRole("button", { name: "Show suggestions" }));
    expect(await screen.findAllByRole("option")).toHaveLength(5);
  });

  it("opens on focus with openOnFocus", async () => {
    render(<Harness openOnFocus />);
    await userEvent.tab();
    expect(await screen.findByRole("listbox")).toBeTruthy();
  });

  it("commits free text when the field loses focus after an edit", async () => {
    const onCommit = vi.fn();
    render(
      <>
        <Harness onCommit={onCommit} />
        <button type="button">Elsewhere</button>
      </>,
    );
    await userEvent.type(field(), "Comic");
    await userEvent.click(screen.getByRole("button", { name: "Elsewhere" }));
    expect(onCommit).toHaveBeenCalledTimes(1);
    expect(onCommit).toHaveBeenCalledWith("Comic", null);
    await waitFor(() => expect(screen.queryByRole("listbox")).toBeNull());
  });

  it("uses no native control", async () => {
    render(<Harness />);
    await userEvent.type(field(), "a");
    await screen.findByRole("listbox");
    assertNoNativeControls(document.body);
  });

  it("is themed with the tokens in dark and light", async () => {
    const expected = { dark: "rgb(35, 40, 48)", light: "rgb(221, 226, 233)" } as const;
    for (const theme of ["dark", "light"] as const) {
      const view = render(<Harness theme={theme} />);
      await userEvent.type(field(), "a");
      const list = await screen.findByRole("listbox");
      expect(getComputedStyle(list).backgroundColor).toBe(expected[theme]);
      view.unmount();
    }
  });

  for (const [width, height] of [
    [360, 740],
    [1440, 900],
  ] as const) {
    it(`flips above the field and stays inside a ${width}x${height} viewport`, async () => {
      await page.viewport(width, height);
      const many = Array.from({ length: 60 }, (_, i) => ({ value: `Style ${String(i).padStart(2, "0")}` }));
      render(<Harness options={many} style={{ position: "fixed", left: 12, right: 12, bottom: 12 }} />);
      await userEvent.click(field());
      await userEvent.keyboard("{ArrowDown}");
      const list = await screen.findByRole("listbox");
      await new Promise((resolve) => requestAnimationFrame(() => resolve(undefined)));
      const inputRect = field().getBoundingClientRect();
      const rect = list.getBoundingClientRect();
      expect(list.getAttribute("data-side")).toBe("top");
      expect(rect.bottom).toBeLessThanOrEqual(inputRect.top);
      expect(rect.top).toBeGreaterThanOrEqual(0);
      expect(rect.left).toBeGreaterThanOrEqual(0);
      expect(rect.right).toBeLessThanOrEqual(window.innerWidth);
      expect(rect.height).toBeLessThanOrEqual(288);
      // The list is as wide as the field and scrolls inside itself.
      expect(rect.width).toBeGreaterThanOrEqual(inputRect.width - 1);
      expect(list.scrollHeight).toBeGreaterThan(list.clientHeight);
    });
  }

  it("keeps the list inside a short viewport by scrolling it", async () => {
    await page.viewport(640, 300);
    const many = Array.from({ length: 40 }, (_, i) => ({ value: `Style ${i}` }));
    render(<Harness options={many} style={{ position: "fixed", left: 12, right: 12, top: 100 }} />);
    await userEvent.click(field());
    await userEvent.keyboard("{ArrowDown}");
    const list = await screen.findByRole("listbox");
    await new Promise((resolve) => requestAnimationFrame(() => resolve(undefined)));
    const rect = list.getBoundingClientRect();
    expect(rect.top).toBeGreaterThanOrEqual(0);
    expect(rect.bottom).toBeLessThanOrEqual(300);
  });

  it("marks the field invalid for assistive technology when asked", async () => {
    render(
      <ResponsiveHarness>
        <Combobox aria-label="Font" aria-invalid value="zz" onValueChange={() => {}} options={FONTS} />
      </ResponsiveHarness>,
    );
    expect(field().getAttribute("aria-invalid")).toBe("true");
  });

  it("passes a key to the host after its own handling, with defaultPrevented set when the list used it", async () => {
    const seen: { key: string; handled: boolean }[] = [];
    render(
      <ResponsiveHarness>
        <Combobox
          aria-label="Font"
          value=""
          onValueChange={() => {}}
          options={FONTS}
          onKeyDown={(event) => seen.push({ key: event.key, handled: event.defaultPrevented })}
        />
      </ResponsiveHarness>,
    );
    await userEvent.click(field());
    await userEvent.keyboard("{Enter}");
    await userEvent.keyboard("{ArrowDown}{ArrowDown}{Enter}");
    expect(seen).toEqual([
      { key: "Enter", handled: false },
      { key: "ArrowDown", handled: true },
      { key: "ArrowDown", handled: true },
      { key: "Enter", handled: true },
    ]);
  });

  it("inside a dialog, Escape closes the list first and the dialog on the second press", async () => {
    const onOpenChange = vi.fn();
    render(
      <ResponsiveHarness>
        <Dialog
          open
          onOpenChange={onOpenChange}
          title="Style"
          description="Pick a font."
          presentation="dialog"
        >
          <Combobox aria-label="Font" value="" onValueChange={() => {}} options={FONTS} />
        </Dialog>
      </ResponsiveHarness>,
    );
    await userEvent.click(field());
    await userEvent.keyboard("{ArrowDown}");
    await screen.findByRole("listbox");
    await userEvent.keyboard("{Escape}");
    expect(screen.queryByRole("listbox")).toBeNull();
    expect(onOpenChange).not.toHaveBeenCalled();
    await userEvent.keyboard("{Escape}");
    expect(onOpenChange).toHaveBeenCalledWith(false);
  });

  it("inside a modal dialog, a click on an option picks it and does not dismiss the dialog", async () => {
    const onOpenChange = vi.fn();
    render(<ModalHarness onOpenChange={onOpenChange} />);
    await userEvent.click(field());
    await userEvent.keyboard("{ArrowDown}");
    await userEvent.click(await screen.findByRole("option", { name: /Georgia/ }));
    expect(field().value).toBe("Georgia");
    expect(onOpenChange).not.toHaveBeenCalled();
  });
});
