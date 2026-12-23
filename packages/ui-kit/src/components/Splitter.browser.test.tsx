import { fireEvent, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it } from "vitest";
import { Splitter, type SplitterProps } from "./Splitter.tsx";

function Harness({ initial = 200, ...rest }: Partial<SplitterProps> & { initial?: number }) {
  const [value, setValue] = useState(initial);
  return (
    <Splitter
      orientation="vertical"
      value={value}
      min={100}
      max={400}
      onValueChange={setValue}
      label="Resize panel"
      {...rest}
    />
  );
}

function current() {
  return Number(screen.getByRole("separator", { name: "Resize panel" }).getAttribute("aria-valuenow"));
}

describe("Splitter", () => {
  it("exposes separator semantics", () => {
    render(<Harness />);
    const separator = screen.getByRole("separator", { name: "Resize panel" });
    expect(separator.getAttribute("aria-orientation")).toBe("vertical");
    expect(separator.getAttribute("aria-valuemin")).toBe("100");
    expect(separator.getAttribute("aria-valuemax")).toBe("400");
    expect(current()).toBe(200);
  });

  it("goes back with a double click when it can", async () => {
    let times = 0;
    render(<Harness onReset={() => (times += 1)} />);
    await userEvent.dblClick(screen.getByRole("separator", { name: "Resize panel" }));
    expect(times).toBe(1);
  });

  it("resizes with the arrow keys, Shift for big steps, Home and End", async () => {
    render(<Harness />);
    await userEvent.tab();
    await userEvent.keyboard("{ArrowRight}");
    expect(current()).toBe(208);
    await userEvent.keyboard("{ArrowLeft}{ArrowLeft}");
    expect(current()).toBe(192);
    await userEvent.keyboard("{Shift>}{ArrowRight}{/Shift}");
    expect(current()).toBe(224);
    await userEvent.keyboard("{Home}");
    expect(current()).toBe(100);
    await userEvent.keyboard("{End}");
    expect(current()).toBe(400);
    await userEvent.keyboard("{ArrowRight}");
    expect(current()).toBe(400);
  });

  it("resizes by dragging and clamps to the limits", () => {
    render(<Harness />);
    const separator = screen.getByRole("separator", { name: "Resize panel" });
    fireEvent.pointerDown(separator, { clientX: 300, pointerId: 1 });
    fireEvent.pointerMove(separator, { clientX: 350, pointerId: 1 });
    expect(current()).toBe(250);
    fireEvent.pointerMove(separator, { clientX: 900, pointerId: 1 });
    expect(current()).toBe(400);
    fireEvent.pointerUp(separator, { pointerId: 1 });
    fireEvent.pointerMove(separator, { clientX: 0, pointerId: 1 });
    expect(current()).toBe(400);
  });

  it("grows towards the start when inverted (right-hand dock)", async () => {
    render(<Harness invert />);
    const separator = screen.getByRole("separator", { name: "Resize panel" });
    fireEvent.pointerDown(separator, { clientX: 500, pointerId: 1 });
    fireEvent.pointerMove(separator, { clientX: 450, pointerId: 1 });
    expect(current()).toBe(250);
    fireEvent.pointerUp(separator, { pointerId: 1 });
    await userEvent.tab();
    await userEvent.keyboard("{ArrowLeft}");
    expect(current()).toBe(258);
  });

  it("works for horizontal splitters with vertical arrows", async () => {
    render(<Harness orientation="horizontal" />);
    await userEvent.tab();
    await userEvent.keyboard("{ArrowDown}");
    expect(current()).toBe(208);
    await userEvent.keyboard("{ArrowUp}");
    expect(current()).toBe(200);
  });

  it("closes the panel when dragged well past its smallest size, leaving the size as it was", () => {
    let closed = 0;
    render(<Harness onCollapse={() => (closed += 1)} />);
    const handle = screen.getByRole("separator", { name: "Resize panel" });
    fireEvent.pointerDown(handle, { pointerId: 1, clientX: 500 });
    // To the smallest size and a little past it: still open.
    fireEvent.pointerMove(handle, { pointerId: 1, clientX: 370 });
    expect(current()).toBe(100);
    expect(closed).toBe(0);
    fireEvent.pointerMove(handle, { pointerId: 1, clientX: 300 });
    expect(closed).toBe(1);
    expect(current()).toBe(200);
    // The drag is over: moving on does nothing.
    fireEvent.pointerMove(handle, { pointerId: 1, clientX: 600 });
    expect(current()).toBe(200);
    expect(closed).toBe(1);
  });

  it("closes the panel with Enter, and only when it can close", async () => {
    let closed = 0;
    const view = render(<Harness onCollapse={() => (closed += 1)} />);
    await userEvent.tab();
    await userEvent.keyboard("{Enter}");
    expect(closed).toBe(1);
    view.unmount();
    render(<Harness />);
    const handle = screen.getByRole("separator", { name: "Resize panel" });
    fireEvent.pointerDown(handle, { pointerId: 1, clientX: 500 });
    fireEvent.pointerMove(handle, { pointerId: 1, clientX: 0 });
    expect(current()).toBe(100);
  });
});
