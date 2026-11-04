import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { page } from "vitest/browser";
import { Button } from "./Button.tsx";
import { Dialog, DialogFooter, type DialogProps } from "./Dialog.tsx";
import { ResponsiveHarness, settled } from "./responsiveHarness.tsx";
import { Sheet, type SheetPresentation } from "./Sheet.tsx";

function SheetHarness({
  presentation,
  onOpenChange,
}: {
  presentation?: SheetPresentation;
  onOpenChange?: (open: boolean) => void;
}) {
  const [open, setOpen] = useState(false);
  return (
    <ResponsiveHarness>
      <button type="button" onClick={() => setOpen(true)}>
        Open sheet
      </button>
      <Sheet
        open={open}
        onOpenChange={(next) => {
          onOpenChange?.(next);
          setOpen(next);
        }}
        title="Drafting aids"
        description="Turn drafting aids on and off."
        {...(presentation === undefined ? {} : { presentation })}
        footer={
          <DialogFooter>
            <Button variant="primary" onClick={() => setOpen(false)}>
              Done
            </Button>
          </DialogFooter>
        }
      >
        <div style={{ height: 2000 }}>Tall content</div>
      </Sheet>
    </ResponsiveHarness>
  );
}

async function openSheet() {
  await userEvent.click(screen.getByRole("button", { name: "Open sheet" }));
  return screen.findByRole("dialog", { name: "Drafting aids" });
}

afterEach(async () => {
  await page.viewport(414, 896);
});

