// biome-ignore-all lint/a11y/useSemanticElements: a virtualized grid cannot be a <table>: its rows are positioned absolutely, so the ARIA grid roles carry the semantics.
// biome-ignore-all lint/a11y/useFocusableInteractive: the grid is the one tab stop (aria-activedescendant); rows, cells and headers are reached with the arrow keys.
import type { ColorInfo, LayerInfo } from "@bidcad/engine-client";
import { cx, Icon, IconButton, Input } from "@bidcad/ui-kit";
import { useVirtualizer } from "@tanstack/react-virtual";
import { type KeyboardEvent, useId, useRef, useState } from "react";
import { type EngineSession, useEngineSession } from "../../../engine/index.ts";
import { useI18n } from "../../../i18n/index.ts";
import { layerCollator } from "../../palettes/format.ts";
import { DialogFrame } from "../common/DialogFrame.tsx";
import { errorText } from "../common/errors.ts";
import { Loaded } from "../common/Loaded.tsx";
import { useEngineLoad } from "../common/useEngineLoad.ts";
import { SelectColorDialog } from "../pickers/SelectColorDialog.tsx";
import { SelectLinetypeDialog } from "../pickers/SelectLinetypeDialog.tsx";
import { SelectLineweightDialog } from "../pickers/SelectLineweightDialog.tsx";
import {
  MANAGER_COLUMNS,
  MANAGER_ROW_HEIGHT,
  ManagerRow,
  type PickerKind,
  type ToggleField,
} from "./ManagerRow.tsx";
import {
  applyPlan,
  draftRgb,
  draftsFromLayers,
  editTargets,
  hasChanges,
  isProtected,
  type LayerDraft,
  newDraft,
  refusedRow,
  uniqueLayerName,
} from "./model.ts";

interface Tables {
  layers: readonly LayerInfo[];
  current: string;
}

async function loadTables(session: EngineSession): Promise<Tables> {
  const tables = (await session.call("query.tables")).value;
  return { layers: tables.layers, current: tables.current.layer };
}

/**
 * Layer Properties Manager: every layer with all its properties, edited in place (several rows at once
 * when they are selected) and sent to the engine as ONE `layer.apply` call on OK or Apply: one undo step,
 * all or nothing. A refusal names the entry it is about, and that row shows the engine's message.
 */
export function LayerManagerDialog({ onClose }: { onClose: () => void }) {
  const { t } = useI18n();
  const { state } = useEngineLoad(loadTables);
  return (
    <Loaded
      state={state}
      frame={{
        title: t("Layer Properties Manager"),
        description: t("Create, edit and delete the layers of this drawing."),
        size: "xl",
        onClose,
      }}
    >
      {(tables) => <LayerManagerForm tables={tables} onClose={onClose} />}
    </Loaded>
  );
}

interface PickerState {
  kind: PickerKind;
  /** The row the picker was opened from. */
  key: string;
}

