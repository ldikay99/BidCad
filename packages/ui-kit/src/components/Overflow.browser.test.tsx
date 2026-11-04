import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { page } from "vitest/browser";
import { BottomBar, BottomBarItem } from "./BottomBar.tsx";
import { type OverflowItem, OverflowMenu } from "./OverflowMenu.tsx";
import { Popover } from "./Popover.tsx";
import { ResponsiveHarness } from "./responsiveHarness.tsx";

afterEach(async () => {
  await page.viewport(414, 896);
});

function items(onSelect: (id: string) => void): OverflowItem[] {
  return [
    { id: "undo", label: "Undo", icon: "undo", onSelect: () => onSelect("undo") },
    { id: "redo", label: "Redo", icon: "redo", onSelect: () => onSelect("redo") },
    { id: "ortho", label: "Ortho", icon: "ortho", checked: true, onSelect: () => onSelect("ortho") },
    { id: "grid", label: "Grid", checked: false, shortcut: "F7", onSelect: () => onSelect("grid") },
    { id: "plot", label: "Plot", icon: "print", disabled: true, onSelect: () => onSelect("plot") },
  ];
}

describe("OverflowMenu", () => {
  it("keeps everything inline by default and shows no more button", () => {
    render(
      <ResponsiveHarness>
        <OverflowMenu items={items(() => {})} label="Quick access" />
      </ResponsiveHarness>,
    );
    expect(screen.getByRole("toolbar", { name: "Quick access" })).toBeTruthy();
    for (const name of ["Undo", "Redo", "Ortho", "Grid", "Plot"]) {
      expect(screen.getByRole("button", { name }), name).toBeTruthy();
    }
    expect(screen.queryByRole("button", { name: "More" })).toBeNull();
  });

  it("moves the items past maxInline into the more menu, in order", async () => {
    const onSelect = vi.fn();
    render(
      <ResponsiveHarness>
        <OverflowMenu items={items(onSelect)} maxInline={2} moreLabel="More tools" />
      </ResponsiveHarness>,
    );
    expect(screen.queryByRole("button", { name: "Ortho" })).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "More tools" }));
    const menu = await screen.findByRole("menu");
    const labels = Array.from(menu.querySelectorAll("[role^=menuitem]")).map((el) => el.textContent);
    expect(labels).toEqual(["Ortho", "GridF7", "Plot"]);
    await userEvent.click(screen.getByRole("menuitemcheckbox", { name: /Ortho/ }));
    expect(onSelect).toHaveBeenCalledWith("ortho");
    await waitFor(() => expect(screen.queryByRole("menu")).toBeNull());
  });

  it("is operable from the keyboard and reports checked and disabled states", async () => {
    const onSelect = vi.fn();
    render(
      <ResponsiveHarness>
        <OverflowMenu items={items(onSelect)} maxInline={0} />
      </ResponsiveHarness>,
    );
    const more = screen.getByRole("button", { name: "More" });
    more.focus();
    await userEvent.keyboard("{Enter}");
    await screen.findByRole("menu");
    expect(screen.getByRole("menuitemcheckbox", { name: /Ortho/ }).getAttribute("aria-checked")).toBe("true");
    expect(screen.getByRole("menuitemcheckbox", { name: /Grid/ }).getAttribute("aria-checked")).toBe("false");
    expect(screen.getByRole("menuitem", { name: "Plot" }).getAttribute("aria-disabled")).toBe("true");
    await userEvent.keyboard("{ArrowDown}{Enter}");
    expect(onSelect).toHaveBeenCalledTimes(1);
    await userEvent.keyboard("{Escape}");
  });

  it("marks inline toggles with aria-pressed and runs their action", async () => {
    const onSelect = vi.fn();
    render(
      <ResponsiveHarness>
        <OverflowMenu items={items(onSelect)} />
      </ResponsiveHarness>,
    );
    const ortho = screen.getByRole("button", { name: "Ortho" });
    expect(ortho.getAttribute("aria-pressed")).toBe("true");
    expect(screen.getByRole("button", { name: "Grid" }).getAttribute("aria-pressed")).toBe("false");
    await userEvent.click(ortho);
    expect(onSelect).toHaveBeenCalledWith("ortho");
    expect((screen.getByRole("button", { name: "Plot" }) as HTMLButtonElement).disabled).toBe(true);
  });
});

