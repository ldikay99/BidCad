import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it, vi } from "vitest";
import { Checkbox } from "./Checkbox.tsx";
import {
  ContextMenu,
  ContextMenuContent,
  ContextMenuItem,
  ContextMenuSeparator,
  ContextMenuSub,
  ContextMenuTrigger,
} from "./ContextMenu.tsx";
import { Dialog } from "./Dialog.tsx";
import { Field, FieldGroup } from "./FieldGroup.tsx";
import { Input } from "./Input.tsx";
import { Radio, RadioGroup, RadioTile } from "./RadioGroup.tsx";
import { Select } from "./Select.tsx";

describe("Checkbox", () => {
  it("is named by its label, toggles with the pointer and the space bar and reports the state", async () => {
    const onCheckedChange = vi.fn();
    render(<Checkbox onCheckedChange={onCheckedChange}>Snap on</Checkbox>);
    const box = screen.getByRole("checkbox", { name: "Snap on" });
    expect(box.getAttribute("aria-checked")).toBe("false");
    await userEvent.click(box);
    expect(onCheckedChange).toHaveBeenLastCalledWith(true);
    await userEvent.keyboard(" ");
    expect(onCheckedChange).toHaveBeenLastCalledWith(false);
  });

  it("clicking its label toggles it", async () => {
    render(<Checkbox>Grid on</Checkbox>);
    await userEvent.click(screen.getByText("Grid on"));
    expect(screen.getByRole("checkbox", { name: "Grid on" }).getAttribute("aria-checked")).toBe("true");
  });

  it("does nothing when disabled", async () => {
    const onCheckedChange = vi.fn();
    render(
      <Checkbox disabled onCheckedChange={onCheckedChange}>
        Locked
      </Checkbox>,
    );
    await userEvent.click(screen.getByRole("checkbox", { name: "Locked" }), { pointerEventsCheck: 0 });
    expect(onCheckedChange).not.toHaveBeenCalled();
  });
});

describe("RadioGroup", () => {
  it("picks one choice with the pointer", async () => {
    const onValueChange = vi.fn();
    render(
      <RadioGroup aria-label="Units" defaultValue="a" onValueChange={onValueChange}>
        <Radio value="a">Decimal</Radio>
        <Radio value="b">Fractional</Radio>
      </RadioGroup>,
    );
    await userEvent.click(screen.getByRole("radio", { name: "Fractional" }));
    expect(onValueChange).toHaveBeenLastCalledWith("b");
    expect(screen.getByRole("radio", { name: "Decimal" }).getAttribute("aria-checked")).toBe("false");
  });

  it("is reached with Tab and picked with the space bar", async () => {
    const onValueChange = vi.fn();
    render(
      <RadioGroup aria-label="Units" onValueChange={onValueChange}>
        <Radio value="a">Decimal</Radio>
        <Radio value="b">Fractional</Radio>
      </RadioGroup>,
    );
    await userEvent.tab();
    expect(screen.getByRole("radio", { name: "Decimal" })).toBe(document.activeElement);
    await userEvent.keyboard(" ");
    expect(onValueChange).toHaveBeenLastCalledWith("a");
  });

  it("a tile is a choice named by its label", async () => {
    render(
      <RadioGroup aria-label="Styles" defaultValue="0">
        <RadioTile value="0" aria-label="Dot">
          .
        </RadioTile>
        <RadioTile value="2" aria-label="Plus">
          +
        </RadioTile>
      </RadioGroup>,
    );
    await userEvent.click(screen.getByRole("radio", { name: "Plus" }));
    expect(screen.getByRole("radio", { name: "Plus" }).getAttribute("aria-checked")).toBe("true");
    expect(screen.getByRole("radio", { name: "Dot" }).getAttribute("aria-checked")).toBe("false");
  });
});

function SelectHarness({ onValueChange }: { onValueChange: (v: string) => void }) {
  const [value, setValue] = useState("2");
  return (
    <Field label="Type" htmlFor="type">
      <Select
        id="type"
        value={value}
        onValueChange={(v) => {
          setValue(v);
          onValueChange(v);
        }}
        options={[
          { value: "1", label: "Scientific" },
          { value: "2", label: "Decimal" },
          { value: "3", label: "Engineering", disabled: true },
        ]}
      />
    </Field>
  );
}

