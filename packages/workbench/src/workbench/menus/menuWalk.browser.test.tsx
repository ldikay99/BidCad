// P5.9: the menu walk. Against the real engine (needs `cargo xtask wasm --dev`), every leaf of the
// menus the registry generates is clicked, one engine per menu, and each must do something a
// person can see: open a dialog, start a prompt, echo a message on the command line, or put another
// view on the canvas (the plan, the 3D view, both). Never nothing, never a raw error. The registry-level companion (starting, cancelling, JSON forms,
// aliases, shortcuts) is `crates/engine/tests/all/registry_walk.rs`.
import { type CommandInfo, createEngine, type EngineApi, memoryJournal } from "@bidcad/engine-client";
import { configure, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import "../../../test/styles.ts";
import { resetStorage } from "../../../test/helpers.ts";
import { BidCadWorkbench } from "../../BidCadWorkbench.tsx";
import { QUICK_ACCESS, TOOL_SETS } from "../toolbars/toolsets.ts";
import { MENU_LAYOUT, MENU_NAMES, type MenuName } from "./layout.ts";
import { buildMenus, type MenuEntryModel, type MenuItemModel, reachableIds } from "./model.ts";

// Every wait is a round trip through the real engine in a worker, and dialogs load their code the
// first time they open: give them the same allowance as the other real-engine tests.
configure({ asyncUtilTimeout: 15_000 });

/** The engine under test, and what it said while the walk ran. */
interface Walker {
  readonly engine: EngineApi;
  /** Every command-history line the engine logged. */
  readonly log: string[];
  /** The message of every request the engine refused (the workbench shows it in the history). */
  readonly refused: string[];
  /** Which views the canvas has: every time that changed. */
  readonly views: string[];
}

const walkers: Walker[] = [];

beforeEach(() => resetStorage());
afterEach(() => {
  for (const w of walkers.splice(0)) w.engine.terminate();
});

/**
 * Menu items that do not answer (yet): the command id and what a person sees. One line each. The
 * walk fails when one of them starts to answer, so the list only shrinks. Real command bugs: they
 * are reported, not fixed, by the walk.
 */
const KNOWN_GAPS: Readonly<Record<string, string>> = {};

/** What a person must never read on the command line. */
const RAW =
  /invalid parameters for|internal error|\bundefined\b|\[object Object\]|TypeError|panicked|\bNaN\b/;

/**
 * Reads the workbench makes on its own while it is open (the colour swatches read CECOLOR and
 * CECOLOR_RGB, dialogs read `properties` of the selection): they are not the answer to a click, and a
 * refusal of one would be quiet.
 */
const BACKGROUND_READS = /`(getvar|properties)`/;

const host = () => screen.getByTestId("canvas-host");

interface Leaf {
  readonly trail: readonly string[];
  readonly item: MenuItemModel;
}

function leavesOf(entries: readonly MenuEntryModel[], trail: readonly string[]): Leaf[] {
  const out: Leaf[] = [];
  for (const entry of entries) {
    if (entry.kind === "submenu") out.push(...leavesOf(entry.entries, [...trail, entry.label]));
    else if (entry.kind === "item") out.push({ trail, item: entry });
  }
  return out;
}

/** The workbench on a real engine that records what the engine logs and refuses. */
async function startWorkbench(): Promise<Walker> {
  const real = createEngine({ journal: memoryJournal() });
  const log: string[] = [];
  const refused: string[] = [];
  const views: string[] = ["plan"];
  real.onDelta((delta) => {
    log.push(...delta.logAppend);
    if (delta.view3d === undefined || delta.view3d === null) return;
    const now = !delta.view3d.on ? "plan" : delta.view3d.split === undefined ? "3D" : "plan and 3D";
    if (now !== views.at(-1)) views.push(now);
  });
  // Requests the engine refuses reject: note the message the person is shown, then pass it on.
  const engine = new Proxy(real, {
    get(target, prop) {
      const member = Reflect.get(target, prop, target);
      if (typeof member !== "function") return member;
      return (...args: unknown[]) => {
        const result = member.apply(target, args);
        if (!(result instanceof Promise)) return result;
        return result.catch((e: unknown) => {
          const message = e instanceof Error ? e.message : String(e);
          if (!BACKGROUND_READS.test(message)) refused.push(message);
          throw e;
        });
      };
    },
  });
  const walker = { engine, log, refused, views };
  walkers.push(walker);
  render(
    <div style={{ height: "800px", display: "flex" }}>
      <BidCadWorkbench locale="en" theme="dark" engine={() => engine} />
    </div>,
  );
  await waitFor(() => expect(host().dataset.engine).toBe("ready"), { timeout: 30_000 });
  await waitFor(() => expect(screen.getByRole("tab", { name: /Drawing/ })).toBeTruthy());
  await waitFor(() => expect(screen.getByRole("menuitem", { name: "Format" })).toBeTruthy());
  return walker;
}

async function registry(engine: EngineApi): Promise<CommandInfo[]> {
  return (await engine.commands()).value as CommandInfo[];
}

/** A few objects, so commands that work on drawings have something to show. Nothing is selected. */
async function drawFixture(engine: EngineApi): Promise<void> {
  await engine.execute("line", {
    points: [
      [0, 0],
      [10, 0],
    ],
  });
  await engine.execute("circle", { center: [5, 5], radius: 3 });
  await engine.execute("pline", {
    points: [
      [0, 5],
      [10, 5],
      [10, 10],
    ],
  });
  await engine.cancel();
}

/** A drawing is always open: some commands close it and the menus then shrink. */
async function ensureDrawing(engine: EngineApi): Promise<void> {
  if (screen.queryAllByRole("tab", { name: /Drawing/ }).length > 0) return;
  await engine.newDrawing(true);
  await waitFor(() => expect(screen.getAllByRole("tab", { name: /Drawing/ }).length).toBeGreaterThan(0));
  await drawFixture(engine);
}

async function closeDialogs(): Promise<void> {
  for (let i = 0; i < 4 && screen.queryByRole("dialog") !== null; i++) {
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull(), { timeout: 3_000 }).catch(
      () => undefined,
    );
  }
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull(), { timeout: 10_000 });
}