function PopoverHarness({ theme }: { theme?: "dark" | "light" }) {
  const [snap, setSnap] = useState(false);
  return (
    <ResponsiveHarness {...(theme === undefined ? {} : { theme })}>
      <Popover
        title="Drafting aids"
        trigger={<button type="button">Drafting aids</button>}
        side="top"
        closeLabel="Close drafting aids"
      >
        <label>
          <input type="checkbox" checked={snap} onChange={(event) => setSnap(event.target.checked)} />
          Snap
        </label>
      </Popover>
    </ResponsiveHarness>
  );
}

describe("Popover", () => {
  it("anchors a named popover to its trigger on wide viewports, closes on Esc and returns focus", async () => {
    await page.viewport(1024, 768);
    render(<PopoverHarness />);
    const trigger = screen.getByRole("button", { name: "Drafting aids" });
    await userEvent.click(trigger);
    const popover = await screen.findByRole("dialog", { name: "Drafting aids" });
    expect(popover.className).toContain("bc-popover");
    await userEvent.click(screen.getByRole("checkbox", { name: "Snap" }));
    expect((screen.getByRole("checkbox", { name: "Snap" }) as HTMLInputElement).checked).toBe(true);
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(document.activeElement).toBe(trigger);
  });

  it("stays inside the viewport", async () => {
    await page.viewport(1024, 768);
    render(<PopoverHarness />);
    await userEvent.click(screen.getByRole("button", { name: "Drafting aids" }));
    const popover = await screen.findByRole("dialog", { name: "Drafting aids" });
    await waitFor(() => {
      const rect = popover.getBoundingClientRect();
      expect(rect.left).toBeGreaterThanOrEqual(0);
      expect(rect.top).toBeGreaterThanOrEqual(0);
      expect(rect.right).toBeLessThanOrEqual(1024);
    });
  });

  it("becomes a bottom sheet on a phone with the same content", async () => {
    await page.viewport(360, 740);
    render(<PopoverHarness />);
    const trigger = screen.getByRole("button", { name: "Drafting aids" });
    expect(trigger.getAttribute("aria-expanded")).toBe("false");
    await userEvent.click(trigger);
    const sheet = await screen.findByRole("dialog", { name: "Drafting aids" });
    expect(sheet.getAttribute("data-presentation")).toBe("bottom");
    expect(screen.getByRole("checkbox", { name: "Snap" })).toBeTruthy();
    expect(trigger.getAttribute("aria-expanded")).toBe("true");
    await userEvent.click(screen.getByRole("button", { name: "Close drafting aids" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(trigger.getAttribute("aria-expanded")).toBe("false");
  });
});

describe("BottomBar", () => {
  it("is a named toolbar of labelled buttons with a 44 px minimum", async () => {
    const onClick = vi.fn();
    render(
      <ResponsiveHarness>
        <BottomBar label="Workspace">
          <BottomBarItem icon="tool-palettes" label="Tools" onClick={onClick} />
          <BottomBarItem icon="layers-panel" label="Layers" active />
          <BottomBarItem icon="properties" label="Properties" active={false} />
          <BottomBarItem icon="drafting-aids" label="Drafting aids" />
        </BottomBar>
      </ResponsiveHarness>,
    );
    const bar = screen.getByRole("toolbar", { name: "Workspace" });
    expect(bar.querySelectorAll("button")).toHaveLength(4);
    expect(screen.getByRole("button", { name: "Layers" }).getAttribute("aria-pressed")).toBe("true");
    expect(screen.getByRole("button", { name: "Properties" }).getAttribute("aria-pressed")).toBe("false");
    expect(screen.getByRole("button", { name: "Tools" }).hasAttribute("aria-pressed")).toBe(false);
    for (const button of bar.querySelectorAll("button")) {
      const rect = button.getBoundingClientRect();
      expect(rect.height, button.textContent ?? "").toBeGreaterThanOrEqual(44);
      expect(rect.width, button.textContent ?? "").toBeGreaterThanOrEqual(44);
    }
    await userEvent.click(screen.getByRole("button", { name: "Tools" }));
    expect(onClick).toHaveBeenCalledTimes(1);
  });

  it("is as tall as the token plus the safe-area inset and themed in light", () => {
    render(
      <ResponsiveHarness theme="light" style={{ "--bc-safe-bottom": "20px" } as React.CSSProperties}>
        <BottomBar label="Workspace">
          <BottomBarItem icon="layers-panel" label="Layers" />
        </BottomBar>
      </ResponsiveHarness>,
    );
    const bar = screen.getByRole("toolbar", { name: "Workspace" });
    expect(bar.getBoundingClientRect().height).toBe(56 + 20);
    expect(getComputedStyle(bar).backgroundColor).toBe("rgb(221, 226, 233)");
  });
});
