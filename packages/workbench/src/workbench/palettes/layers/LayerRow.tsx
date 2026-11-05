// biome-ignore-all lint/a11y/useSemanticElements: a virtualized grid cannot be a <table>: its rows are positioned absolutely, so the ARIA grid roles carry the semantics.
// biome-ignore-all lint/a11y/useFocusableInteractive: the grid is the one tab stop (aria-activedescendant); rows and cells are reached with the arrow keys.
import type { ColorInfo, LayerInfo } from "@bidcad/engine-client";
import { cx, Icon, Tooltip } from "@bidcad/ui-kit";
import { type KeyboardEvent, useEffect, useRef, useState } from "react";
import { useI18n } from "../../../i18n/index.ts";
import { EngineColorSwatch } from "../../dialogs/pickers/EngineColorSwatch.tsx";
import { useValueText } from "../useValueText.ts";

export const ROW_HEIGHT = 24;

/**
 * Which columns the palette has room for. Name, the three state toggles, colour and plot always show; the
 * linetype and then the lineweight join when the palette is wide enough to show them whole. The default
 * dock width (360 px) has room for all of them.
 */
export type LayerColumns = "full" | "linetype" | "compact";

/** The grid every row and the header share, per column set (marker, name, on, freeze, lock, colour, ..., plot). */
export const GRID_COLUMNS: Readonly<Record<LayerColumns, string>> = {
  full: "grid-cols-[16px_minmax(72px,1fr)_20px_20px_20px_22px_76px_56px_20px]",
  linetype: "grid-cols-[16px_minmax(72px,1fr)_20px_20px_20px_22px_76px_20px]",
  compact: "grid-cols-[16px_minmax(72px,1fr)_20px_20px_20px_22px_20px]",
};
/** The palette is at least this wide (CSS px) to show the linetype column, and the lineweight one. */
export const LINETYPE_WIDTH = 266;
export const FULL_WIDTH = 322;

/** The column set that fits a palette `width` CSS px wide. */
export function columnsFor(width: number): LayerColumns {
  if (width >= FULL_WIDTH) return "full";
  return width >= LINETYPE_WIDTH ? "linetype" : "compact";
}

export type LayerToggleField = "on" | "frozen" | "locked" | "plot";

/** What was typed between pressing New layer and the name field appearing, and how the person ended it. */
export interface TypedAhead {
  text: string;
  ended: "enter" | "escape" | null;
}

export interface LayerRowProps {
  layer: LayerInfo;
  /** Position in the sorted list (0-based). */
  index: number;
  /** Pixels from the top of the list. */
  top: number;
  rowId: string;
  selected: boolean;
  editing: boolean;
  /** The colour picker of this row is open (the grid opens it with Space). */
  colorOpen: boolean;
  /** The columns the palette has room for. */
  columns: LayerColumns;
  /** Hands over what the person typed while the layer was being made: the name field starts with it (QA1-028). */
  takeTypedAhead: () => TypedAhead;
  onSelect: (name: string) => void;
  onMakeCurrent: (name: string) => void;
  onToggle: (name: string, field: LayerToggleField, value: boolean) => void;
  /** A colour was chosen in the row's picker: one `layer.set`. */
  onColor: (name: string, color: ColorInfo) => void;
  onColorOpenChange: (name: string, open: boolean) => void;
  onRename: (name: string, newName: string) => void;
  onCancelRename: () => void;
}

