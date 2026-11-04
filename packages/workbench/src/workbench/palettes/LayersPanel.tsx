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
  COLUMNS,
  COLUMNS_COMPACT,
  FULL_WIDTH,
  LayerRow,
  type LayerToggleField,
  ROW_HEIGHT,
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
  const [compact, setCompact] = useState(false);
  const scrollRef = useRef<HTMLDivElement>(null);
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

  // Linetype and lineweight need room: a narrow palette leaves them out (observed, not measured per frame).
  // biome-ignore lint/correctness/useExhaustiveDependencies: the scroller exists only while a drawing is open.
  useEffect(() => {
    const scroller = scrollRef.current;
    if (scroller === null) return;
    const observer = new ResizeObserver((entries) => {
      const width = entries[entries.length - 1]?.contentBoxSize[0]?.inlineSize ?? FULL_WIDTH;
      setCompact(width < FULL_WIDTH);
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
    if (await run("layer.new", { name })) {
      setSelectedName(name);
      setEditing(name);
      setReveal(name);
    }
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
              role="grid"
              aria-label={t("Layers")}
              aria-rowcount={sorted.length + 1}
              aria-activedescendant={selectedIndex >= 0 ? rowId(selectedIndex) : undefined}
              tabIndex={0}
              onKeyDown={handleKeyDown}
              className="outline-none focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-focus-ring"
            >
              <div
                role="row"
                aria-rowindex={1}
                className={cx(
                  "sticky top-0 z-(--bc-z-dock) grid items-center border-b border-panel-border bg-chrome-alt text-xs text-text-dim",
                  compact ? COLUMNS_COMPACT : COLUMNS,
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
                <div role="columnheader" className="text-center">
                  {t("Color")}
                </div>
                {compact ? null : (
                  <>
                    <div role="columnheader" className="px-1">
                      {t("Linetype")}
                    </div>
                    <div role="columnheader" className="px-1">
                      {t("Lineweight")}
                    </div>
                  </>
                )}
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
                      compact={compact}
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
