import { createMemoryHistory } from "@tanstack/react-router";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { App } from "./App.tsx";
import { createAppRouter } from "./router.tsx";

beforeEach(() => {
  // English whatever the language of the machine running the tests.
  localStorage.setItem("bidcad:ui", JSON.stringify({ version: 1, state: { language: "en" } }));
});

afterEach(() => {
  localStorage.removeItem("bidcad:ui");
});

function renderAt(path: string) {
  const router = createAppRouter(createMemoryHistory({ initialEntries: [path] }));
  return render(<App router={router} />);
}

describe("routing", () => {
  it("shows the embeddable workbench at /", async () => {
    renderAt("/");
    expect(await screen.findByRole("menubar", { name: "Main menu" })).toBeTruthy();
    expect(document.getElementById("bc-canvas")).toBeInstanceOf(HTMLCanvasElement);
    expect(document.querySelectorAll(".bidcad-root:not(.bidcad-portal)")).toHaveLength(1);
  });

  it("fills the viewport with the workbench", async () => {
    renderAt("/");
    const page = (await screen.findByRole("menubar", { name: "Main menu" })).closest(".shell-page");
    const rect = page?.getBoundingClientRect();
    expect(rect?.height).toBe(innerHeight);
    expect(document.querySelector(".bidcad-root")?.getBoundingClientRect().height).toBe(innerHeight);
  });

  it("shows a 404 page for unknown paths and links back", async () => {
    renderAt("/does/not/exist");
    expect(await screen.findByRole("heading", { name: "Page not found" })).toBeTruthy();
    expect(screen.queryByRole("menubar")).toBeNull();
    await userEvent.click(screen.getByRole("link", { name: "Back to the workbench" }));
    expect(await screen.findByRole("menubar", { name: "Main menu" })).toBeTruthy();
  });
});