/** One layer: its state as toggles you can press, its name (editable in place) and its look. */
export function LayerRow({
  layer,
  index,
  top,
  rowId,
  selected,
  editing,
  colorOpen,
  columns,
  takeTypedAhead,
  onSelect,
  onMakeCurrent,
  onToggle,
  onColor,
  onColorOpenChange,
  onRename,
  onCancelRename,
}: LayerRowProps) {
  const { t } = useI18n();
  const words = useValueText();
  const { name } = layer;
  return (
    // biome-ignore lint/a11y/useKeyWithClickEvents: the grid owns the keyboard (arrows, Enter, F2, Delete); a row is not a control.
    <div
      role="row"
      id={rowId}
      aria-rowindex={index + 2}
      aria-selected={selected}
      data-layer={name}
      data-current={layer.current ? "" : undefined}
      onClick={() => onSelect(name)}
      onDoubleClick={() => onMakeCurrent(name)}
      style={{ transform: `translateY(${top}px)`, height: ROW_HEIGHT }}
      className={cx(
        "absolute start-0 top-0 grid w-full items-center text-ui",
        GRID_COLUMNS[columns],
        selected ? "bg-control-active" : "hover:bg-control-hover",
        layer.on && !layer.frozen ? "text-text" : "text-text-faint",
      )}
    >
      <div role="gridcell" className="flex justify-center text-accent">
        {layer.current ? <Icon name="make-current" size={14} title={t("Current layer")} /> : null}
      </div>
      <div role="gridcell" className="min-w-0 px-1">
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
      <Toggle
        pressed={layer.on}
        icon={layer.on ? "layer-on" : "layer-off"}
        label={layer.on ? t("Turn off {name}", { name }) : t("Turn on {name}", { name })}
        onPress={() => onToggle(name, "on", !layer.on)}
      />
      <Toggle
        pressed={layer.frozen}
        icon={layer.frozen ? "freeze" : "thaw"}
        label={layer.frozen ? t("Thaw {name}", { name }) : t("Freeze {name}", { name })}
        onPress={() => onToggle(name, "frozen", !layer.frozen)}
      />
      <Toggle
        pressed={layer.locked}
        icon={layer.locked ? "lock" : "unlock"}
        label={layer.locked ? t("Unlock {name}", { name }) : t("Lock {name}", { name })}
        onPress={() => onToggle(name, "locked", !layer.locked)}
      />
      {/* The picker lives in a portal, but React events still bubble to the row: a click or double click
          inside it must not select the row or make the layer current. */}
      {/* biome-ignore lint/a11y/useKeyWithClickEvents: the swatch button inside takes the keyboard. */}
      <div
        role="gridcell"
        className="flex justify-center"
        onClick={(event) => event.stopPropagation()}
        onDoubleClick={(event) => event.stopPropagation()}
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
      {columns === "compact" ? null : <CellText text={words.linetype(layer.linetype)} />}
      {columns === "full" ? <CellText text={words.lineweight(layer.lineweight)} /> : null}
      <Toggle
        pressed={layer.plot}
        icon="print"
        dimWhenOff
        label={layer.plot ? t("Do not plot {name}", { name }) : t("Plot {name}", { name })}
        onPress={() => onToggle(name, "plot", !layer.plot)}
      />
    </div>
  );
}

/** A read-only cell: ellipsis when the text does not fit, the whole text in the palette's own tooltip. */
function CellText({ text }: { text: string }) {
  return (
    <div role="gridcell" className="min-w-0 px-1 text-text-dim">
      <Tooltip content={text} onlyWhenTruncated>
        <span className="block truncate">{text}</span>
      </Tooltip>
    </div>
  );
}

function Toggle({
  pressed,
  icon,
  label,
  dimWhenOff = false,
  onPress,
}: {
  pressed: boolean;
  icon: "layer-on" | "layer-off" | "freeze" | "thaw" | "lock" | "unlock" | "print";
  label: string;
  dimWhenOff?: boolean;
  onPress: () => void;
}) {
  return (
    <div role="gridcell" className="flex justify-center">
      <Tooltip content={label}>
        <button
          type="button"
          tabIndex={-1}
          aria-label={label}
          // The grid keeps the keyboard focus: pressing a toggle must not move it here.
          onMouseDown={(event) => event.preventDefault()}
          onClick={(event) => {
            event.stopPropagation();
            onPress();
          }}
          onDoubleClick={(event) => event.stopPropagation()}
          className={cx(
            "inline-flex size-5 items-center justify-center rounded-sm hover:bg-control-hover",
            dimWhenOff && !pressed ? "opacity-40" : null,
            dimWhenOff && pressed ? "opacity-100" : null,
          )}
        >
          <Icon name={icon} size={14} />
        </button>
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
