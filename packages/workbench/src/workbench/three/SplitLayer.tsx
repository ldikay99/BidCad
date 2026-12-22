import type { Split3dInfo } from "@bidcad/protocol";
import { cx, Icon, Splitter } from "@bidcad/ui-kit";
import { useRef, useState } from "react";
import { useEngineSession, useEngineState } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { shownSplit, showSplit, useFocusBack, useHalfBox } from "./split.ts";

/** Shortest side of a half the engine makes along the way the canvas is divided, CSS pixels. */
const SHORTEST = 200;

/**
 * Over the plan and the 3D view while both are on the canvas: the divider (drag, arrow keys, double click
 * for halves), the button that swaps their sides, and a thin line around the half that is in use.
 */
export default function SplitLayer() {
  const split = useEngineState(shownSplit);
  const box = useHalfBox(split?.active ?? "plan");
  if (split === null) return null;
  return (
    <>
      <div
        aria-hidden="true"
        data-testid="half-in-use"
        data-half={split.active}
        style={box}
        className="pointer-events-none absolute outline outline-1 -outline-offset-1 outline-accent/80"
      />
      <Divider split={split} />
    </>
  );
}

function Divider({ split }: { split: Split3dInfo }) {
  const { t } = useI18n();
  const session = useEngineSession();
  const root = useRef<HTMLDivElement>(null);
  useFocusBack(root);
  // Where the person has it, until the picture is there too.
  const [wanted, setWanted] = useState<number | null>(null);
  const next = useRef<number | null>(null);
  const sending = useRef(false);
  const { plan, model, stacked, swap } = split;
  const [size, room] = stacked
    ? [plan.height, plan.height + model.height]
    : [plan.width, plan.width + model.width];
  const [first, second] = swap ? [model, plan] : [plan, model];

  // One at a time: the pointer moves more often than the engine draws.
  const send = async () => {
    if (sending.current) return;
    sending.current = true;
    while (next.current !== null) {
      const ratio = next.current;
      next.current = null;
      await session.runCommand("view3d.split", { ratio }).catch(() => undefined);
    }
    sending.current = false;
    setWanted(null);
  };
  const move = (value: number) => {
    setWanted(value);
    next.current = Math.min(0.9, Math.max(0.1, value / room));
    void send();
  };
  const at = stacked
    ? { left: 0, right: 0, top: first.y + first.height, height: second.y - first.y - first.height }
    : { top: 0, bottom: 0, left: first.x + first.width, width: second.x - first.x - first.width };
  return (
    <div
      ref={root}
      data-testid="split-divider"
      style={at}
      className={cx("absolute z-(--bc-z-dock) flex items-center justify-center", stacked ? "flex-col" : "")}
    >
      <Splitter
        orientation={stacked ? "horizontal" : "vertical"}
        label={t("Divide the plan and the 3D view")}
        value={wanted ?? size}
        min={Math.min(SHORTEST, room / 2)}
        max={Math.max(room - SHORTEST, room / 2)}
        invert={swap}
        onValueChange={move}
        onReset={() => move(room / 2)}
        className="absolute inset-0 size-auto! after:absolute after:-inset-1"
      />
      <button
        type="button"
        aria-label={t("Swap the plan and the 3D view")}
        title={t("Swap the plan and the 3D view")}
        onClick={() => void showSplit(session, { swap: !swap })}
        className={cx(
          "absolute inline-flex size-6 items-center justify-center rounded-full border border-field-border",
          "bg-chrome-alt text-text-dim shadow hover:bg-control-hover hover:text-text",
        )}
      >
        <Icon name="swap-sides" size={16} className={stacked ? "rotate-90" : undefined} />
      </button>
    </div>
  );
}
