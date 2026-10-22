import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { ErrorBoundary } from "./ErrorBoundary.tsx";

let shouldThrow = true;

function Bomb() {
  if (shouldThrow) throw new Error("boom");
  return <p>All good</p>;
}

afterEach(() => {
  vi.restoreAllMocks();
  shouldThrow = true;
});

function silenceReactErrorLogging() {
  // React logs caught render errors; keep the test output clean.
  vi.spyOn(console, "error").mockImplementation(() => {});
}

describe("ErrorBoundary", () => {
  it("renders children when nothing throws", () => {
    shouldThrow = false;
    render(
      <ErrorBoundary>
        <Bomb />
      </ErrorBoundary>,
    );
    expect(screen.getByText("All good")).toBeTruthy();
  });

  it("shows a panel fallback and recovers on Retry", async () => {
    silenceReactErrorLogging();
    render(
      <ErrorBoundary>
        <Bomb />
      </ErrorBoundary>,
    );
    expect(screen.getByRole("alert").textContent).toContain("Something went wrong");
    shouldThrow = false;
    await userEvent.click(screen.getByRole("button", { name: "Retry" }));
    expect(screen.getByText("All good")).toBeTruthy();
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("fills the whole workbench at workbench scope and still offers Retry", async () => {
    silenceReactErrorLogging();
    render(
      <ErrorBoundary scope="workbench">
        <Bomb />
      </ErrorBoundary>,
    );
    expect(screen.queryByRole("button", { name: "Reload" })).toBeNull();
    shouldThrow = false;
    await userEvent.click(screen.getByRole("button", { name: "Retry" }));
    expect(screen.getByText("All good")).toBeTruthy();
  });

  it("copies the error details without crashing when the clipboard is denied", async () => {
    silenceReactErrorLogging();
    const writeText = vi.spyOn(navigator.clipboard, "writeText").mockResolvedValue();
    render(
      <ErrorBoundary>
        <Bomb />
      </ErrorBoundary>,
    );
    await userEvent.click(screen.getByRole("button", { name: "Copy details" }));
    expect(writeText).toHaveBeenCalledOnce();
    expect(String(writeText.mock.calls[0]?.[0])).toContain("boom");

    writeText.mockRejectedValue(new DOMException("denied", "NotAllowedError"));
    await userEvent.click(screen.getByRole("button", { name: "Copy details" }));
    expect(screen.getByRole("alert")).toBeTruthy();
  });

  it("isolates a failing region from its siblings", () => {
    silenceReactErrorLogging();
    render(
      <>
        <ErrorBoundary>
          <Bomb />
        </ErrorBoundary>
        <p>Sibling</p>
      </>,
    );
    expect(screen.getByText("Sibling")).toBeTruthy();
    expect(screen.getByRole("alert")).toBeTruthy();
  });
});
