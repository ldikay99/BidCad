import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { page } from "vitest/browser";
import { Drawer, type DrawerProps } from "./Drawer.tsx";
import { ResponsiveHarness } from "./responsiveHarness.tsx";

function Harness({
  onOpenChange,
  theme,
  style,
  ...props
}: Partial<DrawerProps> & {
  onOpenChange?: (open: boolean) => void;
  theme?: "dark" | "light";
  style?: React.CSSProperties;
}) {
  const [open, setOpen] = useState(false);
  return (
    <ResponsiveHarness
      {...(theme === undefined ? {} : { theme })}
      {...(style === undefined ? {} : { style })}
    >
      <button type="button" onClick={() => setOpen(true)}>
        Open layers
      </button>
      <Drawer
        open={open}
        onOpenChange={(next) => {
          onOpenChange?.(next);
          setOpen(next);
        }}
        title="Layers"
        description="Layer list and filters."
        {...props}
      >
        <button type="button">First action</button>
        <button type="button">Second action</button>
      </Drawer>
    </ResponsiveHarness>
  );
}

async function openDrawer() {
  await userEvent.click(screen.getByRole("button", { name: "Open layers" }));
  return screen.findByRole("dialog", { name: "Layers" });
}

afterEach(async () => {
  await page.viewport(414, 896);
});

describe("Drawer (modal)", () => {
  it("is a named, described dialog that moves focus inside", async () => {
    render(<Harness />);
    const dialog = await openDrawer();
    expect(dialog.getAttribute("aria-describedby")).toBeTruthy();
    await waitFor(() => expect(dialog.contains(document.activeElement)).toBe(true));
  });

  it("closes on Esc and gives focus back to the control that opened it", async () => {
    const onOpenChange = vi.fn();
    render(<Harness onOpenChange={onOpenChange} />);
    const opener = screen.getByRole("button", { name: "Open layers" });
    await openDrawer();
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(onOpenChange).toHaveBeenLastCalledWith(false);
    expect(document.activeElement).toBe(opener);
  });

  it("closes on a tap outside, on the overlay", async () => {
    const onOpenChange = vi.fn();
    render(<Harness onOpenChange={onOpenChange} side="left" />);
    await openDrawer();
    const overlay = document.querySelector(".bc-drawer-overlay");
    expect(overlay).not.toBeNull();
    await userEvent.click(overlay as Element);
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(onOpenChange).toHaveBeenLastCalledWith(false);
  });

  it("closes from its close button", async () => {
    render(<Harness closeLabel="Close layers" />);
    await openDrawer();
    await userEvent.click(screen.getByRole("button", { name: "Close layers" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  });

  it("keeps Tab inside while open", async () => {
    render(<Harness />);
    const dialog = await openDrawer();
    for (let i = 0; i < 8; i += 1) {
      await userEvent.tab();
      expect(dialog.contains(document.activeElement), `after ${i + 1} tabs`).toBe(true);
    }
  });

  it("can hide the header and still be named", async () => {
    render(<Harness hideHeader />);
    await openDrawer();
    expect(screen.queryByRole("button", { name: "Close" })).toBeNull();
  });

  it("attaches to its edge and fills the height of the viewport", async () => {
    await page.viewport(390, 700);
    const { unmount } = render(<Harness side="left" />);
    let dialog = await openDrawer();
    await waitFor(() => expect(dialog.getBoundingClientRect().left).toBe(0));
    expect(dialog.getBoundingClientRect().top).toBe(0);
    expect(dialog.getBoundingClientRect().height).toBe(window.innerHeight);
    expect(dialog.getAttribute("data-side")).toBe("left");
    unmount();

    render(<Harness side="right" />);
    dialog = await openDrawer();
    await waitFor(() => expect(Math.round(dialog.getBoundingClientRect().right)).toBe(window.innerWidth));
  });

  it("sits on the bottom edge as a bottom drawer", async () => {
    await page.viewport(390, 700);
    render(<Harness side="bottom" />);
    const dialog = await openDrawer();
    await waitFor(() => expect(Math.round(dialog.getBoundingClientRect().bottom)).toBe(window.innerHeight));
    expect(dialog.getBoundingClientRect().width).toBe(window.innerWidth);
    expect(dialog.getBoundingClientRect().top).toBeGreaterThan(0);
  });

  it("uses the size presets and never exceeds the viewport minus the gutter", async () => {
    await page.viewport(900, 700);
    const { unmount } = render(<Harness size="lg" />);
    let dialog = await openDrawer();
    await waitFor(() => expect(dialog.getBoundingClientRect().width).toBe(400));
    unmount();

    await page.viewport(320, 700);
    render(<Harness size="lg" />);
    dialog = await openDrawer();
    await waitFor(() => expect(dialog.getBoundingClientRect().width).toBe(280));
  });

  it("covers at most 70 % of the width on a short viewport", async () => {
    await page.viewport(740, 360);
    render(<Harness size="lg" />);
    const dialog = await openDrawer();
    await waitFor(() => expect(dialog.getBoundingClientRect().width).toBeLessThanOrEqual(740 * 0.7 + 0.5));
  });

  it("keeps its content clear of the safe-area insets", async () => {
    await page.viewport(390, 700);
    render(
      <Harness
        side="left"
        style={
          {
            "--bc-safe-top": "20px",
            "--bc-safe-left": "12px",
            "--bc-safe-bottom": "8px",
          } as React.CSSProperties
        }
      />,
    );
    const dialog = await openDrawer();
    const css = getComputedStyle(dialog);
    expect(css.paddingTop).toBe("20px");
    expect(css.paddingLeft).toBe("12px");
    expect(css.paddingBottom).toBe("8px");
  });

  it("is themed in dark and in light", async () => {
    const { unmount } = render(<Harness theme="dark" />);
    let dialog = await openDrawer();
    expect(getComputedStyle(dialog).backgroundColor).toBe("rgb(50, 57, 70)");
    unmount();
    render(<Harness theme="light" />);
    dialog = await openDrawer();
    expect(getComputedStyle(dialog).backgroundColor).toBe("rgb(243, 245, 248)");
  });
});

describe("Drawer (docked)", () => {
  it("is a landmark in place, with no overlay, focus trap or Esc handling", async () => {
    const onOpenChange = vi.fn();
    render(
      <ResponsiveHarness>
        <button type="button">Outside</button>
        <Drawer open docked side="right" title="Palettes" onOpenChange={onOpenChange}>
          <button type="button">Inside</button>
        </Drawer>
      </ResponsiveHarness>,
    );
    const aside = screen.getByRole("complementary", { name: "Palettes" });
    expect(aside.getAttribute("data-mode")).toBe("docked");
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(getComputedStyle(aside).position).toBe("relative");
    expect(aside.getBoundingClientRect().width).toBe(320);

    await userEvent.click(screen.getByRole("button", { name: "Outside" }));
    await userEvent.keyboard("{Escape}");
    expect(onOpenChange).not.toHaveBeenCalled();
    expect(screen.getByRole("button", { name: "Inside" })).toBeTruthy();
  });

  it("renders nothing while closed", () => {
    render(
      <ResponsiveHarness>
        <Drawer open={false} docked title="Palettes" onOpenChange={() => {}}>
          Body
        </Drawer>
      </ResponsiveHarness>,
    );
    expect(screen.queryByRole("complementary")).toBeNull();
  });
});
