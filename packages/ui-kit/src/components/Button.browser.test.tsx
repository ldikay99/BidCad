import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { Button } from "./Button.tsx";
import { IconButton } from "./IconButton.tsx";
import { Toggle } from "./Toggle.tsx";

describe("Button", () => {
  it("calls onClick and defaults to type=button", async () => {
    const onClick = vi.fn();
    render(<Button onClick={onClick}>Apply</Button>);
    const button = screen.getByRole("button", { name: "Apply" });
    expect(button).toHaveProperty("type", "button");
    await userEvent.click(button);
    expect(onClick).toHaveBeenCalledOnce();
  });

  it("is operable with the keyboard", async () => {
    const onClick = vi.fn();
    render(<Button onClick={onClick}>Apply</Button>);
    await userEvent.tab();
    await userEvent.keyboard("{Enter}");
    expect(onClick).toHaveBeenCalledOnce();
  });

  it("does not fire when disabled", async () => {
    const onClick = vi.fn();
    render(
      <Button disabled onClick={onClick}>
        Apply
      </Button>,
    );
    await userEvent.click(screen.getByRole("button", { name: "Apply" }), { pointerEventsCheck: 0 });
    expect(onClick).not.toHaveBeenCalled();
  });
});

describe("IconButton", () => {
  it("is named by its label and shows a tooltip on keyboard focus", async () => {
    render(<IconButton icon="line" label="Line" />);
    await userEvent.tab();
    expect(screen.getByRole("button", { name: "Line" })).toBe(document.activeElement);
    expect(await screen.findByRole("tooltip")).toHaveProperty("textContent", "Line");
  });

  it("keeps the name when disabled", () => {
    render(<IconButton icon="line" label="Line" disabled />);
    expect(screen.getByRole("button", { name: "Line" })).toHaveProperty("disabled", true);
  });
});

describe("Toggle", () => {
  it("flips aria-pressed and reports the new state", async () => {
    const onPressedChange = vi.fn();
    render(<Toggle onPressedChange={onPressedChange}>SNAP</Toggle>);
    const toggle = screen.getByRole("button", { name: "SNAP" });
    expect(toggle.getAttribute("aria-pressed")).toBe("false");
    await userEvent.click(toggle);
    expect(toggle.getAttribute("aria-pressed")).toBe("true");
    expect(onPressedChange).toHaveBeenLastCalledWith(true);
    await userEvent.keyboard("{Enter}");
    expect(toggle.getAttribute("aria-pressed")).toBe("false");
  });
});