/** Opens the menu and its submenus down to the leaf and returns the leaf's element. */
async function reach(menu: MenuName, leaf: Leaf): Promise<HTMLElement> {
  await userEvent.click(screen.getByRole("menuitem", { name: menu }));
  for (const sub of leaf.trail) {
    // The submenu just opened is the last one in the page (a menu can hold the same name twice, as
    // Modify > Object and Modify > More > Object do).
    const triggers = await screen.findAllByRole("menuitem", { name: new RegExp(`^${escapeRe(sub)}$`) });
    const trigger = triggers.at(-1);
    if (trigger === undefined) throw new Error(`no submenu ${sub}`);
    await userEvent.click(trigger);
  }
  const id = leaf.item.run.type === "command" ? leaf.item.run.id : leaf.item.id;
  const found = [
    ...document.querySelectorAll<HTMLElement>(`[role="menuitem"][data-command="${CSS.escape(id)}"]`),
  ];
  const el = found.at(-1);
  if (el === undefined) throw new Error(`no menu item for ${id} under ${[menu, ...leaf.trail].join(" > ")}`);
  return el;
}

function escapeRe(s: string): string {
  return s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

interface Outcome {
  readonly id: string;
  readonly path: string;
  readonly result: "dialog" | "echo" | "view" | "silent" | "raw" | "disabled";
  readonly detail: string;
}

/** Clicks one leaf and reports what a person would see. */
async function clickLeaf(w: Walker, menu: MenuName, leaf: Leaf): Promise<Outcome> {
  const { engine, log, refused, views } = w;
  const id = leaf.item.run.type === "command" ? leaf.item.run.id : leaf.item.id;
  const path = [menu, ...leaf.trail, leaf.item.label].join(" > ");
  await ensureDrawing(engine);
  await engine.cancel();
  const el = await reach(menu, leaf);
  if (el.getAttribute("aria-disabled") === "true" || el.hasAttribute("data-disabled")) {
    await userEvent.keyboard("{Escape}");
    await userEvent.keyboard("{Escape}");
    return { id, path, result: "disabled", detail: leaf.item.reason ?? "" };
  }
  // Everything the engine said so far belongs to earlier clicks.
  await engine.hello();
  const logFrom = log.length;
  const refusedFrom = refused.length;
  const viewsFrom = views.length;
  await userEvent.click(el);
  let dialog = false;
  try {
    await waitFor(
      () => {
        dialog = screen.queryByRole("dialog") !== null;
        if (!dialog && log.length === logFrom && refused.length === refusedFrom && views.length === viewsFrom)
          throw new Error("nothing yet");
      },
      // The first dialog of a kind is loaded when it is asked for: a busy computer needs its time.
      { timeout: 15_000 },
    );
  } catch {
    // Nothing a person can see within the time: reported as silent.
  }
  // The engine answers requests in order: once it has answered this one, its lines are in.
  await engine.hello();
  const said = [...log.slice(logFrom), ...refused.slice(refusedFrom)];
  const detail = [...said, ...views.slice(viewsFrom)].join(" | ");
  let result: Outcome["result"] = "silent";
  if (said.some((line) => RAW.test(line))) result = "raw";
  else if (dialog) result = "dialog";
  else if (said.length > 0) result = "echo";
  else if (views.length > viewsFrom) result = "view";
  await closeDialogs();
  await engine.cancel();
  await userEvent.keyboard("{Escape}");
  return { id, path, result, detail };
}

/** Commands that end the drawing the walk stands on; the registry walk starts and cancels them. */
const ENDS_THE_DRAWING = ["close", "closeall", "quit", "exit"];

describe("every menu item the registry generates answers", () => {
  it("places every command with a menu path and every curated id in the registry", async () => {
    const { engine } = await startWorkbench();
    const commands = await registry(engine);
    const ids = new Set(commands.map((c) => c.id));
    const menus = buildMenus(commands, { ready: true, hasDoc: true, docs: [], activeDoc: null });
    const reachable = reachableIds(menus);
    const unreachable = commands.filter((c) => c.menu.length > 0 && !reachable.has(c.id)).map((c) => c.id);
    expect(unreachable, "commands with a menu path that no menu shows").toEqual([]);
    const curated = new Set<string>();
    const collect = (nodes: readonly unknown[]): void => {
      for (const n of nodes) {
        if (typeof n === "string" && n !== "-") curated.add(n);
        else if (typeof n === "object" && n !== null && "items" in n)
          collect((n as { items: unknown[] }).items);
      }
    };
    for (const name of MENU_NAMES) collect(MENU_LAYOUT[name]);
    for (const set of TOOL_SETS) for (const t of set.tools) curated.add(t.id);
    for (const q of QUICK_ACCESS) if (q !== "-" && "id" in q) curated.add(q.id);
    const missing = [...curated].filter((id) => !ids.has(id));
    expect(
      missing,
      "ids of menus, tool sets and the quick-access bar that the registry does not have",
    ).toEqual([]);
  });

  for (const menu of MENU_NAMES) {
    it(`${menu}: every item opens a dialog, starts a prompt, echoes a message or changes the view`, async () => {
      const walker = await startWorkbench();
      await drawFixture(walker.engine);
      const commands = await registry(walker.engine);
      const model = buildMenus(commands, { ready: true, hasDoc: true, docs: [], activeDoc: 0 });
      const entries = model.find((m) => m.name === menu)?.entries ?? [];
      // Items that are the workbench's own actions (pickers, new drawings, window list, recent
      // files) have their own tests; this walk is about the engine's commands and the dialogs.
      const leaves = leavesOf(entries, []).filter(
        (l) =>
          ["command", "dialog", "guide"].includes(l.item.run.type) &&
          !(l.item.run.type === "command" && ENDS_THE_DRAWING.includes(l.item.run.id)),
      );
      const outcomes: Outcome[] = [];
      for (const leaf of leaves) outcomes.push(await clickLeaf(walker, menu, leaf));

      const table = outcomes
        .map((o) => `${o.result.padEnd(8)} ${o.path} [${o.id}] ${o.detail.slice(0, 120)}`)
        .join("\n");
      const bad = outcomes.filter(
        (o) => (o.result === "silent" || o.result === "raw") && KNOWN_GAPS[o.id] === undefined,
      );
      const stale = outcomes.filter(
        (o) =>
          (o.result === "dialog" || o.result === "echo" || o.result === "view") &&
          KNOWN_GAPS[o.id] !== undefined,
      );
      const noReason = outcomes.filter((o) => o.result === "disabled" && o.detail.trim() === "");
      expect(
        bad.map((o) => `${o.path} [${o.id}]: ${o.result} ${o.detail}`),
        `items that did nothing or showed a raw error\n${table}`,
      ).toEqual([]);
      expect(
        stale.map((o) => o.id),
        "known gaps that now answer (remove them from KNOWN_GAPS)",
      ).toEqual([]);
      expect(
        noReason.map((o) => o.path),
        "disabled items give no reason",
      ).toEqual([]);
      expect(leaves.length, `${menu} has items to walk`).toBeGreaterThan(0);
    }, 900_000);
  }
});

describe("the walk's own helpers", () => {
  it("flattens a menu into leaves with their submenu trail", () => {
    const leaf = (key: string): MenuItemModel => ({
      kind: "item",
      key,
      id: key,
      label: key,
      verbatim: false,
      icon: undefined,
      shortcut: undefined,
      enabled: true,
      reason: null,
      current: false,
      run: { type: "command", id: key, interactive: true },
    });
    const entries: MenuEntryModel[] = [
      leaf("a"),
      { kind: "separator", key: "s" },
      {
        kind: "submenu",
        key: "m",
        label: "Sub",
        entries: [leaf("b"), { kind: "submenu", key: "n", label: "Deep", entries: [leaf("c")] }],
      },
    ];
    expect(leavesOf(entries, []).map((l) => `${l.trail.join("/")}:${l.item.id}`)).toEqual([
      ":a",
      "Sub:b",
      "Sub/Deep:c",
    ]);
  });

  it("tells raw engine errors from plain sentences", () => {
    expect(RAW.test("invalid parameters for `pdfbook`: no closed polylines")).toBe(true);
    expect(RAW.test("Command: LINE")).toBe(false);
    expect(RAW.test("Specify first point:")).toBe(false);
  });
});
