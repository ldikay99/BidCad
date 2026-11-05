// Under a strict Content-Security-Policy (`style-src 'self'`) no surface may add a <style> element or write a
// style attribute while parsing markup. Radix's modal scroll lock (react-remove-scroll) injects a <style>
// element into <head>; the dialogs, sheets, drawers and selects here must not, and must still lock the page.
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it } from "vitest";
import { ContextMenu, ContextMenuContent, ContextMenuItem, ContextMenuTrigger } from "./ContextMenu.tsx";
import { Dialog } from "./Dialog.tsx";
import { Drawer } from "./Drawer.tsx";
import { OverflowMenu } from "./OverflowMenu.tsx";
import { ResponsiveHarness } from "./responsiveHarness.tsx";
import { Select } from "./Select.tsx";
import { Sheet } from "./Sheet.tsx";
import { lockPageScroll } from "./scrollLock.ts";

/** The <style> elements in the document that no test harness put there. */
function injectedStyles(): number {
  return document.querySelectorAll("head style:not([data-vitest]):not([data-testid])").length;
}

function Surface({ kind }: { kind: "dialog" | "sheet" | "drawer" }) {
  const [open, setOpen] = useState(false);
  const common = { open, onOpenChange: setOpen, title: "Units", description: "Choose the units." };
  return (
    <ResponsiveHarness>
      <button type="button" onClick={() => setOpen(true)}>
        Open
      </button>
      {kind === "dialog" ? (
        <Dialog {...common} presentation="dialog">
          <p>Body</p>
        </Dialog>
      ) : kind === "sheet" ? (
        <Sheet {...common}>
          <p>Body</p>
        </Sheet>
      ) : (
        <Drawer {...common} side="right">
          <p>Body</p>
        </Drawer>
      )}
    </ResponsiveHarness>
  );
}

describe("modal surfaces under a strict Content-Security-Policy", () => {
  for (const kind of ["dialog", "sheet", "drawer"] as const) {
    it(`a ${kind} adds no <style> element, locks the page while open and restores it on close`, async () => {
      const before = injectedStyles();
      document.body.style.overflow = "scroll";
      render(<Surface kind={kind} />);
      await userEvent.click(screen.getByRole("button", { name: "Open" }));
      await screen.findByRole("dialog", { name: "Units" });
      expect(injectedStyles()).toBe(before);
      expect(document.body.style.overflow).toBe("hidden");
      expect(document.body.hasAttribute("data-bc-scroll-locked")).toBe(true);

      await userEvent.keyboard("{Escape}");
      await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
      await waitFor(() => expect(document.body.style.overflow).toBe("scroll"));
      expect(document.body.hasAttribute("data-bc-scroll-locked")).toBe(false);
      expect(injectedStyles()).toBe(before);
      document.body.style.overflow = "";
    });

    it(`a press on the backdrop closes a ${kind}`, async () => {
      render(<Surface kind={kind} />);
      await userEvent.click(screen.getByRole("button", { name: "Open" }));
      await screen.findByRole("dialog", { name: "Units" });
      const backdrop = document.querySelector("[data-modal-backdrop]");
      expect(backdrop).not.toBeNull();
      // The page behind a modal has pointer events off; the backdrop turns them back on (the dialog's comes
      // from a utility class, which these tests do not load).
      if (kind === "dialog") expect(backdrop?.className).toContain("pointer-events-auto");
      else expect(getComputedStyle(backdrop as Element).pointerEvents).toBe("auto");
      for (const type of ["pointerdown", "mousedown", "pointerup", "mouseup", "click"])
        backdrop?.dispatchEvent(new PointerEvent(type, { bubbles: true, button: 0 }));
      await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    });
  }

  it("a select opens a list without adding a <style> element", async () => {
    const before = injectedStyles();
    render(
      <Select
        aria-label="Type"
        value="a"
        onValueChange={() => {}}
        options={[
          { value: "a", label: "Alpha" },
          { value: "b", label: "Beta" },
        ]}
      />,
    );
    await userEvent.click(screen.getByRole("combobox", { name: "Type" }));
    await screen.findByRole("listbox");
    expect(injectedStyles()).toBe(before);
  });
});

describe("menus under a strict Content-Security-Policy", () => {
  it("a context menu adds no <style> element; a press on the backdrop closes it and reaches nothing behind", async () => {
    const before = injectedStyles();
    let reached = 0;
    render(
      <ResponsiveHarness>
        <ContextMenu>
          <ContextMenuTrigger asChild>
            <button type="button" data-testid="area" onClick={() => reached++}>
              Area
            </button>
          </ContextMenuTrigger>
          <ContextMenuContent>
            <ContextMenuItem>Copy</ContextMenuItem>
          </ContextMenuContent>
        </ContextMenu>
      </ResponsiveHarness>,
    );
    fireEvent.contextMenu(screen.getByTestId("area"), { clientX: 20, clientY: 20 });
    await screen.findByRole("menu");
    expect(injectedStyles()).toBe(before);
    const backdrop = document.querySelector("[data-menu-backdrop]");
    expect(backdrop).not.toBeNull();
    await userEvent.click(backdrop as Element);
    await waitFor(() => expect(screen.queryByRole("menu")).toBeNull());
    expect(reached).toBe(0);
  });

  it("an overflow menu adds no <style> element", async () => {
    const before = injectedStyles();
    render(
      <ResponsiveHarness>
        <OverflowMenu
          label="Quick access"
          items={[
            { id: "a", label: "Alpha", onSelect: () => {} },
            { id: "b", label: "Beta", onSelect: () => {} },
          ]}
          maxInline={0}
        />
      </ResponsiveHarness>,
    );
    await userEvent.click(screen.getByRole("button", { name: "More" }));
    await screen.findByRole("menu");
    expect(injectedStyles()).toBe(before);
  });
});

describe("lockPageScroll", () => {
  it("counts holders: the page scrolls again only when the last one lets go, and a double release is harmless", () => {
    document.body.style.overflow = "auto";
    const first = lockPageScroll();
    const second = lockPageScroll();
    expect(document.body.style.overflow).toBe("hidden");
    first();
    first();
    expect(document.body.style.overflow).toBe("hidden");
    second();
    expect(document.body.style.overflow).toBe("auto");
    expect(document.body.hasAttribute("data-bc-scroll-locked")).toBe(false);
    document.body.style.overflow = "";
  });
});
