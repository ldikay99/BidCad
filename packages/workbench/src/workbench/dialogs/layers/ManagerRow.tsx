// biome-ignore-all lint/a11y/useSemanticElements: a virtualized grid cannot be a <table>: its rows are positioned absolutely, so the ARIA grid roles carry the semantics.
// biome-ignore-all lint/a11y/useFocusableInteractive: the grid is the one tab stop (aria-activedescendant); rows and cells are reached with the arrow keys.
import type { ColorInfo } from "@bidcad/engine-client";
import { cx, Icon, Input, Tooltip } from "@bidcad/ui-kit";
import { type KeyboardEvent, type ReactNode, useState } from "react";
import { useI18n } from "../../../i18n/index.ts";
import { useValueText } from "../../palettes/useValueText.ts";
import { NumberInput } from "../common/NumberInput.tsx";
import { EngineColorSwatch } from "../pickers/EngineColorSwatch.tsx";
import { draftRgb, type LayerDraft } from "./model.ts";

export const MANAGER_ROW_HEIGHT = 26;

/** The grid every row and the header share: current, name, on, freeze, lock, plot, colour, linetype, lineweight, transparency, description. */
export const MANAGER_COLUMNS =
  "grid-cols-[24px_minmax(140px,1.2fr)_28px_28px_28px_28px_108px_120px_96px_88px_minmax(120px,1fr)]";

export type ToggleField = "on" | "frozen" | "locked" | "plot";
/** The pickers that are dialogs of their own (the colour is a popover on its swatch). */
export type PickerKind = "linetype" | "lineweight";

export interface ManagerRowProps {
  draft: LayerDraft;
  index: number;
  top: number;
  rowId: string;
  selected: boolean;
  /** The layer that will be current. */
  current: boolean;
  /** The engine's words for why it refused this layer's changes (`layer.apply`), or `null`. */
  refusal: string | null;
  editingName: boolean;
  onSelect: (key: string, mode: "single" | "toggle" | "range") => void;
  onMakeCurrent: (key: string) => void;
  onToggle: (key: string, field: ToggleField) => void;
  onPick: (key: string, kind: PickerKind) => void;
  /** A colour was chosen in the row's picker: it becomes the draft's colour (applied with OK). */
  onColor: (key: string, color: ColorInfo) => void;
  onRename: (key: string, name: string) => void;
  onCancelRename: () => void;
  onStartRename: (key: string) => void;
  onTransparency: (key: string, value: number) => void;
  onDescription: (key: string, value: string) => void;
}

