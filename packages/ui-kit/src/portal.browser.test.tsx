import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it } from "vitest";
import { Button } from "./components/Button.tsx";
import { Dialog } from "./components/Dialog.tsx";
import { MenuBar, MenuBarItem, MenuBarMenu } from "./components/MenuBar.tsx";
import { Tooltip } from "./components/Tooltip.tsx";
import { PortalContainerProvider } from "./portal.tsx";

const containers: HTMLElement[] = [];

function makeContainer(): HTMLElement {
  const element = document.createElement("div");
  element.id = "overlay-host";
  document.body.append(element);
  containers.push(element);
  return element;
}

afterEach(() => {
  for (const element of containers.splice(0)) element.remove();
});

describe("PortalContainerProvider", () => {
  it("renders menus and tooltips into the given container", async () => {
    const container = makeContainer();
    render(
      <PortalContainerProvider value={container}>
        <MenuBar aria-label="Bar">
          <MenuBarMenu label="File">
            <MenuBarItem>Open</MenuBarItem>
          </MenuBarMenu>
        </MenuBar>
        <Tooltip content="Hint">
          <Button>Hover me</Button>
        </Tooltip>
      </PortalContainerProvider>,
    );
    await userEvent.hover(screen.getByRole("button", { name: "Hover me" }));
    expect((await screen.findByRole("tooltip")).closest("#overlay-host")).toBe(container);
    await userEvent.click(screen.getByRole("menuitem", { name: "File" }));
    expect((await screen.findByRole("menu")).closest("#overlay-host")).toBe(container);
  });

  it("renders dialogs into the given container", async () => {
    const container = makeContainer();
    render(
      <PortalContainerProvider value={container}>
        <Dialog open onOpenChange={() => {}} title="Units" description="Pick units." />
      </PortalContainerProvider>,
    );
    expect((await screen.findByRole("dialog", { name: "Units" })).closest("#overlay-host")).toBe(container);
  });

  it("falls back to the document body without a provider", async () => {
    render(<Dialog open onOpenChange={() => {}} title="Units" description="Pick units." />);
    const dialog = await screen.findByRole("dialog", { name: "Units" });
    expect(dialog.closest("#overlay-host")).toBeNull();
    expect(document.body.contains(dialog)).toBe(true);
  });
});
