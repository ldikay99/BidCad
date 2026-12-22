// biome-ignore-all lint/a11y/useSemanticElements: a virtualized grid cannot be a <table>: its rows are positioned absolutely, so the ARIA grid roles carry the semantics.
// biome-ignore-all lint/a11y/useFocusableInteractive: the grid is the one tab stop (aria-activedescendant); rows and cells are reached with the arrow keys.
import type { ColorInfo, LayerInfo } from "@bidcad/engine-client";
import { cx, Icon, Tooltip } from "@bidcad/ui-kit";
import { type KeyboardEvent, type MouseEvent, type PointerEvent, useEffect, useRef, useState } from "react";
import { useI18n } from "../../../i18n/index.ts";
import { EngineColorSwatch } from "../../dialogs/pickers/EngineColorSwatch.tsx";
import { useValueText } from "../useValueText.ts";
import { GRID_COLUMNS, type LayerColumns } from "./columns.ts";
import { Switch } from "./Switch.tsx";
import type { LayerField } from "./switches.ts";

/** What was typed between pressing New layer and the name field appearing, and how the person ended it. */
export interface TypedAhead {
  text: string;
  ended: "enter" | "escape" | null;
}

export interface LayerRowProps {
  layer: LayerInfo;
  /** Position in the list (0-based). */
  index: number;
  /** Pixels from the top of the list, and the row's height. */
  top: number;
  height: number;
  rowId: string;
  /** Place in its group, when the list shows groups. */
  tree: { pos: number; size: number } | null;
  selected: boolean;
  /** The keyboard is on this row, or on this cell of it. */
  active: boolean;
  activeField: LayerField | null;
  editing: boolean;
  /** The colour picker of this row is open (the grid opens it with Space). */
  colorOpen: boolean;
  /** The columns the palette has room for. */
  columns: LayerColumns;
  /** Hands over what the person typed while the layer was being made: the name field starts with it (QA1-028). */
  takeTypedAhead: () => TypedAhead;
  onClick: (event: MouseEvent) => void;
  onPointerDown: (event: PointerEvent<HTMLDivElement>) => void;
  onContextMenu: (event: MouseEvent) => void;
  onMakeCurrent: () => void;
  onToggle: (field: LayerField, value: boolean) => void;
  onPaintStart: (event: PointerEvent<HTMLButtonElement>, field: LayerField, value: boolean) => void;
  /** A colour was chosen in the row's picker: one `layer.set`. */
  onColor: (name: string, color: ColorInfo) => void;
  onColorOpenChange: (name: string, open: boolean) => void;
  onRename: (name: string, newName: string) => void;
  onCancelRename: () => void;
}

/** One layer: its state as switches you can press, its name (editable in place) and its look. */
export function LayerRow({
  layer,
  index,
  top,
  height,
  rowId,
  tree,
  selected,
  active,
  activeField,
  editing,
  colorOpen,
  columns,
  takeTypedAhead,
  onClick,
  onPointerDown,
  onContextMenu,
  onMakeCurrent,
  onToggle,
  onPaintStart,
  onColor,
  onColorOpenChange,
  onRename,
  onCancelRename,
}: LayerRowProps) {
  const { t } = useI18n();
  const words = useValueText();
  const { name } = layer;
  const weight = words.lineweight(layer.lineweight);
  // "Default" fits the column; a language with a longer word gets its abbreviation, the word in the tooltip.
  const shortWeight = layer.lineweight === -3 && weight.length > 8 ? t("Def.") : weight;
  const toggle = (field: LayerField, label: string) => (
    <Switch
      field={field}
      state={layer[field]}
      label={label}
      cellId={`${rowId}-${field}`}
      focused={activeField === field}
      large={columns === "touch"}
      onPress={() => onToggle(field, !layer[field])}
      onPaintStart={(event, value) => onPaintStart(event, field, value)}
    />
  );
  return (
    // biome-ignore lint/a11y/useKeyWithClickEvents: the grid owns the keyboard (arrows, Enter, F2, Delete); a row is not a control.
    <div
      role="row"
      id={rowId}
      aria-rowindex={index + 2}
      aria-selected={selected}
      {...(tree === null ? {} : { "aria-level": 2, "aria-posinset": tree.pos, "aria-setsize": tree.size })}
      data-layer={name}
      data-current={layer.current ? "" : undefined}
      onClick={onClick}
      onPointerDown={onPointerDown}
      onContextMenu={onContextMenu}
      onDoubleClick={onMakeCurrent}
      style={{ transform: `translateY(${top}px)`, height }}
      className={cx(
        "absolute start-0 top-0 grid w-full items-center text-ui select-none",
        GRID_COLUMNS[columns],
        selected ? "bg-control-active" : "hover:bg-control-hover",
        layer.on && !layer.frozen ? "text-text" : "text-text-faint",
        active
          ? "group-focus-visible/grid:outline-1 group-focus-visible/grid:-outline-offset-1 group-focus-visible/grid:outline-focus-ring"
          : null,
      )}
    >
      <div role="gridcell" className="flex justify-center text-accent">
        {layer.current ? <Icon name="make-current" size={14} title={t("Current layer")} /> : null}
      </div>
      <div
        role="gridcell"
        id={`${rowId}-name`}
        className={cx("min-w-0 pe-1", tree === null ? "ps-1" : "ps-3")}
      >
        {editing ? (
          <NameField
            name={name}
            takeTypedAhead={takeTypedAhead}
            onCommit={(next) => onRename(name, next)}
            onCancel={onCancelRename}
          />
        ) : (
          <Tooltip
            content={layer.description === "" ? name : `${name}: ${layer.description}`}
            onlyWhenTruncated={layer.description === ""}
          >
            <span className="block truncate">{name}</span>
          </Tooltip>
        )}
      </div>
      {toggle("on", layer.on ? t("Turn off {name}", { name }) : t("Turn on {name}", { name }))}
      {toggle("frozen", layer.frozen ? t("Thaw {name}", { name }) : t("Freeze {name}", { name }))}
      {toggle("locked", layer.locked ? t("Unlock {name}", { name }) : t("Lock {name}", { name }))}
      {/* The picker lives in a portal, but React events still bubble to the row: a click or double click
          inside it must not select the row or make the layer current. */}
      {/* biome-ignore lint/a11y/useKeyWithClickEvents: the swatch button inside takes the keyboard. */}
      <div
        role="gridcell"
        className="flex justify-center"
        onClick={(event) => event.stopPropagation()}
        onDoubleClick={(event) => event.stopPropagation()}
        onPointerDown={(event) => event.stopPropagation()}
      >
        <EngineColorSwatch
          label={t("Color of {name}", { name })}
          value={layer.color}
          rgb={layer.rgb}
          size="sm"
          // The grid keeps the keyboard (Space opens this picker); the swatch stays out of the tab order.
          tabIndex={-1}
          className="size-5! p-1!"
          open={colorOpen}
          onOpenChange={(open) => onColorOpenChange(name, open)}
          onApply={(color) => onColor(name, color)}
        />
      </div>
      {columns === "full" || columns === "linetype" ? (
        <CellText text={words.linetype(layer.linetype)} />
      ) : null}
      {columns === "full" ? <CellText text={shortWeight} full={weight} /> : null}
      {toggle("plot", layer.plot ? t("Do not plot {name}", { name }) : t("Plot {name}", { name }))}
    </div>
  );
}