/** One layer of the manager: toggles, pickers and editable name, transparency and description. */
export function ManagerRow({
  draft,
  index,
  top,
  rowId,
  selected,
  current,
  refusal,
  editingName,
  onSelect,
  onMakeCurrent,
  onToggle,
  onPick,
  onColor,
  onRename,
  onCancelRename,
  onStartRename,
  onTransparency,
  onDescription,
}: ManagerRowProps) {
  const { t } = useI18n();
  const words = useValueText();
  const { key, name } = draft;
  return (
    // biome-ignore lint/a11y/useKeyWithClickEvents: the grid owns the keyboard (arrows, Enter, F2, Delete); a row is not a control.
    <div
      role="row"
      id={rowId}
      aria-rowindex={index + 2}
      aria-selected={selected}
      data-layer={name}
      data-current={current ? "" : undefined}
      onClick={(event) =>
        onSelect(key, event.shiftKey ? "range" : event.ctrlKey || event.metaKey ? "toggle" : "single")
      }
      onDoubleClick={() => onMakeCurrent(key)}
      style={{ transform: `translateY(${top}px)`, height: MANAGER_ROW_HEIGHT }}
      className={cx(
        "absolute start-0 top-0 grid w-full items-center text-ui",
        MANAGER_COLUMNS,
        selected ? "bg-control-active" : "hover:bg-control-hover",
        draft.on && !draft.frozen ? "text-text" : "text-text-faint",
        refusal === null ? null : "outline-1 -outline-offset-1 outline-danger",
      )}
    >
      <div role="gridcell" className="flex justify-center text-accent">
        {current ? <Icon name="make-current" size={14} title={t("Current layer")} /> : null}
      </div>
      <div role="gridcell" aria-invalid={refusal === null ? undefined : true} className="min-w-0 px-1">
        {editingName ? (
          <NameInput name={name} onCommit={(next) => onRename(key, next)} onCancel={onCancelRename} />
        ) : (
          <Tooltip content={refusal ?? name} onlyWhenTruncated={refusal === null}>
            {/* biome-ignore lint/a11y/noStaticElementInteractions: renaming has its own key (F2); the double click is a pointer shortcut for it. */}
            <span
              className={cx("block truncate", refusal === null ? null : "text-danger")}
              onDoubleClick={(event) => {
                event.stopPropagation();
                onStartRename(key);
              }}
            >
              {name}
            </span>
          </Tooltip>
        )}
        {refusal === null ? null : (
          <span role="note" className="sr-only">
            {refusal}
          </span>
        )}
      </div>
      <Toggle
        icon={draft.on ? "layer-on" : "layer-off"}
        label={draft.on ? t("Turn off {name}", { name }) : t("Turn on {name}", { name })}
        onPress={() => onToggle(key, "on")}
      />
      <Toggle
        icon={draft.frozen ? "freeze" : "thaw"}
        label={draft.frozen ? t("Thaw {name}", { name }) : t("Freeze {name}", { name })}
        onPress={() => onToggle(key, "frozen")}
      />
      <Toggle
        icon={draft.locked ? "lock" : "unlock"}
        label={draft.locked ? t("Unlock {name}", { name }) : t("Lock {name}", { name })}
        onPress={() => onToggle(key, "locked")}
      />
      <Toggle
        icon="print"
        dim={!draft.plot}
        label={draft.plot ? t("Do not plot {name}", { name }) : t("Plot {name}", { name })}
        onPress={() => onToggle(key, "plot")}
      />
      {/* The picker lives in a portal, but React events still bubble to the row: a click or double click
          inside it must not select the row or make the layer current. */}
      {/* biome-ignore lint/a11y/useKeyWithClickEvents: the swatch button inside takes the keyboard. */}
      <div
        role="gridcell"
        className="flex min-w-0 items-center gap-1 px-1"
        onClick={(event) => event.stopPropagation()}
        onDoubleClick={(event) => event.stopPropagation()}
      >
        <EngineColorSwatch
          label={t("Color of {name}", { name })}
          value={draft.color}
          rgb={draftRgb(draft)}
          size="sm"
          // The grid keeps the keyboard focus; the swatch stays out of its tab order, like the toggles.
          tabIndex={-1}
          className="size-5! p-1!"
          onApply={(color) => onColor(key, color)}
        />
        <span className="truncate">{words.color(draft.color)}</span>
      </div>
      <PickCell label={t("Linetype of {name}", { name })} onPress={() => onPick(key, "linetype")}>
        <span className="truncate">{words.engineName(draft.linetype)}</span>
      </PickCell>
      <PickCell label={t("Lineweight of {name}", { name })} onPress={() => onPick(key, "lineweight")}>
        <span className="truncate">{words.lineweight(draft.lineweight)}</span>
      </PickCell>
      <div role="gridcell" className="px-1">
        <NumberInput
          aria-label={t("Transparency of {name}", { name })}
          value={draft.transparency}
          integer
          min={0}
          max={90}
          className="h-5 px-1"
          onValueChange={(value) => onTransparency(key, value)}
        />
      </div>
      <div role="gridcell" className="px-1">
        <Input
          aria-label={t("Description of {name}", { name })}
          value={draft.description}
          className="h-5 px-1"
          onChange={(event) => onDescription(key, event.target.value)}
          onClick={(event) => event.stopPropagation()}
        />
      </div>
    </div>
  );
}

function Toggle({
  icon,
  label,
  dim = false,
  onPress,
}: {
  icon: "layer-on" | "layer-off" | "freeze" | "thaw" | "lock" | "unlock" | "print";
  label: string;
  dim?: boolean;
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
            dim ? "opacity-40" : null,
          )}
        >
          <Icon name={icon} size={14} />
        </button>
      </Tooltip>
    </div>
  );
}

function PickCell({ label, onPress, children }: { label: string; onPress: () => void; children: ReactNode }) {
  return (
    <div role="gridcell" className="min-w-0 px-1">
      <button
        type="button"
        tabIndex={-1}
        aria-label={label}
        onMouseDown={(event) => event.preventDefault()}
        onClick={(event) => {
          event.stopPropagation();
          onPress();
        }}
        onDoubleClick={(event) => event.stopPropagation()}
        className="flex h-5 w-full min-w-0 items-center gap-1 rounded-sm px-1 text-start hover:bg-control-hover"
      >
        {children}
      </button>
    </div>
  );
}

/** The name while it is being renamed: Enter or leaving the field renames, Esc keeps the old name. */
function NameInput({
  name,
  onCommit,
  onCancel,
}: {
  name: string;
  onCommit: (name: string) => void;
  onCancel: () => void;
}) {
  const { t } = useI18n();
  const [text, setText] = useState(name);
  const handleKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    event.stopPropagation();
    if (event.key === "Enter") {
      event.preventDefault();
      onCommit(text.trim());
    } else if (event.key === "Escape") {
      event.preventDefault();
      onCancel();
    }
  };
  return (
    <Input
      autoFocus
      aria-label={t("Layer name")}
      value={text}
      className="h-5 px-1"
      onChange={(event) => setText(event.target.value)}
      onKeyDown={handleKeyDown}
      onClick={(event) => event.stopPropagation()}
      onFocus={(event) => event.target.select()}
      onBlur={() => onCommit(text.trim())}
    />
  );
}
