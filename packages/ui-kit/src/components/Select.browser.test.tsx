import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it, vi } from "vitest";
import { Select } from "./Select.tsx";

const OPTIONS = [
  { value: "1", label: "Scientific" },
  { value: "2", label: "Decimal" },
  { value: "3", label: "Engineering", disabled: true },
  { value: "4", label: "Fractional" },
  { value: "5", label: "Architectural" },
];

function Harness({
  onValueChange,
  initial = "2",
}: {
  onValueChange?: (v: string) => void;
  initial?: string;
}) {
  const [value, setValue] = useState(initial);
  return (
    <Select
      aria-label="Type"
      value={value}
      onValueChange={(v) => {
        setValue(v);
        onValueChange?.(v);
      }}
      options={OPTIONS}
    />
  );
}

const trigger = () => screen.getByRole("combobox", { name: "Type" });
const highlighted = () => document.querySelector("[role=option][data-highlighted]")?.textContent;

describe("Select keyboard", () => {
  it("opens on ArrowDown with the chosen option highlighted, and focus goes to the list", async () => {
    render(<Harness />);
    trigger().focus();
    await userEvent.keyboard("{ArrowDown}");
    const list = await screen.findByRole("listbox");
    expect(trigger().getAttribute("aria-expanded")).toBe("true");
    await waitFor(() => expect(document.activeElement).toBe(list));
    expect(highlighted()).toBe("Decimal");
    expect(screen.getByRole("option", { name: "Decimal" }).getAttribute("aria-selected")).toBe("true");
  });

  it("arrows skip disabled options, stop at the ends, and Enter picks and returns focus to the control", async () => {
    const onValueChange = vi.fn();
    render(<Harness onValueChange={onValueChange} />);
    trigger().focus();
    await userEvent.keyboard("{Enter}");
    await screen.findByRole("listbox");
    await userEvent.keyboard("{ArrowDown}");
    expect(highlighted()).toBe("Fractional");
    await userEvent.keyboard("{ArrowDown}{ArrowDown}{ArrowDown}");
    expect(highlighted()).toBe("Architectural");
    await userEvent.keyboard("{ArrowUp}");
    expect(highlighted()).toBe("Fractional");
    await userEvent.keyboard("{Home}");
    expect(highlighted()).toBe("Scientific");
    await userEvent.keyboard("{End}");
    expect(highlighted()).toBe("Architectural");
    await userEvent.keyboard("{Enter}");
    expect(onValueChange).toHaveBeenLastCalledWith("5");
    await waitFor(() => expect(screen.queryByRole("listbox")).toBeNull());
    await waitFor(() => expect(document.activeElement).toBe(trigger()));
    expect(trigger().textContent).toBe("Architectural");
  });

  it("typing letters highlights the first option that starts with them; Space picks otherwise", async () => {
    const onValueChange = vi.fn();
    render(<Harness onValueChange={onValueChange} />);
    await userEvent.click(trigger());
    await screen.findByRole("listbox");
    await userEvent.keyboard("fr");
    expect(highlighted()).toBe("Fractional");
    await waitFor(() => expect(highlighted()).toBe("Fractional"));
    // After the search window a Space picks the highlighted option.
    await new Promise((resolve) => setTimeout(resolve, 800));
    await userEvent.keyboard(" ");
    expect(onValueChange).toHaveBeenLastCalledWith("4");
  });

  it("Escape closes the list and keeps the value; a disabled option cannot be picked with the pointer", async () => {
    const onValueChange = vi.fn();
    render(<Harness onValueChange={onValueChange} />);
    await userEvent.click(trigger());
    await userEvent.click(await screen.findByRole("option", { name: "Engineering" }));
    expect(onValueChange).not.toHaveBeenCalled();
    expect(screen.queryByRole("listbox")).not.toBeNull();
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("listbox")).toBeNull());
    expect(trigger().textContent).toBe("Decimal");
  });

  it("a disabled select does not open", async () => {
    render(<Select aria-label="Type" value="1" onValueChange={() => {}} options={OPTIONS} disabled />);
    await userEvent.click(trigger());
    expect(screen.queryByRole("listbox")).toBeNull();
  });
});