function LayerManagerForm({ tables, onClose }: { tables: Tables; onClose: () => void }) {
  "use no memo"; // `useVirtualizer` returns a stable object that changes inside: memoized rows would not scroll.
  const { t, tp } = useI18n();
  const session = useEngineSession();
  const [engine, setEngine] = useState(tables);
  const [drafts, setDrafts] = useState<LayerDraft[]>(() => draftsFromLayers(tables.layers));
  const [currentKey, setCurrentKey] = useState(tables.current);
  const [selected, setSelected] = useState<ReadonlySet<string>>(new Set());
  const [active, setActive] = useState<string | null>(null);
  const [editing, setEditing] = useState<string | null>(null);
  const [filter, setFilter] = useState("");
  const [picker, setPicker] = useState<PickerState | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  /** The engine's refusals by row key (`layer.apply` names the entry it refused). */
  const [refusals, setRefusals] = useState<ReadonlyMap<string, string>>(new Map());
  const nextNew = useRef(1);
  const scrollRef = useRef<HTMLDivElement>(null);
  const gridId = useId();
  const searchId = useId();

  const needle = filter.trim().toLowerCase();
  const visible = drafts
    .filter((d) => !d.deleted && (needle === "" || d.name.toLowerCase().includes(needle)))
    .sort((a, b) => layerCollator.compare(a.name, b.name));
  const virtualizer = useVirtualizer({
    count: visible.length,
    getScrollElement: () => scrollRef.current,
    estimateSize: () => MANAGER_ROW_HEIGHT,
    overscan: 8,
    scrollPaddingStart: MANAGER_ROW_HEIGHT,
  });
  const activeIndex = visible.findIndex((d) => d.key === active);

  const update = (keys: ReadonlySet<string>, patch: Partial<LayerDraft>) => {
    setRefusals(new Map());
    setDrafts((all) => all.map((d) => (keys.has(d.key) ? { ...d, ...patch } : d)));
  };

  const select = (key: string, mode: "single" | "toggle" | "range") => {
    setActive(key);
    if (mode === "toggle") {
      const next = new Set(selected);
      if (next.has(key)) next.delete(key);
      else next.add(key);
      setSelected(next);
    } else if (mode === "range" && active !== null) {
      const from = visible.findIndex((d) => d.key === active);
      const to = visible.findIndex((d) => d.key === key);
      if (from >= 0 && to >= 0) {
        const [lo, hi] = from < to ? [from, to] : [to, from];
        setSelected(new Set(visible.slice(lo, hi + 1).map((d) => d.key)));
      }
    } else {
      setSelected(new Set([key]));
    }
  };

  const toggle = (key: string, field: ToggleField) => {
    const row = drafts.find((d) => d.key === key);
    if (row === undefined) return;
    update(editTargets(selected, key), { [field]: !row[field] });
  };

  const addLayer = () => {
    const base = drafts.find((d) => d.key === active && !d.deleted);
    const key = `new:${nextNew.current++}`;
    setDrafts((all) => [...all, newDraft(key, uniqueLayerName(all), base)]);
    setSelected(new Set([key]));
    setActive(key);
    setEditing(key);
    setNotice(null);
  };

  const deleteSelected = () => {
    const keys = selected.size > 0 ? selected : new Set(active === null ? [] : [active]);
    const removable = drafts.filter((d) => keys.has(d.key) && !isProtected(d, currentKey, engine.current));
    if (removable.length < keys.size)
      setNotice(t("Layer 0, Defpoints and the current layer cannot be deleted."));
    else setNotice(null);
    const gone = new Set(removable.map((d) => d.key));
    setDrafts((all) =>
      all
        .filter((d) => !(gone.has(d.key) && d.original === null))
        .map((d) => (gone.has(d.key) ? { ...d, deleted: true } : d)),
    );
    setSelected(new Set());
  };

  const makeCurrent = (key: string) => {
    const row = drafts.find((d) => d.key === key);
    if (row === undefined || row.deleted) return;
    setCurrentKey(key);
  };

  const rename = (key: string, name: string) => {
    setEditing(null);
    const row = drafts.find((d) => d.key === key);
    if (row === undefined || name === "" || name === row.name) return;
    const clash = drafts.some(
      (d) => d.key !== key && !d.deleted && d.name.toLowerCase() === name.toLowerCase(),
    );
    if (clash) {
      setNotice(t("A layer named {name} already exists.", { name }));
      return;
    }
    setNotice(null);
    update(new Set([key]), { name });
  };

  const apply = async () => {
    const plan = applyPlan(drafts, engine.current, currentKey);
    if (plan === null) return;
    setRefusals(new Map());
    try {
      await session.runCommand("layer.apply", plan.params);
    } catch (e) {
      const row = refusedRow(plan, errorText(e));
      if (row === null) throw e;
      setRefusals(new Map([[row.key, row.message]]));
      const name = drafts.find((d) => d.key === row.key)?.name ?? row.key;
      throw new Error(`${name}: ${row.message}`);
    }
    // What the engine holds now is what the rows show, so they start again from it.
    const fresh = await loadTables(session);
    await session.refreshTables();
    setEngine(fresh);
    setDrafts(draftsFromLayers(fresh.layers));
    setCurrentKey(fresh.current);
    setSelected(new Set());
    setEditing(null);
  };

  const handleKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    if (event.target !== event.currentTarget) return;
    const move = (index: number, extend: boolean) => {
      const clamped = Math.min(visible.length - 1, Math.max(0, index));
      const next = visible[clamped];
      if (next === undefined) return;
      virtualizer.scrollToIndex(clamped);
      select(next.key, extend ? "range" : "single");
    };
    if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "a") {
      event.preventDefault();
      setSelected(new Set(visible.map((d) => d.key)));
      return;
    }
    if (event.ctrlKey || event.metaKey || event.altKey) return;
    switch (event.key) {
      case "ArrowDown":
        event.preventDefault();
        move(activeIndex < 0 ? 0 : activeIndex + 1, event.shiftKey);
        return;
      case "ArrowUp":
        event.preventDefault();
        move(activeIndex < 0 ? visible.length - 1 : activeIndex - 1, event.shiftKey);
        return;
      case "Home":
        event.preventDefault();
        move(0, event.shiftKey);
        return;
      case "End":
        event.preventDefault();
        move(visible.length - 1, event.shiftKey);
        return;
      case "Enter":
        // Enter on the list sets the layer current; OK is the button (or Enter in another field).
        event.preventDefault();
        if (active !== null) makeCurrent(active);
        return;
      case "F2":
        event.preventDefault();
        if (active !== null) setEditing(active);
        return;
      case "Delete":
        event.preventDefault();
        deleteSelected();
        return;
    }
  };

  const pickerRow = picker === null ? undefined : drafts.find((d) => d.key === picker.key);
  const pickerTargets = picker === null ? new Set<string>() : editTargets(selected, picker.key);
  const rowId = (index: number) => `${gridId}-row-${index}`;
  const liveCount = drafts.filter((d) => !d.deleted).length;

  return (
    <>
      <DialogFrame
        title={t("Layer Properties Manager")}
        description={t("Create, edit and delete the layers of this drawing.")}
        size="xl"
        bodyClassName="h-[460px] max-h-[75vh] p-0"
        onClose={onClose}
        onApply={apply}
        unchanged={!hasChanges(drafts, engine.current, currentKey)}
      >
        <div className="flex min-h-0 flex-1 flex-col">
          <div
            role="toolbar"
            aria-label={t("Layer actions")}
            className="flex items-center gap-1 border-b border-panel-border px-3 py-1"
          >
            <IconButton icon="plus" label={t("New layer")} onClick={addLayer} />
            <IconButton
              icon="erase"
              label={t("Delete layer")}
              disabled={selected.size === 0 && active === null}
              onClick={deleteSelected}
            />
            <IconButton
              icon="make-current"
              label={t("Make current")}
              disabled={active === null || active === currentKey}
              onClick={() => active !== null && makeCurrent(active)}
            />
            <label htmlFor={searchId} className="ms-4 shrink-0 text-ui whitespace-nowrap text-text-dim">
              {t("Search for layer")}
            </label>
            <Input
              id={searchId}
              type="search"
              value={filter}
              className="w-48"
              onChange={(event) => setFilter(event.target.value)}
              onKeyDown={(event) => {
                if (event.key === "Escape" && filter !== "") {
                  event.stopPropagation();
                  setFilter("");
                }
              }}
            />
            <span className="ms-auto shrink-0 whitespace-nowrap text-xs text-text-dim">
              {tp("{n} layer|{n} layers", liveCount)} · {tp("{n} selected|{n} selected", selected.size)}
            </span>
          </div>
          {notice === null ? null : (
            <p role="alert" className="border-b border-panel-border px-3 py-1 text-xs text-danger">
              {notice}
            </p>
          )}
          <div ref={scrollRef} className="min-h-0 flex-1 overflow-auto">
            <div
              role="grid"
              aria-label={t("Layers")}
              aria-multiselectable="true"
              aria-rowcount={visible.length + 1}
              aria-activedescendant={activeIndex >= 0 ? rowId(activeIndex) : undefined}
              tabIndex={0}
              onKeyDown={handleKeyDown}
              className="min-w-[860px] outline-none focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-focus-ring"
            >
              <div
                role="row"
                aria-rowindex={1}
                className={cx(
                  "sticky top-0 z-(--bc-z-dock) grid items-center border-b border-panel-border bg-chrome-alt text-xs text-text-dim",
                  MANAGER_COLUMNS,
                )}
                style={{ height: MANAGER_ROW_HEIGHT }}
              >
                <div role="columnheader" aria-label={t("Current")} />
                <div role="columnheader" className="px-1">
                  {t("Name")}
                </div>
                <HeaderIcon icon="layer-on" label={t("On")} />
                <HeaderIcon icon="freeze" label={t("Freeze")} />
                <HeaderIcon icon="lock" label={t("Lock")} />
                <HeaderIcon icon="print" label={t("Plot")} />
                <div role="columnheader" className="px-1">
                  {t("Color")}
                </div>
                <div role="columnheader" className="px-1">
                  {t("Linetype")}
                </div>
                <div role="columnheader" className="px-1">
                  {t("Lineweight")}
                </div>
                <div role="columnheader" className="px-1">
                  {t("Transparency")}
                </div>
                <div role="columnheader" className="px-1">
                  {t("Description")}
                </div>
              </div>
              <div role="rowgroup" className="relative" style={{ height: virtualizer.getTotalSize() }}>
                {virtualizer.getVirtualItems().map((item) => {
                  const draft = visible[item.index];
                  if (draft === undefined) return null;
                  return (
                    <ManagerRow
                      key={draft.key}
                      draft={draft}
                      index={item.index}
                      top={item.start}
                      rowId={rowId(item.index)}
                      selected={selected.has(draft.key)}
                      current={draft.key === currentKey}
                      refusal={refusals.get(draft.key) ?? null}
                      editingName={editing === draft.key}
                      onSelect={select}
                      onMakeCurrent={makeCurrent}
                      onToggle={toggle}
                      onPick={(key, kind) => setPicker({ kind, key })}
                      onRename={rename}
                      onCancelRename={() => setEditing(null)}
                      onStartRename={(key) => setEditing(key)}
                      onTransparency={(key, value) =>
                        update(editTargets(selected, key), { transparency: value })
                      }
                      onDescription={(key, value) =>
                        update(editTargets(selected, key), { description: value })
                      }
                    />
                  );
                })}
              </div>
            </div>
          </div>
        </div>
      </DialogFrame>
      {picker !== null && pickerRow !== undefined ? (
        <>
          {picker.kind === "color" ? (
            <SelectColorDialog
              value={pickerRow.color}
              valueRgb={draftRgb(pickerRow)}
              onSelect={(color: ColorInfo) => update(pickerTargets, { color })}
              onClose={() => setPicker(null)}
            />
          ) : null}
          {picker.kind === "linetype" ? (
            <SelectLinetypeDialog
              value={pickerRow.linetype}
              onSelect={(linetype) => update(pickerTargets, { linetype })}
              onClose={() => setPicker(null)}
            />
          ) : null}
          {picker.kind === "lineweight" ? (
            <SelectLineweightDialog
              value={pickerRow.lineweight}
              onSelect={(lineweight) => update(pickerTargets, { lineweight })}
              onClose={() => setPicker(null)}
            />
          ) : null}
        </>
      ) : null}
    </>
  );
}

function HeaderIcon({ icon, label }: { icon: "layer-on" | "freeze" | "lock" | "print"; label: string }) {
  return (
    <div role="columnheader" aria-label={label} title={label} className="flex justify-center">
      <Icon name={icon} size={14} />
    </div>
  );
}
