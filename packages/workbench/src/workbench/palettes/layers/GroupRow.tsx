// biome-ignore-all lint/a11y/useSemanticElements: a virtualized grid cannot be a <table>: its rows are positioned absolutely, so the ARIA grid roles carry the semantics.
// biome-ignore-all lint/a11y/useFocusableInteractive: the grid is the one tab stop (aria-activedescendant); rows and cells are reached with the arrow keys.
import { cx, Icon, Tooltip } from "@bidcad/ui-kit";
import type { MouseEvent, PointerEvent } from "react";
import { useI18n } from "../../../i18n/index.ts";
import { GRID_COLUMNS, type LayerColumns } from "./columns.ts";
import { Switch } from "./Switch.tsx";
import { LAYER_FIELDS, type LayerField, type SwitchState } from "./switches.ts";

export interface GroupRowProps {
  rowId: string;
  groupKey: string;
  /** The friendly name. */
  label: string;
  /** Layers shown under it (found by a search) and in the whole group. */
  count: number;
  total: number;
  open: boolean;
  /** Position among the groups (1-based) and their number. */
  pos: number;
  size: number;
  index: number;
  top: number;
  height: number;
  columns: LayerColumns;
  /** The person picked this group (the actions bar works on it). */
  selected: boolean;
  /** The keyboard is on this row, or on this cell of it. */
  active: boolean;
  activeField: LayerField | null;
  state: Readonly<Record<LayerField, SwitchState>>;
  onClick: (event: MouseEvent) => void;
  onPointerDown: (event: PointerEvent<HTMLDivElement>) => void;
  onContextMenu: (event: MouseEvent) => void;
  onToggle: (field: LayerField, value: boolean) => void;
  onPaintStart: (event: PointerEvent<HTMLButtonElement>, field: LayerField, value: boolean) => void;
}

/** A group's header: opens and closes it, and switches all of its layers at once. */
export function GroupRow({
  rowId,
  groupKey,
  label,
  count,
  total,
  open,
  pos,
  size,
  index,
  top,
  height,
  columns,
  selected,
  active,
  activeField,
  state,
  onClick,
  onPointerDown,
  onContextMenu,
  onToggle,
  onPaintStart,
}: GroupRowProps) {
  const { t, tp } = useI18n();
  const name = label;
  const words: Readonly<Record<LayerField, Readonly<Record<"true" | "false" | "mixed", string>>>> = {
    on: {
      true: t("Turn off all layers in {name}", { name }),
      false: t("Turn on all layers in {name}", { name }),
      mixed: t("Turn on all layers in {name} (some are off)", { name }),
    },
    frozen: {
      true: t("Thaw all layers in {name}", { name }),
      false: t("Freeze all layers in {name}", { name }),
      mixed: t("Freeze all layers in {name} (some are frozen)", { name }),
    },
    locked: {
      true: t("Unlock all layers in {name}", { name }),
      false: t("Lock all layers in {name}", { name }),
      mixed: t("Lock all layers in {name} (some are locked)", { name }),
    },
    plot: {
      true: t("Do not plot any layer in {name}", { name }),
      false: t("Plot all layers in {name}", { name }),
      mixed: t("Plot all layers in {name} (some are not plotted)", { name }),
    },
  };
  const switches = LAYER_FIELDS.map((field) => (
    <Switch
      key={field}
      field={field}
      state={state[field]}
      label={words[field][`${state[field]}`]}
      cellId={`${rowId}-${field}`}
      focused={activeField === field}
      large={columns === "touch"}
      onPress={() => onToggle(field, state[field] !== true)}
      onPaintStart={(event, value) => onPaintStart(event, field, value)}
    />
  ));
  const plot = switches.pop();
  // Where the list has a linetype column, the count goes there and leaves the name its whole column.
  const roomy = columns === "full" || columns === "linetype";
  const counted = (
    <span className="shrink-0 text-xs font-normal text-text-dim tabular-nums">
      <span aria-hidden="true">{count === total ? count : `${count}/${total}`}</span>
      <span className="sr-only">{tp("{n} layer|{n} layers", count)}</span>
    </span>
  );
  return (
    // biome-ignore lint/a11y/useKeyWithClickEvents: the grid owns the keyboard (arrows, Enter); a row is not a control.
    <div
      role="row"
      id={rowId}
      aria-rowindex={index + 2}
      aria-level={1}
      aria-posinset={pos}
      aria-setsize={size}
      aria-expanded={open}
      aria-selected={selected}
      data-group={groupKey}
      onClick={onClick}
      onPointerDown={onPointerDown}
      onContextMenu={onContextMenu}
      style={{ transform: `translateY(${top}px)`, height }}
      className={cx(
        "absolute start-0 top-0 grid w-full cursor-default items-center border-b border-panel-border text-ui font-semibold select-none",
        GRID_COLUMNS[columns],
        selected ? "bg-control-active" : "bg-chrome-alt hover:bg-control-hover",
        state.on === false || state.frozen === true ? "text-text-dim" : "text-text",
        active
          ? "group-focus-visible/grid:outline-1 group-focus-visible/grid:-outline-offset-1 group-focus-visible/grid:outline-focus-ring"
          : null,
      )}
    >
      <div role="gridcell" aria-hidden="true" className="flex justify-center text-text-dim">
        <Icon name={open ? "chevron-down" : "chevron-right"} size={14} />
      </div>
      <div role="gridcell" id={`${rowId}-name`} className="flex min-w-0 items-baseline gap-2 px-1">
        <Tooltip content={label} onlyWhenTruncated>
          <span className="truncate">{label}</span>
        </Tooltip>
        {roomy ? null : counted}
      </div>
      {switches}
      <div role="gridcell" />
      {roomy ? (
        <div role="gridcell" className="px-1">
          {counted}
        </div>
      ) : null}
      {columns === "full" ? <div role="gridcell" /> : null}
      {plot}
    </div>
  );
}
