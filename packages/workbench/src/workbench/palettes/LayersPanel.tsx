// biome-ignore-all lint/a11y/useSemanticElements: a virtualized grid cannot be a <table>: its rows are positioned absolutely, so the ARIA grid roles carry the semantics.
// biome-ignore-all lint/a11y/useFocusableInteractive: the grid is the one tab stop (aria-activedescendant); rows, cells and headers are reached with the arrow keys.
import { type ColorInfo, EngineCrashed, type JsonValue } from "@bidcad/engine-client";
import { cx, Icon, IconButton, Tooltip } from "@bidcad/ui-kit";
import { useVirtualizer } from "@tanstack/react-virtual";
import { type KeyboardEvent, useEffect, useId, useRef, useState } from "react";
import { activeDocument, useEngineSession, useEngineState } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { colorParam } from "../dialogs/pickers/colors.ts";
import { PanelFrame } from "../shell/PanelFrame.tsx";
import { layerCollator, nextLayerName } from "./format.ts";
import {
  columnsFor,
  FULL_WIDTH,
  GRID_COLUMNS,
  LayerRow,
  type LayerToggleField,
  ROW_HEIGHT,
  type TypedAhead,
} from "./layers/LayerRow.tsx";

/**
 * The layers palette: the active drawing's layer table (refreshed whenever the engine says it changed),
 * virtualized. Every action is an engine command: toggles and rename are `layer.set`, double click and
 * Enter are `layer.current`, new and delete are `layer.new` and `layer.delete`; the engine's refusals
 * show under the toolbar. Keys: arrows move, Enter makes current, F2 renames, Delete deletes.
 */
