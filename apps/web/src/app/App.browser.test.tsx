import { createMemoryHistory } from "@tanstack/react-router";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import { resetUi } from "../../test/helpers.ts";
import { App } from "./App.tsx";
import { createAppRouter } from "./router.tsx";

beforeEach(() => resetUi());

function renderAt(path: string) {
  const router = createAppRouter(createMemoryHistory({ initialEntries: [path] }));
  return render(<App router={router} />);
}

describe("routing", () => {
  it("shows the workbench at /", async () => {
    renderAt("/");
    expect(await screen.findByRole("menubar", { name: "Main menu" })).toBeTruthy();
    expect(document.getElementById("bc-canvas")).toBeInstanceOf(HTMLCanvasElement);
  });

  it("shows a 404 page for unknown paths and links back", async () => {
    renderAt("/does/not/exist");
    expect(await screen.findByRole("heading", { name: "Page not found" })).toBeTruthy();
    expect(screen.queryByRole("menubar")).toBeNull();
    await userEvent.click(screen.getByRole("link", { name: "Back to the workbench" }));
    expect(await screen.findByRole("menubar", { name: "Main menu" })).toBeTruthy();
  });
});
