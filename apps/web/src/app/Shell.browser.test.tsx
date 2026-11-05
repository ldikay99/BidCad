import { render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { Shell } from "./Shell.tsx";

const startPath = `${location.pathname}${location.search}`;

beforeEach(() => {
  // English whatever the language of the machine running the tests.
  localStorage.setItem("bidcad:ui", JSON.stringify({ version: 1, state: { language: "en" } }));
});

afterEach(() => {
  localStorage.removeItem("bidcad:ui");
  history.replaceState(null, "", startPath);
});

describe("Shell", () => {
  it("shows the workbench at the root without loading the router", async () => {
    render(<Shell pathname="/" />);
    expect(await screen.findByRole("menubar", { name: "Main menu" })).toBeTruthy();
    expect(document.querySelectorAll(".bidcad-root:not(.bidcad-portal)")).toHaveLength(1);
    expect(screen.queryByRole("heading", { name: "Page not found" })).toBeNull();
  });

  it("hands every other address to the router, which loads on demand", async () => {
    history.replaceState(null, "", "/does/not/exist");
    render(<Shell pathname="/does/not/exist" />);
    expect(await screen.findByRole("heading", { name: "Page not found" })).toBeTruthy();
    expect(screen.queryByRole("menubar")).toBeNull();
  });
});
