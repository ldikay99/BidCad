// biome-ignore-all lint/a11y/useSemanticElements: a virtualized grid cannot be a <table>: its rows are positioned absolutely, so the ARIA grid roles carry the semantics.
// biome-ignore-all lint/a11y/useFocusableInteractive: the grid is the one tab stop (aria-activedescendant); rows, cells and headers are reached with the arrow keys.
// biome-ignore-all lint/a11y/noStaticElementInteractions: the role is `grid` or `treegrid` (with groups), both interactive.
// biome-ignore-all lint/a11y/useAriaPropsSupportedByRole: the same: both roles take a label and an active descendant.
import type { ColorInfo, LayerInfo } from "@bidcad/engine-client";
import { Button, cx, Icon, IconButton, Input, Tooltip, useBreakpoint } from "@bidcad/ui-kit";
import { useVirtualizer } from "@tanstack/react-virtual";
import {
  type KeyboardEvent,
  type MouseEvent,
  type PointerEvent,
  useEffect,
  useId,
  useMemo,
  useRef,
  useState,
} from "react";
import { activeDocument, useEngineState } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { editTargets } from "../dialogs/layers/model.ts";
import { colorParam } from "../dialogs/pickers/colors.ts";
import { PanelFrame } from "../shell/PanelFrame.tsx";
import { layerCollator, nextLayerName } from "./format.ts";
import { columnsFor, FULL_WIDTH, GRID_COLUMNS, ROW_HEIGHT, TOUCH_ROW_HEIGHT } from "./layers/columns.ts";
import { GroupRow } from "./layers/GroupRow.tsx";
import { groupLayers } from "./layers/groups.ts";
import { LayerRow, type TypedAhead } from "./layers/LayerRow.tsx";
import { PickMenu } from "./layers/PickMenu.tsx";
import { buildRows, layersInRange, type PanelRow } from "./layers/rows.ts";
import {
  fieldPlan,
  invertPlan,
  isolatePlan,
  LAYER_FIELDS,
  type LayerField,
  stateOf,
  visibilityPlan,
  visible,
} from "./layers/switches.ts";
import { useGestures } from "./layers/useGestures.ts";
import { useGroupLabel } from "./layers/useGroupLabel.ts";
import { useLayerActions } from "./layers/useLayerActions.ts";
import { ViewsMenu } from "./layers/ViewsMenu.tsx";
import { useLayersView } from "./layers/viewState.ts";

/** Groups start open in a drawing this small; in a bigger one the list starts as the list of groups. */
const OPEN_UP_TO = 30;

const NOTHING: ReadonlySet<string> = new Set();

/**
 * The layers palette: the active drawing's layer table (refreshed whenever the engine says it changed),
 * in groups read from the layer names or as a plain list, searchable and virtualized. Every action is an
 * engine command: a single switch and rename are `layer.set`; many layers at once are one `layer.apply`
 * (one undo step); double click and Enter are `layer.current`; saved views are the layer state commands.
 *
 * Keys: arrows move (Shift selects a range), Left and Right close and open a group or walk a row's
 * switches, Enter and Space press the switch or act on the row, Ctrl+Space and Ctrl+A select.
 */
