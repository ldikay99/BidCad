// Overlays (dialogs, tooltips) render into the scoped portal container and add no inline <style> element, so
// they run under a strict CSP (see README, "Content Security Policy").
import { Button, Dialog, DialogFooter, Tooltip } from "@bidcad/ui-kit";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it } from "vitest";
import "../test/styles.ts";
import { findDialog } from "../test/helpers.ts";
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
    const dialog = await findDialog("Drawing units");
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

  it("adds no <style> element while a modal dialog is open, and still locks the page's scroll", async () => {
    const styleCount = () => document.querySelectorAll("style").length;
    render(<Harness />);
    const before = styleCount();
    await userEvent.click(screen.getByRole("button", { name: "Units" }));
    await findDialog("Drawing units");
    // A strict CSP (`style-src 'self'`) blocks inline <style> elements: the lock is set through the CSSOM.
    expect(styleCount()).toBe(before);
    expect(document.body.hasAttribute("data-bc-scroll-locked")).toBe(true);
    expect(document.body.style.overflow).toBe("hidden");
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(document.body.hasAttribute("data-bc-scroll-locked")).toBe(false));
  });
});
