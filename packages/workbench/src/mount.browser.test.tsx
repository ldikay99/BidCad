import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import "../test/styles.ts";
import { resetStorage } from "../test/helpers.ts";
import { createLocalHost, type HostBridge } from "./host/index.ts";
import { type MountedBidCad, mountBidCad } from "./mount.tsx";

let container: HTMLDivElement;
let mounted: MountedBidCad | null = null;

beforeEach(() => {
  resetStorage();
  container = document.createElement("div");
  container.style.height = "600px";
  document.body.append(container);
});

afterEach(() => {
  mounted?.unmount();
  mounted = null;
  container.remove();
  resetStorage();
});

const rootElement = () => container.querySelector<HTMLElement>(".bidcad-root");
const portals = () => document.querySelectorAll(".bidcad-portal");

describe("mountBidCad", () => {
  it("renders the workbench into the element with its own React root", async () => {
    mounted = mountBidCad(container, { locale: "en", theme: "dark" });
    expect(await screen.findByRole("menubar", { name: "Main menu" })).toBeTruthy();
    expect(container.contains(screen.getByRole("menubar"))).toBe(true);
    expect(rootElement()?.dataset.theme).toBe("dark");
    expect(rootElement()?.lang).toBe("en");
  });

  it("applies the class name to the root element", async () => {
    mounted = mountBidCad(container, { locale: "en", className: "host-chosen" });
    await screen.findByRole("menubar");
    expect(rootElement()?.classList.contains("host-chosen")).toBe(true);
    expect(rootElement()?.classList.contains("bidcad-root")).toBe(true);
  });

  it("fills the parent element", async () => {
    mounted = mountBidCad(container, { locale: "en" });
    await screen.findByRole("menubar");
    expect(rootElement()?.getBoundingClientRect().height).toBe(600);
    expect(rootElement()?.getBoundingClientRect().width).toBe(container.getBoundingClientRect().width);
  });

  it("changes the theme and the locale after mounting", async () => {
    mounted = mountBidCad(container, { locale: "en", theme: "dark" });
    await screen.findByRole("menubar");
    mounted.setTheme("light");
    await waitFor(() => expect(rootElement()?.dataset.theme).toBe("light"));
    expect(document.querySelector<HTMLElement>(".bidcad-portal")?.dataset.theme).toBe("light");
    mounted.setLocale("es");
    expect(await screen.findByRole("menuitem", { name: "Archivo" })).toBeTruthy();
    expect(rootElement()?.lang).toBe("es");
  });

  it("removes everything it added to the page when unmounted, and tolerates a second unmount", async () => {
    mounted = mountBidCad(container, { locale: "en" });
    await screen.findByRole("menubar");
    expect(portals()).toHaveLength(1);
    mounted.unmount();
    expect(container.innerHTML).toBe("");
    expect(portals()).toHaveLength(0);
    expect(() => mounted?.unmount()).not.toThrow();
    mounted.setTheme("light");
    expect(container.innerHTML).toBe("");
  });

  it("keeps two workbenches on one page independent", async () => {
    const second = document.createElement("div");
    document.body.append(second);
    const other = mountBidCad(second, { locale: "en", theme: "light" });
    mounted = mountBidCad(container, { locale: "en", theme: "dark" });
    await waitFor(() =>
      expect(document.querySelectorAll(".bidcad-root:not(.bidcad-portal)")).toHaveLength(2),
    );
    expect(portals()).toHaveLength(2);
    expect(rootElement()?.dataset.theme).toBe("dark");
    expect(second.querySelector<HTMLElement>(".bidcad-root")?.dataset.theme).toBe("light");
    other.unmount();
    second.remove();
  });

  it("opens menus into the portal container, inside the scope and the theme", async () => {
    mounted = mountBidCad(container, { locale: "en", theme: "light" });
    await userEvent.click(await screen.findByRole("menuitem", { name: "File" }));
    const menu = await screen.findByRole("menu");
    const portal = menu.closest<HTMLElement>(".bidcad-portal");
    expect(portal?.dataset.theme).toBe("light");
    expect(container.contains(menu)).toBe(false);
    expect(getComputedStyle(menu).getPropertyValue("--bc-text").trim()).not.toBe("");
    await userEvent.keyboard("{Escape}");
  });

  it("does not call the host just by mounting", async () => {
    const host: HostBridge = { ...createLocalHost(), onCommand: vi.fn(), onDirtyChange: vi.fn() };
    mounted = mountBidCad(container, { locale: "en", host });
    await screen.findByRole("menubar");
    expect(host.onCommand).not.toHaveBeenCalled();
    expect(host.onDirtyChange).not.toHaveBeenCalled();
  });
});