export function LayersPanel({ className }: { className?: string }) {
  "use no memo"; // `useVirtualizer` returns a stable object that changes inside: memoized rows would not scroll.
  const { t, tp } = useI18n();
  const session = useEngineSession();
  const layers = useEngineState((s) => s.layers);
  const hasDoc = useEngineState((s) => activeDocument(s) !== null);
  const [selectedName, setSelectedName] = useState<string | null>(null);
  const [editing, setEditing] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [colorFor, setColorFor] = useState<string | null>(null);
  const [reveal, setReveal] = useState<string | null>(null);
  const [columns, setColumns] = useState(columnsFor(FULL_WIDTH));
  const scrollRef = useRef<HTMLDivElement>(null);
  const gridRef = useRef<HTMLDivElement>(null);
  /** Text typed between pressing New layer and the engine's answer: it becomes the start of the name. */
  const typedAhead = useRef<string | null>(null);
  /** How the person ended the name before the engine answered: Enter keeps it, Escape leaves the default. */
  const endedEarly = useRef<"enter" | "escape" | null>(null);
  const gridId = useId();

  const sorted = [...layers].sort((a, b) => layerCollator.compare(a.name, b.name));
  const selectedIndex = sorted.findIndex((l) => l.name === selectedName);
  const selected = selectedIndex >= 0 ? sorted[selectedIndex] : undefined;
  const virtualizer = useVirtualizer({
    count: sorted.length,
    getScrollElement: () => scrollRef.current,
    estimateSize: () => ROW_HEIGHT,
    overscan: 8,
    scrollPaddingStart: ROW_HEIGHT,
  });

  // A layer that was just made scrolls into view once the refreshed table has it.
  // biome-ignore lint/correctness/useExhaustiveDependencies: `virtualizer` is stable; the table is the trigger.
  useEffect(() => {
    if (reveal === null) return;
    const index = sorted.findIndex((l) => l.name === reveal);
    if (index < 0) return;
    virtualizer.scrollToIndex(index);
    setReveal(null);
  }, [reveal, layers]);

  // Linetype and lineweight need room to be read whole: a narrow palette leaves them out, lineweight first
  // (observed, not measured per frame).
  // biome-ignore lint/correctness/useExhaustiveDependencies: the scroller exists only while a drawing is open.
  useEffect(() => {
    const scroller = scrollRef.current;
    if (scroller === null) return;
    const observer = new ResizeObserver((entries) => {
      const width = entries[entries.length - 1]?.contentBoxSize[0]?.inlineSize ?? FULL_WIDTH;
      setColumns(columnsFor(width));
    });
    observer.observe(scroller);
    return () => observer.disconnect();
  }, [hasDoc]);

  const run = async (id: string, params: JsonValue): Promise<boolean> => {
    try {
      await session.runCommand(id, params);
      setError(null);
      return true;
    } catch (e) {
      if (!(e instanceof EngineCrashed)) setError(e instanceof Error ? e.message : String(e));
      return false;
    }
  };

  const makeCurrent = (name: string) => void run("layer.current", { name });
  const toggle = (name: string, field: LayerToggleField, value: boolean) =>
    void run("layer.set", { name, [field]: value });
  /** A colour chosen in a row's picker: one `layer.set`, one undo step. */
  const setColor = (name: string, color: ColorInfo) =>
    void run("layer.set", { name, color: colorParam(color) });
  const changeColorOpen = (name: string, open: boolean) => setColorFor(open ? name : null);
  const rename = async (name: string, newName: string) => {
    setEditing(null);
    if (await run("layer.set", { name, newName })) {
      setSelectedName(newName);
      setReveal(newName);
    }
  };
  const create = async () => {
    const name = nextLayerName(layers.map((l) => l.name));
    // The name field exists only once the engine has made the layer. Until then the grid holds the focus
    // and keeps what is typed (it must not reach the command line), then hands it to the field (QA1-028).
    typedAhead.current = "";
    endedEarly.current = null;
    gridRef.current?.focus({ preventScroll: true });
    const made = await run("layer.new", { name });
    const ended = endedEarly.current;
    endedEarly.current = null;
    if (!made) {
      typedAhead.current = null;
      return;
    }
    setSelectedName(name);
    setReveal(name);
    if (ended === "escape") {
      typedAhead.current = null;
      return;
    }
    if (ended === "enter") {
      // The name was typed and confirmed before the layer existed: name it at once, no field needed.
      const early = takeTypedAhead().text.trim();
      if (early !== "" && early !== name) await rename(name, early);
      return;
    }
    // The grid keeps what is typed until the name field is on screen and takes it (see `NameField`): there is
    // no moment in between when a key can reach the command line.
    setEditing(name);
  };
  const takeTypedAhead = (): TypedAhead => {
    const taken = { text: typedAhead.current ?? "", ended: endedEarly.current };
    typedAhead.current = null;
    endedEarly.current = null;
    return taken;
  };
  const remove = async (name: string) => {
    const neighbour = sorted[selectedIndex + 1] ?? sorted[selectedIndex - 1];
    if (await run("layer.delete", { name })) setSelectedName(neighbour?.name ?? null);
  };
  const move = (index: number) => {
    const next = sorted[Math.min(sorted.length - 1, Math.max(0, index))];
    if (next === undefined) return;
    setSelectedName(next.name);
    virtualizer.scrollToIndex(Math.min(sorted.length - 1, Math.max(0, index)));
  };

  const handleKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    // Keys typed in the rename field, or on a control inside the grid, are theirs.
    if (event.target !== event.currentTarget || event.ctrlKey || event.metaKey || event.altKey) return;
    if (typedAhead.current !== null) {
      // New layer is waiting for the engine: keep the typing for the name.
      if (event.key.length === 1) {
        event.preventDefault();
        typedAhead.current += event.key;
        return;
      }
      if (event.key === "Backspace") {
        event.preventDefault();
        typedAhead.current = typedAhead.current.slice(0, -1);
        return;
      }
      if (event.key === "Enter" || event.key === "Escape") {
        event.preventDefault();
        endedEarly.current = event.key === "Enter" ? "enter" : "escape";
        return;
      }
    }
    let action: (() => void) | undefined;
    switch (event.key) {
      case "ArrowDown":
        action = () => move(selectedIndex < 0 ? 0 : selectedIndex + 1);
        break;
      case "ArrowUp":
        action = () => move(selectedIndex < 0 ? sorted.length - 1 : selectedIndex - 1);
        break;
      case "Home":
        action = () => move(0);
        break;
      case "End":
        action = () => move(sorted.length - 1);
        break;
      case "Enter":
        action = () => selected && makeCurrent(selected.name);
        break;
      case "F2":
        action = () => selected && setEditing(selected.name);
        break;
      case " ":
        action = () => selected && setColorFor(selected.name);
        break;
      case "Delete":
        action = () => selected && void remove(selected.name);
        break;
    }
    if (action === undefined) return;
    // The workbench's own key handling (typing goes to the command line, F2 shows the history) stands down.
    event.preventDefault();
    action();
  };

  const rowId = (index: number) => `${gridId}-row-${index}`;
  const items = virtualizer.getVirtualItems();

  return (
    <PanelFrame title={t("Layers")} flush {...(className === undefined ? {} : { className })}>
      {!hasDoc ? (
        <p className="p-3 text-text-dim">{t("Layers appear here once a drawing is open.")}</p>
      ) : (
        <>
          <div
            role="toolbar"
            aria-label={t("Layer actions")}
            className="flex items-center gap-1 border-b border-panel-border px-2 py-1"
          >
            <IconButton icon="plus" label={t("New layer")} onClick={() => void create()} />
            <IconButton
              icon="erase"
              label={t("Delete layer")}
              disabled={selected === undefined}
              onClick={() => selected && void remove(selected.name)}
            />
            <IconButton
              icon="make-current"
              label={t("Make current")}
              disabled={selected === undefined || selected.current}
              onClick={() => selected && makeCurrent(selected.name)}
            />
            <IconButton
              icon="text"
              label={t("Rename layer")}
              disabled={selected === undefined}
              onClick={() => selected && setEditing(selected.name)}
            />
            <span className="ms-auto pe-1 text-xs text-text-dim">
              {tp("{n} layer|{n} layers", sorted.length)}
            </span>
          </div>
          {error === null ? null : (
            <p role="alert" className="border-b border-panel-border px-3 py-1 text-xs text-danger">
              {error}
            </p>
          )}
          <div ref={scrollRef} className="min-h-0 flex-1 overflow-auto">
            <div
              ref={gridRef}
              role="grid"
              aria-label={t("Layers")}
              aria-rowcount={sorted.length + 1}
              aria-activedescendant={selectedIndex >= 0 ? rowId(selectedIndex) : undefined}
              tabIndex={0}
              onKeyDown={handleKeyDown}
              onFocus={(event) => {
                // A closing colour picker hands focus back to its swatch, which is outside the tab order and
                // not where the arrow keys are handled: the grid takes it, so the keyboard carries on
                // from the selected row. (Opening a picker moves focus into it right after.)
                const target = event.target;
                if (
                  colorFor === null &&
                  target instanceof HTMLElement &&
                  target !== event.currentTarget &&
                  target.matches(".bc-swatch-button")
                ) {
                  event.currentTarget.focus({ preventScroll: true });
                }
              }}
              onBlur={(event) => {
                // Focus left the grid for good (not into the name field it hands the typing to).
                if (!event.currentTarget.contains(event.relatedTarget)) typedAhead.current = null;
              }}
              className="outline-none focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-focus-ring"
            >
              <div
                role="row"
                aria-rowindex={1}
                className={cx(
                  "sticky top-0 z-(--bc-z-dock) grid items-center border-b border-panel-border bg-chrome-alt text-xs text-text-dim",
                  GRID_COLUMNS[columns],
                )}
                style={{ height: ROW_HEIGHT }}
              >
                <div role="columnheader" aria-label={t("Current")} />
                <div role="columnheader" className="px-1">
                  {t("Name")}
                </div>
                <HeaderIcon icon="layer-on" label={t("On")} />
                <HeaderIcon icon="freeze" label={t("Freeze")} />
                <HeaderIcon icon="lock" label={t("Lock")} />
                <Tooltip content={t("Color")}>
                  <div role="columnheader" aria-label={t("Color")} className="flex justify-center">
                    {/* A column of 22 px has no room for the word: a small colour wheel stands for it. */}
                    <span
                      aria-hidden="true"
                      className="size-3 rounded-full bg-[conic-gradient(#e5484d,#f5d90a,#30a46c,#00a2c7,#3e63dd,#ab4aba,#e5484d)]"
                    />
                  </div>
                </Tooltip>
                {columns === "compact" ? null : (
                  <div role="columnheader" className="px-1">
                    {t("Linetype")}
                  </div>
                )}
                {columns === "full" ? (
                  <div role="columnheader" className="px-1">
                    {t("Lineweight")}
                  </div>
                ) : null}
                <HeaderIcon icon="print" label={t("Plot")} />
              </div>
              <div role="rowgroup" className="relative" style={{ height: virtualizer.getTotalSize() }}>
                {items.map((item) => {
                  const layer = sorted[item.index];
                  if (layer === undefined) return null;
                  return (
                    <LayerRow
                      key={layer.name}
                      layer={layer}
                      index={item.index}
                      top={item.start}
                      rowId={rowId(item.index)}
                      selected={layer.name === selectedName}
                      editing={layer.name === editing}
                      colorOpen={layer.name === colorFor}
                      columns={columns}
                      takeTypedAhead={takeTypedAhead}
                      onSelect={setSelectedName}
                      onMakeCurrent={makeCurrent}
                      onToggle={toggle}
                      onColor={setColor}
                      onColorOpenChange={changeColorOpen}
                      onRename={(name, next) => void rename(name, next)}
                      onCancelRename={() => setEditing(null)}
                    />
                  );
                })}
              </div>
            </div>
          </div>
        </>
      )}
    </PanelFrame>
  );
}

function HeaderIcon({ icon, label }: { icon: "layer-on" | "freeze" | "lock" | "print"; label: string }) {
  return (
    <Tooltip content={label}>
      <div role="columnheader" aria-label={label} className="flex justify-center">
        <Icon name={icon} size={14} />
      </div>
    </Tooltip>
  );
}