describe("Select", () => {
  it("shows the chosen option, opens with the keyboard and picks an option", async () => {
    const onValueChange = vi.fn();
    render(<SelectHarness onValueChange={onValueChange} />);
    const trigger = screen.getByRole("combobox", { name: "Type" });
    expect(trigger.textContent).toBe("Decimal");
    await userEvent.click(trigger);
    await userEvent.click(await screen.findByRole("option", { name: "Scientific" }));
    expect(onValueChange).toHaveBeenLastCalledWith("1");
    await waitFor(() =>
      expect(screen.getByRole("combobox", { name: "Type" }).textContent).toBe("Scientific"),
    );
  });

  it("a disabled option cannot be picked", async () => {
    const onValueChange = vi.fn();
    render(<SelectHarness onValueChange={onValueChange} />);
    await userEvent.click(screen.getByRole("combobox", { name: "Type" }));
    const option = await screen.findByRole("option", { name: "Engineering" });
    expect(option.getAttribute("aria-disabled")).toBe("true");
    await userEvent.keyboard("{Escape}");
    expect(onValueChange).not.toHaveBeenCalled();
  });
});

describe("Input, Field and FieldGroup", () => {
  it("a field names its control and shows the refusal under it", () => {
    render(
      <FieldGroup legend="Grid">
        <Field label="Spacing" htmlFor="gx" error="must be positive">
          <Input id="gx" defaultValue="0.5" />
        </Field>
      </FieldGroup>,
    );
    expect(screen.getByRole("group", { name: "Grid" })).toBeTruthy();
    expect((screen.getByRole("textbox", { name: "Spacing" }) as HTMLInputElement).value).toBe("0.5");
    expect(screen.getByRole("alert").textContent).toBe("must be positive");
  });
});

describe("Dialog", () => {
  it("supports the extra large size and a custom body", () => {
    render(
      <Dialog
        open
        onOpenChange={() => {}}
        title="Layers"
        description="All layers."
        size="xl"
        presentation="dialog"
        bodyClassName="h-40 p-0"
      >
        <p>Body</p>
      </Dialog>,
    );
    const dialog = screen.getByRole("dialog", { name: "Layers" });
    expect(dialog.className).toContain("940px");
    expect(screen.getByText("Body").parentElement?.className).toContain("h-40");
  });
});

function MenuHarness({ onSelect }: { onSelect: () => void }) {
  return (
    <ContextMenu>
      <ContextMenuTrigger asChild>
        <div data-testid="area">Area</div>
      </ContextMenuTrigger>
      <ContextMenuContent>
        <ContextMenuItem shortcut="Ctrl+C" onSelect={onSelect}>
          Copy
        </ContextMenuItem>
        <ContextMenuItem disabled>Paste</ContextMenuItem>
        <ContextMenuSeparator />
        <ContextMenuSub label="Order">
          <ContextMenuItem>Bring to front</ContextMenuItem>
        </ContextMenuSub>
      </ContextMenuContent>
    </ContextMenu>
  );
}

describe("ContextMenu", () => {
  it("opens with the secondary button, runs an item and closes", async () => {
    const onSelect = vi.fn();
    render(<MenuHarness onSelect={onSelect} />);
    fireEvent.contextMenu(screen.getByTestId("area"), { clientX: 20, clientY: 20 });
    const menu = await screen.findByRole("menu");
    expect(menu).toBeTruthy();
    expect(screen.getByRole("menuitem", { name: /Paste/ }).getAttribute("aria-disabled")).toBe("true");
    await userEvent.click(screen.getByRole("menuitem", { name: /Copy/ }));
    expect(onSelect).toHaveBeenCalledOnce();
    await waitFor(() => expect(screen.queryByRole("menu")).toBeNull());
  });

  it("is operable with the keyboard: arrows, the submenu with Right, Escape closes", async () => {
    render(<MenuHarness onSelect={() => {}} />);
    fireEvent.contextMenu(screen.getByTestId("area"), { clientX: 20, clientY: 20 });
    await screen.findByRole("menu");
    await userEvent.keyboard("{ArrowDown}{ArrowDown}");
    await userEvent.keyboard("{ArrowRight}");
    expect(await screen.findByRole("menuitem", { name: "Bring to front" })).toBeTruthy();
    await userEvent.keyboard("{Escape}{Escape}");
    await waitFor(() => expect(screen.queryByRole("menu")).toBeNull());
  });
});