export function LayersPanel({ className, onPick }: { className?: string; onPick?: () => void }) {
  "use no memo"; // `useVirtualizer` returns a stable object that changes inside: memoized rows would not scroll.
  const { t, tp } = useI18n();
  const layers = useEngineState((s) => s.layers);
  const current = useEngineState((s) => s.currentLayer);
  const hasDoc = useEngineState((s) => activeDocument(s) !== null);
  const coarse = useBreakpoint().coarse;
  const view = useLayersView();
  const labelOf = useGroupLabel();
  const actions = useLayerActions();
  const [query, setQuery] = useState("");
  const [selected, setSelected] = useState<ReadonlySet<string>>(NOTHING);
  /** A long press started selecting by tapping. */
  const [tapSelects, setTapSelects] = useState(false);
  const [activeId, setActiveId] = useState<string | null>(null);
  const [activeField, setActiveField] = useState<LayerField | null>(null);
  const [editing, setEditing] = useState<string | null>(null);
  const [colorFor, setColorFor] = useState<string | null>(null);
  const [reveal, setReveal] = useState<string | null>(null);
  const [width, setWidth] = useState(FULL_WIDTH);
  const scrollRef = useRef<HTMLDivElement>(null);
  const gridRef = useRef<HTMLDivElement>(null);
  const rowsRef = useRef<HTMLDivElement>(null);
  const anchorId = useRef<string | null>(null);
  /** The kind of pointer that touched a row last: a long touch must not open the shortcut menu. */
  const touched = useRef(false);
  /** Text typed between pressing New layer and the engine's answer: it becomes the start of the name. */
  const typedAhead = useRef<string | null>(null);
  /** How the person ended the name before the engine answered: Enter keeps it, Escape leaves the default. */
  const endedEarly = useRef<"enter" | "escape" | null>(null);
  const gridId = useId();

  const rowHeight = coarse ? TOUCH_ROW_HEIGHT : ROW_HEIGHT;
  const columns = columnsFor(width, coarse);
  const gestures = useGestures(rowsRef, scrollRef, rowHeight);

  const sorted = useMemo(() => [...layers].sort((a, b) => layerCollator.compare(a.name, b.name)), [layers]);
  const groups = useMemo(() => groupLayers(sorted), [sorted]);
  const openByDefault = sorted.length <= OPEN_UP_TO;
  // biome-ignore lint/correctness/useExhaustiveDependencies: `labelOf` follows the language (`t`), and the open groups are the dependency of `isOpen`.
  const { rows, found, tree } = useMemo(
    () =>
      buildRows({
        layers: sorted,
        groups,
        grouped: view.mode === "grouped",
        query,
        labelOf,
        isOpen: (key) => view.open[key] ?? openByDefault,
      }),
    [sorted, groups, view.mode, view.open, query, openByDefault, t],
  );

  const activeIndex = activeId === null ? -1 : rows.findIndex((row) => row.id === activeId);
  const activeRow = rows[activeIndex];
  const picked = selected.size === 0 ? [] : sorted.filter((layer) => selected.has(layer.name));
  const single = picked.length === 1 ? picked[0] : undefined;
  const searching = query.trim() !== "";
  /** What "Show", "Hide" and "Only these" work on: the selection, else what was found, else the group. */
  const targets: readonly LayerInfo[] =
    picked.length > 0 ? picked : searching ? found : activeRow?.kind === "group" ? activeRow.members : [];

  const virtualizer = useVirtualizer({
    count: rows.length,
    getScrollElement: () => scrollRef.current,
    estimateSize: () => rowHeight,
    overscan: 8,
    scrollPaddingStart: rowHeight,
  });
  // biome-ignore lint/correctness/useExhaustiveDependencies: `virtualizer` is stable; the row height is the trigger.
  useEffect(() => virtualizer.measure(), [rowHeight]);

  // A layer that was just made or renamed scrolls into view once the refreshed table has it, opening its
  // group if need be.
  // biome-ignore lint/correctness/useExhaustiveDependencies: `virtualizer` is stable; the rows are the trigger.
  useEffect(() => {
    if (reveal === null) return;
    const index = rows.findIndex((row) => row.id === `l:${reveal}`);
    if (index >= 0) {
      virtualizer.scrollToIndex(index);
      setReveal(null);
      return;
    }
    const group = groups.find((entry) => entry.members.some((layer) => layer.name === reveal));
    if (group !== undefined && !(view.open[group.key] ?? openByDefault)) view.setOpen(group.key, true);
  }, [reveal, rows]);

  // Linetype and lineweight need room to be read whole: a narrow palette leaves them out, lineweight first
  // (observed, not measured per frame).
  // biome-ignore lint/correctness/useExhaustiveDependencies: the scroller exists only while a drawing is open.
  useEffect(() => {
    const scroller = scrollRef.current;
    if (scroller === null) return;
    const observer = new ResizeObserver((entries) => {
      setWidth(entries[entries.length - 1]?.contentBoxSize[0]?.inlineSize ?? FULL_WIDTH);
    });
    observer.observe(scroller);
    return () => observer.disconnect();
  }, [hasDoc]);

  // -- what the person can do, all of it engine commands ---------------------------------------------

  const makeCurrent = (name: string) => void actions.run("layer.current", { name });
  /** A switch of one layer row; on a selected row it changes every selected layer. */
  const toggleLayer = (name: string, field: LayerField, value: boolean) => {
    const names = editTargets(selected, name);
    if (names.size === 1) void actions.run("layer.set", { name, [field]: value });
    else {
      const many = sorted.filter((layer) => names.has(layer.name));
      void actions.applySet(fieldPlan(many, field, value, current), current);
    }
  };
  const toggleMany = (many: readonly LayerInfo[], field: LayerField, value: boolean) =>
    actions.applySet(fieldPlan(many, field, value, current), current);
  const setVisible = (many: readonly LayerInfo[], show: boolean) => {
    const set = visibilityPlan(many, () => show);
    if (set.length > 0) void actions.apply({ set });
  };
  const only = (many: readonly LayerInfo[]) =>
    void actions.apply(isolatePlan(sorted, new Set(many.map((layer) => layer.name)), current));
  const showAll = () => setVisible(sorted, true);
  const invert = () => {
    const set = invertPlan(sorted);
    if (set.length > 0) void actions.apply({ set });
  };
  /** A colour chosen in a row's picker: one `layer.set`, one undo step. */
  const setColor = (name: string, color: ColorInfo) =>
    void actions.run("layer.set", { name, color: colorParam(color) });
  const changeColorOpen = (name: string, open: boolean) => setColorFor(open ? name : null);
  const rename = async (name: string, newName: string) => {
    setEditing(null);
    if (await actions.run("layer.set", { name, newName })) {
      choose([newName]);
      setActiveId(`l:${newName}`);
      setReveal(newName);
    }
  };
  const create = async () => {
    const name = nextLayerName(layers.map((l) => l.name));
    // The name field exists only once the engine has made the layer. Until then the grid holds the focus
    // and keeps what is typed (it must not reach the command line), then hands it to the field (QA1-028).
    typedAhead.current = "";
    endedEarly.current = null;
    setQuery("");
    gridRef.current?.focus({ preventScroll: true });
    const made = await actions.run("layer.new", { name });
    const ended = endedEarly.current;
    endedEarly.current = null;
    if (!made) {
      typedAhead.current = null;
      return;
    }
    choose([name]);
    setActiveId(`l:${name}`);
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
    const names = rows.flatMap((row) => (row.kind === "layer" ? [row.layer.name] : []));
    const at = names.indexOf(name);
    const neighbour = names[at + 1] ?? names[at - 1];
    if (await actions.run("layer.delete", { name })) {
      choose(neighbour === undefined ? [] : [neighbour]);
      setActiveId(neighbour === undefined ? null : `l:${neighbour}`);
    }
  };

  // -- selection ---------------------------------------------------------------------------------------

  function choose(names: readonly string[]) {
    setSelected(names.length === 0 ? NOTHING : new Set(names));
  }
  const clearSelection = () => {
    setSelected(NOTHING);
    setActiveId(null);
    setActiveField(null);
    setTapSelects(false);
    anchorId.current = null;
  };
  const namesOf = (row: PanelRow) =>
    row.kind === "layer" ? [row.layer.name] : row.members.map((layer) => layer.name);
  /** Adds the names to the selection, or takes them out when all of them are in it. */
  const flip = (names: readonly string[]) => {
    const next = new Set(selected);
    const all = names.every((name) => next.has(name));
    for (const name of names) {
      if (all) next.delete(name);
      else next.add(name);
    }
    setSelected(next);
    if (next.size === 0) setTapSelects(false);
  };
  const selectRange = (from: number, to: number) =>
    choose(layersInRange(rows, from, to, -1).map((layer) => layer.name));
  const setOpen = (row: PanelRow, open: boolean) => {
    // A search shows everything it found: there is nothing to open or close.
    if (row.kind === "group" && !searching) view.setOpen(row.group, open);
  };

  const rowClick = (event: MouseEvent, row: PanelRow, index: number) => {
    if (gestures.swallowed()) return;
    setActiveId(row.id);
    setActiveField(null);
    if (event.ctrlKey || event.metaKey || tapSelects) {
      anchorId.current = row.id;
      flip(namesOf(row));
      return;
    }
    const anchor = rows.findIndex((other) => other.id === anchorId.current);
    if (event.shiftKey && anchor >= 0) {
      selectRange(anchor, index);
      return;
    }
    anchorId.current = row.id;
    if (row.kind === "layer") choose([row.layer.name]);
    else {
      choose([]);
      setOpen(row, !row.open);
    }
  };
  const rowPress = (event: PointerEvent<HTMLDivElement>, row: PanelRow) => {
    touched.current = event.pointerType === "touch";
    gestures.startPress(event, () => {
      setActiveId(row.id);
      anchorId.current = row.id;
      if (tapSelects) flip(namesOf(row));
      else {
        setTapSelects(true);
        choose(namesOf(row));
      }
    });
  };
  const rowMenu = (event: MouseEvent) => {
    if (!touched.current) return;
    event.preventDefault();
    event.stopPropagation();
  };

  // -- keyboard ----------------------------------------------------------------------------------------

  const move = (to: number, extend: boolean) => {
    const index = Math.min(rows.length - 1, Math.max(0, to));
    const row = rows[index];
    if (row === undefined) return;
    setActiveId(row.id);
    virtualizer.scrollToIndex(index);
    const anchor = rows.findIndex((other) => other.id === anchorId.current);
    if (extend && anchor >= 0) {
      selectRange(anchor, index);
      return;
    }
    anchorId.current = row.id;
    choose(row.kind === "layer" ? [row.layer.name] : []);
  };

  const stateOfRow = (row: PanelRow, field: LayerField) =>
    row.kind === "layer" ? row.layer[field] : stateOf(row.members, (layer) => layer[field]);
  const press = (row: PanelRow, field: LayerField) => {
    const value = stateOfRow(row, field) !== true;
    if (row.kind === "layer") toggleLayer(row.layer.name, field, value);
    else void toggleMany(row.members, field, value);
  };

  const stepRight = (row: PanelRow) => {
    if (row.kind === "group" && !row.open && activeField === null) setOpen(row, true);
    else {
      const at = activeField === null ? -1 : LAYER_FIELDS.indexOf(activeField);
      setActiveField(LAYER_FIELDS[Math.min(LAYER_FIELDS.length - 1, at + 1)] ?? null);
    }
  };
  const stepLeft = (row: PanelRow) => {
    if (activeField !== null) {
      setActiveField(LAYER_FIELDS[LAYER_FIELDS.indexOf(activeField) - 1] ?? null);
    } else if (row.kind === "group" && row.open) {
      setOpen(row, false);
    } else if (row.kind === "layer" && row.group !== null) {
      move(
        rows.findIndex((other) => other.id === `g:${row.group}`),
        false,
      );
    }
  };

  const handleKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    // Keys typed in the rename field, or on a control inside the grid, are theirs.
    if (event.target !== event.currentTarget || event.altKey) return;
    if (typedAhead.current !== null && !event.ctrlKey && !event.metaKey) {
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
    const row = activeRow;
    let action: (() => void) | undefined;
    if (event.ctrlKey || event.metaKey) {
      if (event.key === " " && row !== undefined) action = () => flip(namesOf(row));
      else if (event.key.toLowerCase() === "a") action = () => choose(found.map((layer) => layer.name));
    } else {
      switch (event.key) {
        case "ArrowDown":
          action = () => move(activeIndex < 0 ? 0 : activeIndex + 1, event.shiftKey);
          break;
        case "ArrowUp":
          action = () => move(activeIndex < 0 ? rows.length - 1 : activeIndex - 1, event.shiftKey);
          break;
        case "Home":
          action = () => move(0, event.shiftKey);
          break;
        case "End":
          action = () => move(rows.length - 1, event.shiftKey);
          break;
        case "ArrowRight":
          action = () => row && stepRight(row);
          break;
        case "ArrowLeft":
          action = () => row && stepLeft(row);
          break;
        case "Enter":
        case " ":
          if (row === undefined) action = () => undefined;
          else if (activeField !== null) action = () => press(row, activeField);
          else if (row.kind === "group") action = () => setOpen(row, !row.open);
          else if (event.key === "Enter") action = () => makeCurrent(row.layer.name);
          else action = () => setColorFor(row.layer.name);
          break;
        case "F2":
          action = () => row?.kind === "layer" && setEditing(row.layer.name);
          break;
        case "Delete":
          action = () => {
            if (row?.kind === "layer" && picked.length <= 1) void remove(row.layer.name);
          };
          break;
        case "Escape":
          // Only a multi-selection is the list's to clear; Escape otherwise cancels the command.
          if (activeField !== null) action = () => setActiveField(null);
          else if (selected.size > 1 || tapSelects) action = clearSelection;
          break;
      }
    }
    if (action === undefined) return;
    // The workbench's own key handling (typing goes to the command line, F2 shows the history) stands down.
    event.preventDefault();
    action();
  };

  // -- rows ---------------------------------------------------------------------------------------------

  const rowId = (index: number) => `${gridId}-row-${index}`;
  const paint = gestures.paint;
  const painted =
    paint === null
      ? NOTHING
      : new Set(layersInRange(rows, paint.origin, paint.to, paint.origin).map((layer) => layer.name));
  /** A layer as it looks while a drag is painting over it. */
  const shown = (layer: LayerInfo): LayerInfo =>
    paint === null || !painted.has(layer.name) || (paint.field === "frozen" && paint.value && layer.current)
      ? layer
      : { ...layer, [paint.field]: paint.value };
  const paintStart = (
    event: PointerEvent<HTMLButtonElement>,
    index: number,
    field: LayerField,
    value: boolean,
  ) =>
    gestures.startPaint(event, index, rows.length, field, value, (drag) =>
      toggleMany(layersInRange(rows, drag.origin, drag.to, drag.origin), field, value),
    );

  const renderRow = (row: PanelRow, index: number, top: number) => {
    const active = index === activeIndex;
    const common = {
      rowId: rowId(index),
      index,
      top,
      height: rowHeight,
      columns,
      active,
      activeField: active ? activeField : null,
      onClick: (event: MouseEvent) => rowClick(event, row, index),
      onPointerDown: (event: PointerEvent<HTMLDivElement>) => rowPress(event, row),
      onContextMenu: rowMenu,
      onPaintStart: (event: PointerEvent<HTMLButtonElement>, field: LayerField, value: boolean) =>
        paintStart(event, index, field, value),
    };
    if (row.kind === "group") {
      const members = paint === null ? row.members : row.members.map(shown);
      return (
        <GroupRow
          key={row.id}
          {...common}
          groupKey={row.group}
          label={labelOf(row.group, row.prefix)}
          count={row.members.length}
          total={row.total}
          open={row.open}
          pos={row.pos}
          size={row.size}
          selected={selected.size === 0 ? active : row.members.every((layer) => selected.has(layer.name))}
          state={{
            on: stateOf(members, (layer) => layer.on),
            frozen: stateOf(members, (layer) => layer.frozen),
            locked: stateOf(members, (layer) => layer.locked),
            plot: stateOf(members, (layer) => layer.plot),
          }}
          onToggle={(field, value) => {
            if (!gestures.swallowed()) void toggleMany(row.members, field, value);
          }}
        />
      );
    }
    const { name } = row.layer;
    return (
      <LayerRow
        key={row.id}
        {...common}
        layer={shown(row.layer)}
        tree={tree ? { pos: row.pos, size: row.size } : null}
        selected={selected.has(name)}
        editing={name === editing}
        colorOpen={name === colorFor}
        takeTypedAhead={takeTypedAhead}
        onMakeCurrent={() => {
          if (!tapSelects) makeCurrent(name);
        }}
        onToggle={(field, value) => {
          if (!gestures.swallowed()) toggleLayer(name, field, value);
        }}
        onColor={setColor}
        onColorOpenChange={changeColorOpen}
        onRename={(from, next) => void rename(from, next)}
        onCancelRename={() => setEditing(null)}
      />
    );
  };

  const activeDescendant =
    activeIndex < 0
      ? undefined
      : activeField === null
        ? rowId(activeIndex)
        : `${rowId(activeIndex)}-${activeField}`;
  const items = virtualizer.getVirtualItems();
  const canShowAll = sorted.some((layer) => !visible(layer));
  const bar = "flex shrink-0 items-center gap-1 border-b border-panel-border px-2";
  const headerHeight = coarse ? TOUCH_ROW_HEIGHT : ROW_HEIGHT;
  const barButton = "h-5! px-2! text-xs! pointer-coarse:h-7!";
  const toolButton = "pointer-coarse:w-9!";

  return (
    <PanelFrame title={t("Layers")} flush {...(className === undefined ? {} : { className })}>
      {!hasDoc ? (
        <p className="p-3 text-text-dim">{t("Layers appear here once a drawing is open.")}</p>
      ) : (
        <>
          <div role="toolbar" aria-label={t("Layer actions")} className={cx(bar, "py-1")}>
            <IconButton
              icon="plus"
              label={t("New layer")}
              className={toolButton}
              onClick={() => void create()}
            />
            <IconButton
              icon="erase"
              label={t("Delete layer")}
              className={toolButton}
              disabled={single === undefined}
              onClick={() => single && void remove(single.name)}
            />
            <IconButton
              icon="make-current"
              label={t("Make current")}
              className={toolButton}
              disabled={single === undefined || single.current}
              onClick={() => single && makeCurrent(single.name)}
            />
            <IconButton
              icon="text"
              label={t("Rename layer")}
              className={toolButton}
              disabled={single === undefined}
              onClick={() => single && setEditing(single.name)}
            />
            <PickMenu onPick={onPick} className={toolButton} />
            <span className="ms-auto flex min-w-0 items-center">
              {/* A phone has no room for a third word: there Invert is listed with the views. */}
              {coarse ? null : (
                <Button variant="ghost" className="px-1.5! text-xs!" onClick={invert}>
                  {t("Invert")}
                </Button>
              )}
              <Button variant="ghost" className="px-1.5! text-xs!" disabled={!canShowAll} onClick={showAll}>
                {t("Show all")}
              </Button>
              <ViewsMenu
                layers={sorted}
                onApply={(set) => actions.apply(set.length === 0 ? {} : { set })}
                onCommand={actions.run}
                {...(coarse ? { onInvert: invert } : {})}
              />
            </span>
          </div>
          <div className={cx(bar, "py-1")}>
            <div className="relative min-w-0 flex-1">
              <span className="pointer-events-none absolute inset-y-0 start-2 flex items-center text-text-dim">
                <Icon name="search" size={14} />
              </span>
              <Input
                aria-label={t("Search layers")}
                placeholder={t("Search layers")}
                value={query}
                spellCheck={false}
                autoComplete="off"
                maxLength={255}
                onChange={(event) => {
                  setQuery(event.target.value);
                  setActiveId(null);
                  setActiveField(null);
                }}
                onKeyDown={(event) => {
                  if (event.key === "Escape" && query !== "") {
                    event.preventDefault();
                    event.stopPropagation();
                    setQuery("");
                  } else if (event.key === "ArrowDown" && rows.length > 0) {
                    event.preventDefault();
                    gridRef.current?.focus({ preventScroll: true });
                    move(0, false);
                  }
                }}
                className={cx("ps-7!", searching ? "pe-30!" : "pe-20!")}
              />
              {/* How many there are, or how many the search found, at the end of its own field. */}
              <span className="absolute inset-y-0 end-2 flex items-center gap-1 text-xs text-text-dim">
                <span role="status" className="pointer-events-none whitespace-nowrap">
                  {searching
                    ? tp("{n} found|{n} found", found.length)
                    : tp("{n} layer|{n} layers", sorted.length)}
                </span>
                {query === "" ? null : (
                  <button
                    type="button"
                    aria-label={t("Clear search")}
                    onClick={() => setQuery("")}
                    className="flex size-5 items-center justify-center rounded-sm hover:bg-control-hover pointer-coarse:size-7"
                  >
                    <Icon name="close" size={12} />
                  </button>
                )}
              </span>
            </div>
            <fieldset className="flex shrink-0 border-0 p-0" aria-label={t("Layer list layout")}>
              <IconButton
                icon="layers"
                label={t("Grouped")}
                aria-pressed={view.mode === "grouped"}
                onClick={() => view.setMode("grouped")}
              />
              <IconButton
                icon="list"
                label={t("List")}
                aria-pressed={view.mode === "list"}
                onClick={() => view.setMode("list")}
              />
            </fieldset>
          </div>
          <div className="relative flex min-h-0 flex-1 flex-col">
            <div ref={scrollRef} className="min-h-0 flex-1 overflow-auto overscroll-contain">
              <div
                ref={gridRef}
                role={tree ? "treegrid" : "grid"}
                aria-label={t("Layers")}
                aria-multiselectable="true"
                aria-rowcount={rows.length + 1}
                aria-activedescendant={activeDescendant}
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
                className="group/grid outline-none focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-focus-ring"
              >
                <div
                  role="row"
                  aria-rowindex={1}
                  className={cx(
                    "sticky top-0 z-(--bc-z-dock) grid items-center border-b border-panel-border bg-chrome-alt text-xs text-text-dim",
                    GRID_COLUMNS[columns],
                  )}
                  style={{ height: headerHeight }}
                >
                  <div role="columnheader" aria-label={t("Current")} />
                  <HeaderText short={t("Name")} full={t("Name")} />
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
                  {columns === "full" || columns === "linetype" ? (
                    <HeaderText short={t("Type")} full={t("Linetype")} />
                  ) : null}
                  {columns === "full" ? <HeaderText short={t("Weight")} full={t("Lineweight")} /> : null}
                  <HeaderIcon icon="print" label={t("Plot")} />
                </div>
                <div
                  ref={rowsRef}
                  role="rowgroup"
                  className="relative"
                  style={{ height: virtualizer.getTotalSize() }}
                >
                  {items.map((item) => {
                    const row = rows[item.index];
                    return row === undefined ? null : renderRow(row, item.index, item.start);
                  })}
                </div>
              </div>
              {searching && rows.length === 0 ? (
                <p className="p-3 text-text-dim">{t("No layer matches the search.")}</p>
              ) : null}
            </div>
            {/* Over the column headers while something is picked: the same height, so nothing below moves. */}
            {targets.length === 0 ? null : (
              <div
                role="group"
                aria-label={t("Selected layers")}
                style={{ height: headerHeight }}
                className="absolute inset-x-0 top-0 z-(--bc-z-dock) flex items-center gap-1 border-b border-panel-border bg-control px-2"
              >
                {/* What a search found is already announced by the search field. */}
                <span
                  role={picked.length === 0 && searching ? undefined : "status"}
                  className="min-w-0 truncate text-xs font-semibold"
                >
                  {picked.length === 0 && searching
                    ? tp("{n} found|{n} found", targets.length)
                    : tp("{n} selected|{n} selected", targets.length)}
                </span>
                {picked.length === 0 && searching ? null : (
                  <button
                    type="button"
                    aria-label={t("Clear selection")}
                    onClick={clearSelection}
                    className="flex size-5 shrink-0 items-center justify-center rounded-sm hover:bg-control-hover pointer-coarse:size-7"
                  >
                    <Icon name="close" size={12} />
                  </button>
                )}
                <span className="ms-auto flex shrink-0 items-center gap-1">
                  <Button className={barButton} onClick={() => setVisible(targets, true)}>
                    {t("Show")}
                  </Button>
                  <Button className={barButton} onClick={() => setVisible(targets, false)}>
                    {t("Hide")}
                  </Button>
                  <Button className={barButton} onClick={() => only(targets)}>
                    {t("Only these")}
                  </Button>
                </span>
              </div>
            )}
            {/* Over the bottom of the list, so that a message never pushes the rows down. */}
            {actions.notice === null ? null : (
              <div
                className={cx(
                  "absolute inset-x-0 bottom-0 flex items-start gap-2 border-t border-panel-border bg-chrome-alt px-3 py-1 text-xs",
                  actions.notice.kind === "error" ? "text-danger" : "text-text-dim",
                )}
              >
                <p role={actions.notice.kind === "error" ? "alert" : "status"} className="min-w-0 flex-1">
                  {actions.notice.text}
                </p>
                <IconButton icon="close" label={t("Dismiss")} onClick={actions.clear} />
              </div>
            )}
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

/** A column's name: a short word that fits its column, the full one for the tooltip and screen readers. */
function HeaderText({ short, full }: { short: string; full: string }) {
  return (
    <Tooltip content={full}>
      <div role="columnheader" aria-label={full} className="min-w-0 px-1">
        <span className="block truncate">{short}</span>
      </div>
    </Tooltip>
  );
}
