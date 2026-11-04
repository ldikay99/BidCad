import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { page } from "vitest/browser";
import { assertNoNativeControls } from "../testing/index.ts";
import { IconButton } from "./IconButton.tsx";
import { ResponsiveHarness } from "./responsiveHarness.tsx";
import { Tooltip, useTooltip, WithTooltip } from "./Tooltip.tsx";

afterEach(async () => {
  await page.viewport(414, 896);
});

const FAST = { delay: 20, longPressMs: 40 } as const;

function Custom() {
  const { triggerProps, ref, tooltip } = useTooltip({ content: "Custom tip", ...FAST });
  return (
    <>
      <button type="button" ref={ref as never} {...triggerProps}>
        Custom
      </button>
      {tooltip}
    </>
  );
}

function inViewport(rect: DOMRect) {
  expect(rect.left).toBeGreaterThanOrEqual(0);
  expect(rect.top).toBeGreaterThanOrEqual(0);
  expect(rect.right).toBeLessThanOrEqual(window.innerWidth);
  expect(rect.bottom).toBeLessThanOrEqual(window.innerHeight);
}

describe("Tooltip", () => {
  it("shows on hover after the delay, describes the trigger, and hides on leave", async () => {
    render(
      <ResponsiveHarness style={{ padding: 120 }}>
        <Tooltip content="Draw a line" {...FAST}>
          <button type="button">Line</button>
        </Tooltip>
      </ResponsiveHarness>,
    );
    const button = screen.getByRole("button", { name: "Line" });
    expect(button.getAttribute("aria-describedby")).toBeNull();
    await userEvent.hover(button);
    const tip = await screen.findByRole("tooltip");
    expect(tip.textContent).toBe("Draw a line");
    expect(button.getAttribute("aria-describedby")).toBe(tip.id);
    await userEvent.unhover(button);
    await waitFor(() => expect(screen.queryByRole("tooltip")).toBeNull());
    expect(button.getAttribute("aria-describedby")).toBeNull();
  });

  it("does not appear before the delay", async () => {
    render(
      <ResponsiveHarness style={{ padding: 120 }}>
        <Tooltip content="Slow" delay={300}>
          <button type="button">Slow</button>
        </Tooltip>
      </ResponsiveHarness>,
    );
    await userEvent.hover(screen.getByRole("button", { name: "Slow" }));
    expect(screen.queryByRole("tooltip")).toBeNull();
    await new Promise((resolve) => setTimeout(resolve, 100));
    expect(screen.queryByRole("tooltip")).toBeNull();
    expect(await screen.findByRole("tooltip")).toBeTruthy();
  });

  it("shows for keyboard focus, closes with Escape and keeps the focus", async () => {
    render(
      <ResponsiveHarness style={{ padding: 120 }}>
        <Tooltip content="Undo" {...FAST}>
          <button type="button">Undo</button>
        </Tooltip>
      </ResponsiveHarness>,
    );
    await userEvent.tab();
    const button = screen.getByRole("button", { name: "Undo" });
    expect(document.activeElement).toBe(button);
    expect(await screen.findByRole("tooltip")).toBeTruthy();
    await userEvent.keyboard("{Escape}");
    expect(screen.queryByRole("tooltip")).toBeNull();
    expect(document.activeElement).toBe(button);
  });

  it("a mouse press hides it and runs the click; focus from a click does not summon it", async () => {
    const onClick = vi.fn();
    render(
      <ResponsiveHarness style={{ padding: 120 }}>
        <Tooltip content="Redo" {...FAST}>
          <button type="button" onClick={onClick}>
            Redo
          </button>
        </Tooltip>
      </ResponsiveHarness>,
    );
    const button = screen.getByRole("button", { name: "Redo" });
    await userEvent.hover(button);
    await screen.findByRole("tooltip");
    await userEvent.click(button);
    expect(onClick).toHaveBeenCalledOnce();
    expect(screen.queryByRole("tooltip")).toBeNull();
  });

  it("a touch long press shows it and swallows the click that follows", async () => {
    const onClick = vi.fn();
    render(
      <ResponsiveHarness style={{ padding: 120 }}>
        <Tooltip content="Trim" {...FAST}>
          <button type="button" onClick={onClick}>
            Trim
          </button>
        </Tooltip>
      </ResponsiveHarness>,
    );
    const button = screen.getByRole("button", { name: "Trim" });
    const touch = { pointerType: "touch", pointerId: 5, isPrimary: true, clientX: 10, clientY: 10 };
    fireEvent.pointerDown(button, touch);
    expect(await screen.findByRole("tooltip")).toBeTruthy();
    fireEvent.pointerUp(button, touch);
    fireEvent.click(button);
    expect(onClick).not.toHaveBeenCalled();
    // The next tap works normally.
    fireEvent.pointerDown(button, { ...touch, clientX: 10 });
    fireEvent.pointerUp(button, touch);
    fireEvent.click(button);
    expect(onClick).toHaveBeenCalledOnce();
  });

  it("a short touch tap, or a touch that moves, does not show it", async () => {
    const onClick = vi.fn();
    render(
      <ResponsiveHarness style={{ padding: 120 }}>
        <Tooltip content="Move" {...FAST}>
          <button type="button" onClick={onClick}>
            Move
          </button>
        </Tooltip>
      </ResponsiveHarness>,
    );
    const button = screen.getByRole("button", { name: "Move" });
    const touch = { pointerType: "touch", pointerId: 6, isPrimary: true, clientX: 10, clientY: 10 };
    fireEvent.pointerDown(button, touch);
    fireEvent.pointerUp(button, touch);
    fireEvent.click(button);
    expect(onClick).toHaveBeenCalledOnce();
    fireEvent.pointerDown(button, touch);
    fireEvent.pointerMove(button, { ...touch, clientX: 60 });
    await new Promise((resolve) => setTimeout(resolve, 120));
    expect(screen.queryByRole("tooltip")).toBeNull();
  });

  it("only one tooltip is open at a time", async () => {
    render(
      <ResponsiveHarness style={{ padding: 120 }}>
        <Tooltip content="First" {...FAST}>
          <button type="button">One</button>
        </Tooltip>
        <Tooltip content="Second" {...FAST}>
          <button type="button">Two</button>
        </Tooltip>
      </ResponsiveHarness>,
    );
    await userEvent.hover(screen.getByRole("button", { name: "One" }));
    await screen.findByText("First");
    await userEvent.hover(screen.getByRole("button", { name: "Two" }));
    await screen.findByText("Second");
    await waitFor(() => expect(screen.queryByText("First")).toBeNull());
    expect(screen.getAllByRole("tooltip")).toHaveLength(1);
  });

  it("shows only when the text is cut off, with onlyWhenTruncated", async () => {
    render(
      <ResponsiveHarness style={{ padding: 120 }}>
        <div style={{ width: 60 }}>
          <Tooltip content="A very long layer name" onlyWhenTruncated {...FAST}>
            <span
              style={{ display: "block", overflow: "hidden", whiteSpace: "nowrap", textOverflow: "ellipsis" }}
            >
              A very long layer name
            </span>
          </Tooltip>
          <Tooltip content="Short" onlyWhenTruncated {...FAST}>
            <span style={{ display: "block" }}>Short</span>
          </Tooltip>
        </div>
      </ResponsiveHarness>,
    );
    await userEvent.hover(screen.getByText("Short"));
    await new Promise((resolve) => setTimeout(resolve, 120));
    expect(screen.queryByRole("tooltip")).toBeNull();
    await userEvent.hover(screen.getByText("A very long layer name"));
    expect((await screen.findByRole("tooltip")).textContent).toBe("A very long layer name");
  });

  it("WithTooltip shows the shortcut and explains a disabled control", async () => {
    render(
      <ResponsiveHarness style={{ padding: 120 }}>
        <WithTooltip label="Line" shortcut="L" {...FAST}>
          <button type="button">Line</button>
        </WithTooltip>
        <WithTooltip label="Nothing to undo" disabled {...FAST}>
          <button type="button" disabled>
            Undo
          </button>
        </WithTooltip>
      </ResponsiveHarness>,
    );
    await userEvent.hover(screen.getByRole("button", { name: "Line" }));
    const tip = await screen.findByRole("tooltip");
    expect(tip.textContent).toBe("LineL");
    expect(tip.querySelector("kbd")?.textContent).toBe("L");
    await userEvent.unhover(screen.getByRole("button", { name: "Line" }));
    await waitFor(() => expect(screen.queryByRole("tooltip")).toBeNull());
    await userEvent.hover(screen.getByRole("button", { name: "Undo" }).parentElement as HTMLElement);
    expect((await screen.findByRole("tooltip")).textContent).toBe("Nothing to undo");
  });

  it("IconButton uses it: no native title, a tooltip on hover", async () => {
    render(
      <ResponsiveHarness style={{ padding: 120 }}>
        <IconButton icon="line" label="Line" />
      </ResponsiveHarness>,
    );
    const button = screen.getByRole("button", { name: "Line" });
    expect(button.getAttribute("title")).toBeNull();
    await userEvent.hover(button);
    expect((await screen.findByRole("tooltip", {}, { timeout: 2000 })).textContent).toBe("Line");
    assertNoNativeControls(document.body);
  });

  it("useTooltip works on a trigger you spread props on yourself", async () => {
    render(
      <ResponsiveHarness style={{ padding: 120 }}>
        <Custom />
      </ResponsiveHarness>,
    );
    await userEvent.hover(screen.getByRole("button", { name: "Custom" }));
    expect((await screen.findByRole("tooltip")).textContent).toBe("Custom tip");
  });

  it("is themed with the tokens in dark and light", async () => {
    const expected = { dark: "rgb(35, 40, 48)", light: "rgb(221, 226, 233)" } as const;
    for (const theme of ["dark", "light"] as const) {
      const view = render(
        <ResponsiveHarness theme={theme}>
          <Tooltip content="Themed" {...FAST}>
            <button type="button">Themed</button>
          </Tooltip>
        </ResponsiveHarness>,
      );
      await userEvent.hover(screen.getByRole("button", { name: "Themed" }));
      const tip = await screen.findByRole("tooltip");
      expect(getComputedStyle(tip).backgroundColor).toBe(expected[theme]);
      view.unmount();
    }
  });

  for (const [width, height] of [
    [360, 740],
    [1440, 900],
  ] as const) {
    it(`stays inside a ${width}x${height} viewport from every corner`, async () => {
      await page.viewport(width, height);
      const corners = [
        { left: 0, top: 0, side: "top" },
        { right: 0, top: 0, side: "right" },
        { left: 0, bottom: 0, side: "bottom" },
        { right: 0, bottom: 0, side: "left" },
      ] as const;
      for (const corner of corners) {
        const { side, ...position } = corner;
        const view = render(
          <ResponsiveHarness>
            <Tooltip
              content="A fairly long tooltip text that wraps inside the limits of the viewport"
              side={side}
              {...FAST}
            >
              <button type="button" style={{ position: "fixed", width: 32, height: 32, ...position }}>
                Corner
              </button>
            </Tooltip>
          </ResponsiveHarness>,
        );
        await userEvent.hover(screen.getByRole("button", { name: "Corner" }));
        const tip = await screen.findByRole("tooltip");
        await new Promise((resolve) => requestAnimationFrame(() => resolve(undefined)));
        inViewport(tip.getBoundingClientRect());
        view.unmount();
      }
    });
  }
});
