import { cx, Icon, Popover } from "@bidcad/ui-kit";
import { useState } from "react";
import { useI18n } from "../../../i18n/index.ts";
import type { Ease } from "./animation.ts";
import { EaseDrawing } from "./EaseDrawing.tsx";
import { EaseHandles } from "./EaseHandles.tsx";
import { EASE_VALUES, EASES, easeId, easeNames } from "./names.ts";

const SIDE = 168;

/** How the camera goes to the next key: ready-made curves of time, or one drawn by hand. */
export function EasePicker({
  value,
  mixed,
  onPick,
  onDraw,
}: {
  value: Ease;
  /** The chosen keys do not agree. */
  mixed: boolean;
  onPick: (e: Ease) => void;
  /** While a handle is dragged; `null` when it was given up. */
  onDraw: (e: Ease, done: boolean | null) => void;
}) {
  const { t } = useI18n();
  const [open, setOpen] = useState(false);
  const names = easeNames(t);
  const id = mixed ? null : easeId(value);
  const now = mixed ? t("Different") : id === null ? t("Own curve") : names[id];
  return (
    <Popover
      title={t("Way to the next key")}
      closeLabel={t("Close")}
      side="top"
      align="start"
      open={open}
      onOpenChange={setOpen}
      className="w-auto"
      trigger={
        <button
          type="button"
          aria-label={`${t("Way to the next key")}: ${now}`}
          title={now}
          className={cx(
            "inline-flex h-(--bc-control-height) shrink-0 cursor-default items-center gap-1 rounded-bc border border-field-border",
            "bg-control pe-1.5 ps-0.5 text-ui text-text hover:bg-control-hover aria-expanded:bg-control-active",
          )}
        >
          <EaseDrawing ease={mixed ? null : value} />
          <span className="hidden @min-[56rem]:inline">{now}</span>
          <Icon name="chevron-down" size={12} />
        </button>
      }
    >
      <div className="flex gap-3 p-2">
        <ul className="flex w-38 flex-col gap-0.5">
          {EASES.map((e) => (
            <li key={e}>
              <button
                type="button"
                aria-pressed={id === e}
                onClick={() => onPick(EASE_VALUES[e])}
                className={cx(
                  "flex h-(--bc-control-height-lg) w-full cursor-default items-center gap-2 rounded-bc px-1 text-start text-ui",
                  "hover:bg-control-hover aria-pressed:bg-control aria-pressed:text-accent",
                )}
              >
                <EaseDrawing ease={EASE_VALUES[e]} size={22} />
                {names[e]}
              </button>
            </li>
          ))}
        </ul>
        <div className="flex flex-col gap-1">
          {/* biome-ignore lint/a11y/useSemanticElements: a drawing with two points in it is no fieldset. */}
          <svg
            width={SIDE}
            height={SIDE}
            role="group"
            aria-label={t("Own curve")}
            className="rounded-bc border border-field-border bg-field"
          >
            <EaseHandles
              ease={value}
              box={{ x: 16, y: 26, width: SIDE - 32, height: SIDE - 52 }}
              onDraw={onDraw}
            />
          </svg>
          <p className="w-42 text-xs text-text-dim">{t("Drag the two points: steeper is faster.")}</p>
        </div>
      </div>
    </Popover>
  );
}
