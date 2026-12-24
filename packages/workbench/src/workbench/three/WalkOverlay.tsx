import type { Walk3dInfo } from "@bidcad/protocol";
import { Button, cx, Icon, type IconName, Popover, Select } from "@bidcad/ui-kit";
import { type ReactNode, useEffect, useId, useRef, useState } from "react";
import { useStore } from "zustand";
import { useEngineSession, useEngineState } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { NumberInput } from "../dialogs/common/NumberInput.tsx";
import { view3dRequest } from "./actions.ts";
import { OwnMovementSettings } from "./MovementSettings.tsx";
import { lookWithMouse } from "./mouseLook.ts";
import { movePrefsOf } from "./movePrefs.ts";
import { RoomPicker } from "./RoomPicker.tsx";
import { in3d } from "./split.ts";
import { WalkHint } from "./WalkHint.tsx";
import { WalkPlan } from "./WalkPlan.tsx";
import { touches, WalkSticks } from "./WalkSticks.tsx";
import { captureWalkKeys } from "./walkKeys.ts";
import { EYES, type EyesName, eyesName, modelCanvas, PACES, type PaceName, paceName } from "./walkView.ts";

const CELL = cx(
  "inline-flex h-9 min-w-9 items-center justify-center gap-1 rounded-bc border border-field-border bg-chrome-alt px-1.5 text-xs text-text sm:h-7 sm:min-w-7",
  "cursor-default select-none hover:bg-control-hover disabled:opacity-40 disabled:pointer-events-none",
  "aria-pressed:border-accent aria-pressed:bg-control aria-pressed:text-accent",
);
const USUAL: Walk3dInfo = {
  fly: false,
  pace: PACES.normal,
  eyes: EYES.standing,
  going: false,
  storey: "",
  above: false,
  below: false,
};

/** The hint of the first time; in a view that is `wide` enough it stands beside the bar. */
export function WalkCard({ wide }: { wide: boolean }) {
  const small = useStore(movePrefsOf(useEngineSession()), (s) => s.barSmall);
  return <WalkHint beside={wide && !small} />;
}

/** What stands over the tools while walking: sticks for fingers, in a `tight` view after the hint is read. */
export function WalkFoot({ tight }: { tight: boolean }) {
  const read = useStore(movePrefsOf(useEngineSession()), (s) => s.walkHintOff);
  return tight && !read ? null : <WalkSticks small={tight} />;
}

/**
 * Walking through the model: a small bar with the way out, which shrinks to one button. `under`: below the
 * switches above; `inside`: between the sticks; `most`: how high it may be. Where the hint of the first time
 * would lie over it (not `wide`) only the way out is there until that is read.
 */
export default function WalkOverlay({
  under,
  inside,
  most,
  wide,
}: {
  under: boolean;
  inside: boolean;
  most: number;
  wide: boolean;
}) {
  const { t } = useI18n();
  const session = useEngineSession();
  const prefs = movePrefsOf(session);
  const small = useStore(prefs, (s) => s.barSmall);
  const read = useStore(prefs, (s) => s.walkHintOff);
  const used = useEngineState(in3d);
  useEffect(() => (used ? captureWalkKeys(session) : undefined), [session, used]);
  const leave = () => void view3dRequest(session, "view3d.walk", { on: false });
  return (
    <section
      aria-label={t("Walking")}
      className={cx(
        "pointer-events-auto absolute rounded-bc border border-panel-border bg-chrome-alt/95 text-ui shadow-lg",
        under ? "top-14" : "top-2",
        inside && read ? "left-28" : "left-2",
        small ? "p-0.5" : "w-[min(15rem,calc(100%-9rem))] overflow-y-auto p-2",
      )}
      style={small || !Number.isFinite(most) ? undefined : { maxHeight: Math.max(most, 0) }}
    >
      {small ? (
        <Button variant="ghost" aria-expanded={false} onClick={() => prefs.setState({ barSmall: false })}>
          <Icon name="walk" size={18} />
          {t("Walking")}
        </Button>
      ) : (
        <>
          <div className="flex items-center gap-1">
            <button
              type="button"
              aria-expanded
              aria-label={t("Make this bar small")}
              title={t("Make this bar small")}
              className={CELL}
              onClick={() => prefs.setState({ barSmall: true })}
            >
              <Icon name="walk" size={18} />
              <Icon name="chevron-up" size={14} />
            </button>
            <Button variant="primary" className="flex-1" onClick={leave}>
              {t("Leave")}
            </Button>
          </div>
          {wide || read ? <Bar /> : null}
        </>
      )}
    </section>
  );
}

function Toggle({
  icon,
  label,
  title = label,
  on,
  onClick,
}: {
  icon: IconName;
  label: string;
  title?: string;
  on?: boolean;
  onClick: () => void;
}): ReactNode {
  return (
    <button
      type="button"
      aria-label={label}
      title={title}
      aria-pressed={on}
      className={CELL}
      onClick={onClick}
    >
      <Icon name={icon} size={16} />
    </button>
  );
}