/** A read-only cell: ellipsis when the text does not fit, the whole text in the palette's own tooltip. */
function CellText({ text, full = text }: { text: string; full?: string }) {
  return (
    <div role="gridcell" className="min-w-0 px-1 text-text-dim">
      <Tooltip content={full} onlyWhenTruncated={full === text}>
        {full === text ? (
          <span className="block truncate">{text}</span>
        ) : (
          <span className="block truncate">
            <span aria-hidden="true">{text}</span>
            <span className="sr-only">{full}</span>
          </span>
        )}
      </Tooltip>
    </div>
  );
}

/** The name while it is being renamed: Enter or leaving the field renames, Esc keeps the old name. */
function NameField({
  name,
  takeTypedAhead,
  onCommit,
  onCancel,
}: {
  name: string;
  takeTypedAhead: () => TypedAhead;
  onCommit: (next: string) => void;
  onCancel: () => void;
}) {
  const { t } = useI18n();
  const [done, setDone] = useState(false);
  const [early] = useState(takeTypedAhead);
  const field = useRef<HTMLInputElement>(null);
  // Enter or Escape pressed before the field existed ends the name at once.
  // biome-ignore lint/correctness/useExhaustiveDependencies: runs once, when the field appears.
  useEffect(() => {
    if (early.ended === "escape") onCancel();
    else if (early.ended === "enter" && field.current !== null) finish(field.current.value);
  }, []);
  const finish = (value: string) => {
    if (done) return;
    setDone(true);
    const next = value.trim();
    if (next === "" || next === name) onCancel();
    else onCommit(next);
  };
  const handleKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    if (event.key === "Enter") {
      event.preventDefault();
      finish(event.currentTarget.value);
    } else if (event.key === "Escape") {
      event.preventDefault();
      setDone(true);
      onCancel();
    }
    event.stopPropagation();
  };
  return (
    <input
      // biome-ignore lint/a11y/noAutofocus: the field appears because the person asked to rename; focus belongs in it.
      autoFocus
      ref={field}
      aria-label={t("Layer name")}
      defaultValue={early.text === "" ? name : early.text}
      maxLength={255}
      spellCheck={false}
      onFocus={(event) => {
        const field = event.currentTarget;
        // Typing that arrived early is kept (the caret goes after it); otherwise the name is selected.
        if (early.text === "") field.select();
        else field.setSelectionRange(field.value.length, field.value.length);
      }}
      onKeyDown={handleKeyDown}
      onBlur={(event) => finish(event.currentTarget.value)}
      onClick={(event) => event.stopPropagation()}
      onDoubleClick={(event) => event.stopPropagation()}
      className="h-5 w-full rounded-sm border border-focus-ring bg-field px-1 text-ui text-text outline-none"
    />
  );
}
