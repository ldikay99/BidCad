// Preloadable dialogs: once its module is loaded, a dialog renders in the same pass that asks for it (no
// Suspense fallback, so no reveal throttle on its first opening); a failed load is retried; idle preloading
// loads one module per idle period and stops when cancelled.
import { render, screen } from "@testing-library/react";
import { type ReactNode, Suspense } from "react";
import { describe, expect, it, vi } from "vitest";
import { type IdleScheduler, preloadable, preloadWhenIdle } from "./preload.ts";

function Label({ text }: { text: string }) {
  return <p>{text}</p>;
}

/** A Suspense fallback that counts how often it was rendered. */
function Fallback({ counter }: { counter: { fallbacks: number } }) {
  counter.fallbacks += 1;
  return <span>Loading</span>;
}

/** Renders `node` in a Suspense boundary whose fallback counts how often it was rendered. */
function renderCounting(node: ReactNode) {
  const counter = { fallbacks: 0 };
  render(<Suspense fallback={<Fallback counter={counter} />}>{node}</Suspense>);
  return counter;
}

describe("preloadable", () => {
  it("renders a preloaded module in the first pass, without the fallback", async () => {
    const load = vi.fn(async () => ({ default: Label }));
    const dialog = preloadable(load);
    expect(dialog.loaded).toBe(false);
    await dialog.preload();
    expect(dialog.loaded).toBe(true);

    const counter = renderCounting(<dialog.Component text="Ready" />);
    // Synchronously after the render: no fallback was ever shown.
    expect(screen.getByText("Ready")).toBeTruthy();
    expect(counter.fallbacks).toBe(0);
    expect(load).toHaveBeenCalledTimes(1);
  });

  it("still loads on demand when it was not preloaded (the fallback shows first)", async () => {
    const dialog = preloadable(async () => ({ default: Label }));
    const counter = renderCounting(<dialog.Component text="Later" />);
    expect(counter.fallbacks).toBeGreaterThan(0);
    expect(await screen.findByText("Later")).toBeTruthy();
    expect(dialog.loaded).toBe(true);
  });

  it("loads the module once however often it is preloaded", async () => {
    const load = vi.fn(async () => ({ default: Label }));
    const dialog = preloadable(load);
    await Promise.all([dialog.preload(), dialog.preload(), dialog.preload()]);
    expect(load).toHaveBeenCalledTimes(1);
  });

  it("does not reject when loading fails, and loads again next time", async () => {
    const load = vi
      .fn<() => Promise<{ default: typeof Label }>>()
      .mockRejectedValueOnce(new Error("network"))
      .mockResolvedValue({ default: Label });
    const dialog = preloadable(load);
    await expect(dialog.preload()).resolves.toBeUndefined();
    expect(dialog.loaded).toBe(false);
    await dialog.preload();
    expect(dialog.loaded).toBe(true);
    expect(load).toHaveBeenCalledTimes(2);
  });
});

describe("preloadWhenIdle", () => {
  /** A scheduler that runs tasks only when the test says so. */
  function manual() {
    const tasks: (() => void)[] = [];
    const cancelled: number[] = [];
    const schedule: IdleScheduler = (task) => {
      const at = tasks.push(task) - 1;
      return () => cancelled.push(at);
    };
    return { tasks, cancelled, schedule };
  }
  const flush = () => new Promise((resolve) => setTimeout(resolve, 0));

  it("loads one item per idle period, in order", async () => {
    const order: string[] = [];
    const item = (name: string) => ({
      preload: async () => {
        order.push(name);
      },
    });
    const idle = manual();
    preloadWhenIdle([item("a"), item("b"), item("c")], idle.schedule);
    expect(idle.tasks).toHaveLength(1);
    expect(order).toEqual([]);
    for (let i = 0; i < 3; i += 1) {
      idle.tasks[i]?.();
      await flush();
    }
    expect(order).toEqual(["a", "b", "c"]);
    expect(idle.tasks).toHaveLength(3);
  });

  it("stops when cancelled: the pending idle task is cancelled and nothing more is scheduled", async () => {
    const loaded: string[] = [];
    let finish: () => void = () => undefined;
    const idle = manual();
    const stop = preloadWhenIdle(
      [
        // The first load is still in flight when the preloading is stopped.
        {
          preload: () =>
            new Promise<void>((resolve) => {
              loaded.push("a");
              finish = resolve;
            }),
        },
        {
          preload: async () => {
            loaded.push("b");
          },
        },
      ],
      idle.schedule,
    );
    idle.tasks[0]?.();
    stop();
    expect(idle.cancelled).toEqual([0]);
    finish();
    await flush();
    expect(idle.tasks).toHaveLength(1);
    expect(loaded).toEqual(["a"]);
  });
});
