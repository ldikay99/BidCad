import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { Icon } from "../icons/Icon.tsx";
import { MenuBar, MenuBarItem, MenuBarMenu, MenuBarSeparator, MenuBarSub } from "./MenuBar.tsx";

function harness(onRedo = vi.fn(), onCircle = vi.fn(), onUndo = vi.fn()) {
  render(
    <MenuBar aria-label="Main menu">
      <MenuBarMenu label="Edit">
        <MenuBarItem
          icon={<Icon name="undo" />}
          shortcut="Ctrl+Z"
          disabled
          disabledReason="nothing to undo"
          onSelect={onUndo}
        >
          Undo
        </MenuBarItem>
        <MenuBarItem icon={<Icon name="redo" />} shortcut="Ctrl+Shift+Z" onSelect={onRedo}>
          Redo
        </MenuBarItem>
        <MenuBarSeparator />
        <MenuBarItem disabled>Paste</MenuBarItem>
        <MenuBarSub label="Circle" icon={<Icon name="circle" />}>
          <MenuBarItem onSelect={onCircle}>Center, Radius</MenuBarItem>
          <MenuBarSub label="Tangent">
            <MenuBarItem>Tan, Tan, Radius</MenuBarItem>
          </MenuBarSub>
        </MenuBarSub>
      </MenuBarMenu>
    </MenuBar>,
  );
}

describe("MenuBar items", () => {
  it("shows the icon and the shortcut, and announces the shortcut", async () => {
    harness();
    await userEvent.click(screen.getByRole("menuitem", { name: "Edit" }));
    const redo = await screen.findByRole("menuitem", { name: /Redo/ });
    expect(redo.querySelector("svg")).not.toBeNull();
    expect(redo.textContent).toContain("Ctrl+Shift+Z");
    expect(redo.getAttribute("aria-keyshortcuts")).toBe("Control+Shift+Z");
  });

  it("selects an item, which closes the menu", async () => {
    const onRedo = vi.fn();
    harness(onRedo);
    await userEvent.click(screen.getByRole("menuitem", { name: "Edit" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: /Redo/ }));
    expect(onRedo).toHaveBeenCalledTimes(1);
    await waitFor(() => expect(screen.queryByRole("menu")).toBeNull());
  });

  it("keeps a disabled item with a reason reachable: it shows the reason and does nothing when chosen", async () => {
    const onUndo = vi.fn();
    harness(vi.fn(), vi.fn(), onUndo);
    await userEvent.click(screen.getByRole("menuitem", { name: "Edit" }));
    const undo = await screen.findByRole("menuitem", { name: /Undo/ });
    expect(undo.getAttribute("aria-disabled")).toBe("true");
    await userEvent.hover(undo);
    expect((await screen.findByRole("tooltip")).textContent).toContain("nothing to undo");
    await userEvent.click(undo);
    expect(onUndo).not.toHaveBeenCalled();
    expect(screen.getByRole("menu")).toBeTruthy();
  });

  it("treats a plain disabled item as disabled for the menu itself", async () => {
    harness();
    await userEvent.click(screen.getByRole("menuitem", { name: "Edit" }));
    const paste = await screen.findByRole("menuitem", { name: "Paste" });
    expect(paste.getAttribute("aria-disabled")).toBe("true");
    expect(paste.hasAttribute("data-disabled")).toBe(true);
  });
});

describe("MenuBar submenus", () => {
  it("opens with the pointer and runs a nested item", async () => {
    const onCircle = vi.fn();
    harness(vi.fn(), onCircle);
    await userEvent.click(screen.getByRole("menuitem", { name: "Edit" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Circle" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Center, Radius" }));
    expect(onCircle).toHaveBeenCalledTimes(1);
  });

  it("opens with Right, nests two deep and closes one level with Left", async () => {
    harness();
    screen.getByRole("menuitem", { name: "Edit" }).focus();
    await userEvent.keyboard("{ArrowDown}");
    await screen.findByRole("menu");
    const circle = await screen.findByRole("menuitem", { name: "Circle" });
    circle.focus();
    await userEvent.keyboard("{ArrowRight}");
    const tangent = await screen.findByRole("menuitem", { name: "Tangent" });
    tangent.focus();
    await userEvent.keyboard("{ArrowRight}");
    expect(await screen.findByRole("menuitem", { name: "Tan, Tan, Radius" })).toBeTruthy();
    await userEvent.keyboard("{ArrowLeft}");
    await waitFor(() => expect(screen.queryByRole("menuitem", { name: "Tan, Tan, Radius" })).toBeNull());
    expect(screen.getByRole("menuitem", { name: "Center, Radius" })).toBeTruthy();
  });
});
