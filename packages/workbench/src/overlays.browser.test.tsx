// Overlays (dialogs, tooltips) render into the scoped portal container, and their one inline <style>
// is a known, documented requirement for a strict CSP (see README, "Content Security Policy").
import { Button, Dialog, DialogFooter, Tooltip } from "@bidcad/ui-kit";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it } from "vitest";
import "../test/styles.ts";
import { BidCadScope } from "./scope/BidCadScope.tsx";

function Harness() {
  const [open, setOpen] = useState(false);
  return (
    <BidCadScope locale="en" theme="light">
      <Tooltip content="Open the units dialog">
        <Button onClick={() => setOpen(true)}>Units</Button>
      </Tooltip>
      <Dialog
        open={open}
        onOpenChange={setOpen}
        title="Drawing units"
        description="Choose the drawing units."
        footer={
          <DialogFooter>
            <Button onClick={() => setOpen(false)}>Close</Button>
          </DialogFooter>
        }
      >
        <p>Body</p>
      </Dialog>
    </BidCadScope>
  );
}

describe("overlays in the workbench scope", () => {
  it("renders dialogs inside the themed portal container and styles them from the tokens", async () => {
    render(<Harness />);
    await userEvent.click(screen.getByRole("button", { name: "Units" }));
    const dialog = await screen.findByRole("dialog", { name: "Drawing units" });
    const portal = dialog.closest<HTMLElement>(".bidcad-portal");
    expect(portal?.parentElement).toBe(document.body);
    expect(portal?.dataset.theme).toBe("light");
    expect(getComputedStyle(dialog).position).toBe("fixed");
    expect(getComputedStyle(dialog).backgroundColor).not.toBe("rgba(0, 0, 0, 0)");
    expect(getComputedStyle(dialog).getPropertyValue("--bc-panel").trim()).toBe("#f3f5f8");
  });

  it("renders tooltips inside the portal container", async () => {
    render(<Harness />);
    await userEvent.hover(screen.getByRole("button", { name: "Units" }));
    const tip = await screen.findByRole("tooltip");
    expect(tip.closest(".bidcad-portal")).not.toBeNull();
  });

  it("adds exactly one <style> element while a modal dialog is open (scroll lock)", async () => {
    const styleCount = () => document.querySelectorAll("style").length;
    render(<Harness />);
    const before = styleCount();
    await userEvent.click(screen.getByRole("button", { name: "Units" }));
    await screen.findByRole("dialog", { name: "Drawing units" });
    // react-remove-scroll-bar injects `body[data-scroll-locked]` rules; a CSP must allow it (nonce).
    expect(styleCount()).toBe(before + 1);
    expect(document.body.hasAttribute("data-scroll-locked")).toBe(true);
    await userEvent.keyboard("{Escape}");
  });

  it("gives that <style> the host's CSP nonce when the host provides one the usual way", async () => {
    const holder = globalThis as { __webpack_nonce__?: string };
    holder.__webpack_nonce__ = "host-nonce";
    try {
      render(<Harness />);
      const known = new Set(document.querySelectorAll("style"));
      await userEvent.click(screen.getByRole("button", { name: "Units" }));
      await screen.findByRole("dialog", { name: "Drawing units" });
      const added = [...document.querySelectorAll("style")].filter((element) => !known.has(element));
      expect(added.map((element) => element.nonce)).toEqual(["host-nonce"]);
      await userEvent.keyboard("{Escape}");
    } finally {
      delete holder.__webpack_nonce__;
    }
  });
});
