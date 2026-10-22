import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it, vi } from "vitest";
import { Button } from "./Button.tsx";
import { Dialog, DialogFooter } from "./Dialog.tsx";
import { MenuBar, MenuBarItem, MenuBarMenu } from "./MenuBar.tsx";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "./Tabs.tsx";

function DialogHarness({ onOpenChange }: { onOpenChange: (open: boolean) => void }) {
  const [open, setOpen] = useState(false);
  return (
    <>
      <Button onClick={() => setOpen(true)}>Open dialog</Button>
      <Dialog
        open={open}
        onOpenChange={(next) => {
          onOpenChange(next);
          setOpen(next);
        }}
        title="Units"
        description="Choose the drawing units."
        footer={
          <DialogFooter>
            <Button variant="primary" onClick={() => setOpen(false)}>
              OK
            </Button>
            <Button onClick={() => setOpen(false)}>Cancel</Button>
          </DialogFooter>
        }
      >
        <label>
          Precision
          <input defaultValue="4" />
        </label>
      </Dialog>
    </>
  );
}

describe("Dialog", () => {
  it("is named by its title and described, closes on Esc and returns focus to the opener", async () => {
    const onOpenChange = vi.fn();
    render(<DialogHarness onOpenChange={onOpenChange} />);
    const opener = screen.getByRole("button", { name: "Open dialog" });
    await userEvent.click(opener);
    const dialog = await screen.findByRole("dialog", { name: "Units" });
    expect(dialog.getAttribute("aria-describedby")).toBeTruthy();
    expect(screen.getByText("Choose the drawing units.")).toBeTruthy();
    await userEvent.keyboard("{Escape}");
    expect(onOpenChange).toHaveBeenLastCalledWith(false);
    expect(screen.queryByRole("dialog")).toBeNull();
    await waitFor(() => expect(document.activeElement).toBe(opener));
  });

  it("closes with the Cancel button", async () => {
    render(<DialogHarness onOpenChange={() => {}} />);
    await userEvent.click(screen.getByRole("button", { name: "Open dialog" }));
    await userEvent.click(await screen.findByRole("button", { name: "Cancel" }));
    expect(screen.queryByRole("dialog")).toBeNull();
  });
});

describe("MenuBar", () => {
  it("opens a menu with the keyboard and runs an item", async () => {
    const onSelect = vi.fn();
    render(
      <MenuBar aria-label="Main menu">
        <MenuBarMenu label="File">
          <MenuBarItem onSelect={onSelect}>New</MenuBarItem>
          <MenuBarItem disabled>Open</MenuBarItem>
        </MenuBarMenu>
        <MenuBarMenu label="Edit" />
      </MenuBar>,
    );
    expect(screen.getAllByRole("menuitem")).toHaveLength(2);
    await userEvent.tab();
    await userEvent.keyboard("{Enter}");
    const menu = await screen.findByRole("menu");
    expect(menu).toBeTruthy();
    expect(screen.getByRole("menuitem", { name: "Open" }).getAttribute("aria-disabled")).toBe("true");
    await userEvent.keyboard("{Enter}");
    expect(onSelect).toHaveBeenCalledOnce();
  });

  it("moves between menus with the arrow keys", async () => {
    render(
      <MenuBar aria-label="Main menu">
        <MenuBarMenu label="File" />
        <MenuBarMenu label="Edit" />
      </MenuBar>,
    );
    await userEvent.tab();
    expect(document.activeElement).toBe(screen.getByRole("menuitem", { name: "File" }));
    await userEvent.keyboard("{ArrowRight}");
    expect(document.activeElement).toBe(screen.getByRole("menuitem", { name: "Edit" }));
  });
});

describe("Tabs", () => {
  it("switches tabs with the arrow keys", async () => {
    render(
      <Tabs defaultValue="a">
        <TabsList aria-label="Sections">
          <TabsTrigger value="a">Draw</TabsTrigger>
          <TabsTrigger value="b">Modify</TabsTrigger>
        </TabsList>
        <TabsContent value="a">Draw tools</TabsContent>
        <TabsContent value="b">Modify tools</TabsContent>
      </Tabs>,
    );
    await userEvent.tab();
    expect(screen.getByText("Draw tools")).toBeTruthy();
    await userEvent.keyboard("{ArrowRight}");
    expect(screen.getByRole("tab", { name: "Modify" }).getAttribute("aria-selected")).toBe("true");
    expect(screen.getByText("Modify tools")).toBeTruthy();
  });
});