function Bar() {
  const { t } = useI18n();
  const session = useEngineSession();
  const w = useEngineState((s) => s.view3d?.walk) ?? USUAL;
  const own = useId();
  const [ownEyes, setOwnEyes] = useState(false);
  const [saved, setSaved] = useState<"" | "yes" | "no">("");
  const set = (params: { pace?: number; eyes?: number; fly?: boolean; storey?: number }) =>
    void view3dRequest(session, "view3d.walk", { on: true, ...params });
  const paces: readonly [PaceName, string][] = [
    ["slow", t("Slow")],
    ["normal", t("Normal")],
    ["fast", t("Fast")],
  ];
  const chosen = eyesName(w.eyes);
  const eyes = ownEyes ? "own" : chosen;
  const save = async () => {
    try {
      await session.runCommand("view3d.tocamera", { current: false });
      setSaved("yes");
    } catch {
      setSaved("no");
    }
    setTimeout(() => setSaved(""), 2500);
  };
  return (
    <div className="mt-1.5 flex flex-col gap-1.5">
      <RoomPicker />
      {w.above || w.below ? (
        <fieldset aria-label={t("Storey")} className="m-0 flex items-center gap-1 border-0 p-0">
          <button
            type="button"
            className={CELL}
            aria-label={t("Go down a storey")}
            title={t("Go down a storey")}
            disabled={!w.below}
            onClick={() => set({ storey: -1 })}
          >
            <Icon name="chevron-down" size={16} />
          </button>
          <span className="min-w-0 flex-1 truncate text-center text-xs">
            {w.storey === "" ? t("Storey") : w.storey}
          </span>
          <button
            type="button"
            className={CELL}
            aria-label={t("Go up a storey")}
            title={t("Go up a storey")}
            disabled={!w.above}
            onClick={() => set({ storey: 1 })}
          >
            <Icon name="chevron-up" size={16} />
          </button>
        </fieldset>
      ) : null}
      <fieldset aria-label={t("Speed")} className="m-0 grid grid-cols-3 gap-1 border-0 p-0">
        {paces.map(([name, label]) => (
          <button
            key={name}
            type="button"
            className={CELL}
            aria-pressed={paceName(w.pace) === name}
            onClick={() => set({ pace: PACES[name] })}
          >
            {label}
          </button>
        ))}
      </fieldset>
      <Select
        aria-label={t("Height of the eyes")}
        value={eyes}
        options={[
          { value: "standing", label: t("Standing") },
          { value: "sitting", label: t("Sitting") },
          { value: "child", label: t("A child") },
          { value: "own", label: t("Own height of the eyes") },
        ]}
        onValueChange={(v) => {
          setOwnEyes(v === "own");
          if (v !== "own") set({ eyes: EYES[v as EyesName] });
        }}
      />
      {eyes === "own" ? (
        <label htmlFor={own} className="flex items-center justify-between gap-2 text-xs text-text-dim">
          {t("Eyes over the floor (m)")}
          <span className="w-20">
            <NumberInput
              id={own}
              min={0.3}
              max={2.5}
              value={Math.round(w.eyes * 100) / 100}
              onValueChange={(v) => set({ eyes: v })}
            />
          </span>
        </label>
      ) : null}
      <div className="flex gap-1">
        <Toggle
          icon="move-3d"
          label={t("Fly")}
          title={t("Fly: through walls, up and down")}
          on={w.fly}
          onClick={() => set({ fly: !w.fly })}
        />
        <MouseLook />
        <Toggle icon="camera-aim" label={t("Save this view as a camera")} onClick={() => void save()} />
        <Popover
          title={t("How moving feels")}
          closeLabel={t("Close")}
          side="bottom"
          align="start"
          className="max-h-[min(70dvh,30rem)] w-80 overflow-auto"
          trigger={
            <button
              type="button"
              className={CELL}
              aria-label={t("How moving feels")}
              title={t("How moving feels")}
            >
              <Icon name="settings" size={16} />
            </button>
          }
        >
          <OwnMovementSettings />
          {touches() ? null : (
            <p className="mt-2 text-xs text-text-dim">
              {t("While walking, Ctrl and a click selects a thing.")}
            </p>
          )}
        </Popover>
        <Toggle
          icon="help"
          label={t("How to walk")}
          onClick={() => movePrefsOf(session).setState((s) => ({ walkHintOff: !s.walkHintOff }))}
        />
      </div>
      {saved === "" ? null : (
        <p role="status" className="text-xs text-text-dim">
          {saved === "yes"
            ? t("The view is a camera of the drawing now.")
            : t("The view could not be saved.")}
        </p>
      )}
      <WalkPlan />
    </div>
  );
}

/** Look around by moving the mouse alone, until Esc. Nothing for fingers. */
function MouseLook() {
  const { t } = useI18n();
  const session = useEngineSession();
  const [on, setOn] = useState(false);
  const stop = useRef<(() => void) | null>(null);
  const root = useRef<HTMLSpanElement>(null);
  useEffect(() => () => stop.current?.(), []);
  if (touches()) return null;
  const toggle = () => {
    if (stop.current !== null) return stop.current();
    const canvas = modelCanvas(root.current);
    if (canvas === null) return;
    setOn(true);
    let over = false;
    const end = lookWithMouse(session, canvas, () => {
      over = true;
      stop.current = null;
      setOn(false);
    });
    if (!over) stop.current = end;
  };
  return (
    <span ref={root} className="contents">
      <Toggle
        icon="orbit"
        label={t("Look around by moving the mouse")}
        title={t("Look around by moving the mouse: Esc ends it")}
        on={on}
        onClick={toggle}
      />
    </span>
  );
}
