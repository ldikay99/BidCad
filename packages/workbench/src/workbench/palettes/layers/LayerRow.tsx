// biome-ignore-all lint/a11y/useSemanticElements: a virtualized grid cannot be a <table>: its rows are positioned absolutely, so the ARIA grid roles carry the semantics.
// biome-ignore-all lint/a11y/useFocusableInteractive: the grid is the one tab stop (aria-activedescendant); rows and cells are reached with the arrow keys.
import type { ColorInfo, LayerInfo } from "@bidcad/engine-client";
import { cx, Icon, Tooltip } from "@bidcad/ui-kit";
import { type KeyboardEvent, useState } from "react";
import { useI18n } from "../../../i18n/index.ts";
import { EngineColorSwatch } from "../../dialogs/pickers/EngineColorSwatch.tsx";
import { useValueText } from "../useValueText.ts";

export const ROW_HEIGHT = 24;

/** The grid every row and the header share: marker, name, on, freeze, lock, colour, linetype, lineweight, plot. */
export const COLUMNS = "grid-cols-[20px_minmax(72px,1fr)_24px_24px_24px_28px_72px_56px_24px]";
/** The same without linetype and lineweight, for a palette too narrow to show them. */
export const COLUMNS_COMPACT = "grid-cols-[20px_minmax(72px,1fr)_24px_24px_24px_28px_24px]";
/** The palette is at least this wide (CSS px) to show every column. */
export const FULL_WIDTH = 344;

export type LayerToggleField = "on" | "frozen" | "locked" | "plot";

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
  /** Leave out linetype and lineweight. */
  compact: boolean;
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
  compact,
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
        compact ? COLUMNS_COMPACT : COLUMNS,
        selected ? "bg-control-active" : "hover:bg-control-hover",
        layer.on && !layer.frozen ? "text-text" : "text-text-faint",
      )}
    >
      <div role="gridcell" className="flex justify-center text-accent">
        {layer.current ? <Icon name="make-current" size={14} title={t("Current layer")} /> : null}
      </div>
      <div role="gridcell" className="min-w-0 px-1">
        {editing ? (
          <NameField name={name} onCommit={(next) => onRename(name, next)} onCancel={onCancelRename} />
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
      {compact ? null : (
        <>
          <div role="gridcell" className="truncate px-1 text-text-dim">
            {words.linetype(layer.linetype)}
          </div>
          <div role="gridcell" className="truncate px-1 text-text-dim">
            {words.lineweight(layer.lineweight)}
          </div>
        </>
      )}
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
  onCommit,
  onCancel,
}: {
  name: string;
  onCommit: (next: string) => void;
  onCancel: () => void;
}) {
  const { t } = useI18n();
  const [done, setDone] = useState(false);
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
      aria-label={t("Layer name")}
      defaultValue={name}
      maxLength={255}
      spellCheck={false}
      onFocus={(event) => event.currentTarget.select()}
      onKeyDown={handleKeyDown}
      onBlur={(event) => finish(event.currentTarget.value)}
      onClick={(event) => event.stopPropagation()}
      onDoubleClick={(event) => event.stopPropagation()}
      className="h-5 w-full rounded-sm border border-focus-ring bg-field px-1 text-ui text-text outline-none"
    />
  );
}