describe("Sheet", () => {
  it("is a named, described dialog that closes on Esc and returns focus to the opener", async () => {
    const onOpenChange = vi.fn();
    render(<SheetHarness onOpenChange={onOpenChange} />);
    const opener = screen.getByRole("button", { name: "Open sheet" });
    const sheet = await openSheet();
    expect(sheet.getAttribute("aria-describedby")).toBeTruthy();
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(onOpenChange).toHaveBeenLastCalledWith(false);
    expect(document.activeElement).toBe(opener);
  });

  it("closes from the header button", async () => {
    render(<SheetHarness />);
    await openSheet();
    await userEvent.click(screen.getByRole("button", { name: "Close" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  });

  it("fills the viewport and keeps the footer pinned while the body scrolls", async () => {
    await page.viewport(360, 640);
    render(<SheetHarness />);
    const sheet = await openSheet();
    await settled(sheet);
    await waitFor(() => expect(sheet.getBoundingClientRect().width).toBe(360));
    const rect = sheet.getBoundingClientRect();
    expect(rect.top).toBe(0);
    expect(Math.round(rect.bottom)).toBe(640);
    const footer = sheet.querySelector(".bc-sheet-footer");
    const body = sheet.querySelector(".bc-panel-body");
    expect(footer).not.toBeNull();
    expect(body).not.toBeNull();
    expect(Math.round((footer as Element).getBoundingClientRect().bottom)).toBe(640);
    expect((body as HTMLElement).scrollHeight).toBeGreaterThan((body as HTMLElement).clientHeight);
    expect(screen.getByRole("button", { name: "Done" }).getBoundingClientRect().bottom).toBeLessThanOrEqual(
      640,
    );
  });

  it("lifts the footer above the on-screen keyboard and the home indicator", async () => {
    await page.viewport(360, 640);
    render(
      <ResponsiveHarness style={{ "--bc-keyboard-inset": "200px" } as React.CSSProperties}>
        <Sheet open onOpenChange={() => {}} title="Rename" description="Rename it." footer={<p>Footer</p>}>
          Body
        </Sheet>
      </ResponsiveHarness>,
    );
    const sheet = await screen.findByRole("dialog", { name: "Rename" });
    await waitFor(() => expect(Math.round(sheet.getBoundingClientRect().bottom)).toBe(440));
  });

  it("rises from the bottom edge as a bottom sheet and leaves the canvas visible", async () => {
    await page.viewport(360, 640);
    render(<SheetHarness presentation="bottom" />);
    const sheet = await openSheet();
    await waitFor(() => expect(Math.round(sheet.getBoundingClientRect().bottom)).toBe(640));
    expect(sheet.getBoundingClientRect().top).toBeGreaterThanOrEqual(24);
    expect(sheet.getAttribute("data-presentation")).toBe("bottom");
  });

  it("keeps Tab inside while open", async () => {
    render(<SheetHarness />);
    const sheet = await openSheet();
    for (let i = 0; i < 6; i += 1) {
      await userEvent.tab();
      expect(sheet.contains(document.activeElement), `after ${i + 1} tabs`).toBe(true);
    }
  });
});

function DialogHarness(props: Partial<DialogProps>) {
  return (
    <ResponsiveHarness>
      <Dialog
        open
        onOpenChange={() => {}}
        title="Units"
        description="Choose the drawing units."
        footer={
          <DialogFooter>
            <Button variant="primary">OK</Button>
            <Button>Cancel</Button>
          </DialogFooter>
        }
        {...props}
      >
        Precision
      </Dialog>
    </ResponsiveHarness>
  );
}

describe("Dialog presentation", () => {
  it("is a centred dialog on a tablet", async () => {
    await page.viewport(1024, 768);
    render(<DialogHarness />);
    const dialog = await screen.findByRole("dialog", { name: "Units" });
    expect(dialog.getAttribute("data-presentation")).toBe("dialog");
  });

  it("becomes a full-screen sheet on a phone (XS) with the buttons pinned", async () => {
    await page.viewport(360, 740);
    render(<DialogHarness />);
    const dialog = await screen.findByRole("dialog", { name: "Units" });
    expect(dialog.getAttribute("data-presentation")).toBe("full");
    await settled(dialog);
    await waitFor(() => expect(dialog.getBoundingClientRect().width).toBe(360));
    expect(Math.round(dialog.getBoundingClientRect().height)).toBe(740);
    // The footer buttons are the way out: no second Close button.
    expect(screen.queryByRole("button", { name: "Close" })).toBeNull();
    expect(screen.getByRole("button", { name: "OK" }).getBoundingClientRect().bottom).toBeLessThanOrEqual(
      740,
    );
  });

  it("is fully inside a 360x740 phone viewport once open, also when the window shrinks under an open dialog", async () => {
    await page.viewport(1440, 900);
    render(<DialogHarness />);
    const centred = await screen.findByRole("dialog", { name: "Units" });
    expect(centred.getAttribute("data-presentation")).toBe("dialog");
    await page.viewport(360, 740);
    await waitFor(() =>
      expect(screen.getByRole("dialog", { name: "Units" }).getAttribute("data-presentation")).toBe("full"),
    );
    const sheet = screen.getByRole("dialog", { name: "Units" });
    await settled(sheet);
    const box = sheet.getBoundingClientRect();
    expect(getComputedStyle(sheet).position).toBe("fixed");
    expect(box.left).toBeGreaterThanOrEqual(0);
    expect(box.top).toBeGreaterThanOrEqual(0);
    expect(Math.round(box.right)).toBeLessThanOrEqual(360);
    expect(Math.round(box.bottom)).toBeLessThanOrEqual(740);
    expect(Math.round(box.height)).toBe(740);
    expect(screen.getByRole("button", { name: "OK" }).getBoundingClientRect().bottom).toBeLessThanOrEqual(
      740,
    );
  });

  it("becomes a sheet on a short viewport, a phone held sideways", async () => {
    await page.viewport(740, 360);
    render(<DialogHarness />);
    const dialog = await screen.findByRole("dialog", { name: "Units" });
    expect(dialog.getAttribute("data-presentation")).toBe("full");
    await settled(dialog);
    expect(screen.getByRole("button", { name: "Cancel" }).getBoundingClientRect().bottom).toBeLessThanOrEqual(
      360,
    );
  });

  it("drops fixed body heights inside a sheet", async () => {
    await page.viewport(360, 740);
    render(<DialogHarness bodyClassName="h-[480px] max-h-[75vh] px-5 py-4" />);
    const dialog = await screen.findByRole("dialog", { name: "Units" });
    const body = dialog.querySelector(".bc-panel-body");
    expect(body?.className).not.toMatch(/\bh-\[|max-h-/);
    expect(body?.className).toContain("px-5");
  });

  it("can be forced to stay a dialog or to be a sheet", async () => {
    await page.viewport(360, 740);
    const { unmount } = render(<DialogHarness presentation="dialog" />);
    expect((await screen.findByRole("dialog", { name: "Units" })).getAttribute("data-presentation")).toBe(
      "dialog",
    );
    unmount();
    await page.viewport(1280, 800);
    render(<DialogHarness presentation="sheet" />);
    expect((await screen.findByRole("dialog", { name: "Units" })).getAttribute("data-presentation")).toBe(
      "full",
    );
  });

  it("switches live when the viewport is resized, keeping it open", async () => {
    await page.viewport(1024, 768);
    render(<DialogHarness />);
    const before = await screen.findByRole("dialog", { name: "Units" });
    expect(before.getAttribute("data-presentation")).toBe("dialog");
    await page.viewport(360, 740);
    await waitFor(async () =>
      expect((await screen.findByRole("dialog", { name: "Units" })).getAttribute("data-presentation")).toBe(
        "full",
      ),
    );
  });
});
