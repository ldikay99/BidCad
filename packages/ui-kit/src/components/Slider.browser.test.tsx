import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it, vi } from "vitest";
import { Slider } from "./Slider.tsx";

function Controlled({ onCommit }: { onCommit: (v: number) => void }) {
  const [value, setValue] = useState(5);
  return (
    <Slider
      label="Height"
      min={0}
      max={10}
      value={value}
      valueText={`${value} m`}
      onValueChange={setValue}
      onValueCommit={onCommit}
    />
  );
}

describe("Slider", () => {
  it("is named, moves with the arrows, Home and End, and reports the value in words", async () => {
    const onCommit = vi.fn();
    render(<Controlled onCommit={onCommit} />);
    const thumb = screen.getByRole("slider", { name: "Height" });
    expect(thumb.getAttribute("aria-valuetext")).toBe("5 m");
    thumb.focus();
    await userEvent.keyboard("{ArrowRight}");
    expect(thumb.getAttribute("aria-valuenow")).toBe("6");
    expect(onCommit).toHaveBeenLastCalledWith(6);
    await userEvent.keyboard("{End}");
    expect(thumb.getAttribute("aria-valuenow")).toBe("10");
    await userEvent.keyboard("{Home}");
    expect(thumb.getAttribute("aria-valuenow")).toBe("0");
  });

  it("keeps an out-of-range value inside the track", () => {
    render(<Slider label="Level" min={0} max={3} value={9} onValueChange={() => undefined} />);
    expect(screen.getByRole("slider", { name: "Level" }).getAttribute("aria-valuenow")).toBe("3");
  });
});
