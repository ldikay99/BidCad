import { Button, cx, Icon } from "@bidcad/ui-kit";
import { useEffect, useState } from "react";
import { useEngineSession } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { view3dRequest } from "./actions.ts";
import { captureWalkKeys, sendKey, type WalkKey } from "./walkKeys.ts";

const PAD: Readonly<Record<"forward" | "back" | "left" | "right", WalkKey>> = {
  forward: { key: "w", code: "KeyW" },
  back: { key: "s", code: "KeyS" },
  left: { key: "a", code: "KeyA" },
  right: { key: "d", code: "KeyD" },
};

/**
 * A button of the walking pad: moves while it is held (finger, mouse or Space/Enter). Without a tooltip,
 * which a long hold would open over the next arrow.
 */
function HoldButton({
  icon,
  label,
  walk,
  className,
}: {
  icon: "chevron-up" | "chevron-down" | "chevron-left" | "chevron-right";
  label: string;
  walk: WalkKey;
  className: string;
}) {
  const session = useEngineSession();
  const hold = () => sendKey(session, "down", walk);
  const release = () => sendKey(session, "up", walk);
  return (
    <button
      type="button"
      aria-label={label}
      className={cx(
        "inline-flex size-11 cursor-default touch-none items-center justify-center rounded-bc border border-field-border bg-chrome-alt text-text hover:bg-control-hover active:bg-control-active",
        className,
      )}
      onPointerDown={(e) => {
        e.currentTarget.setPointerCapture(e.pointerId);
        hold();
      }}
      onPointerUp={release}
      onPointerCancel={release}
      onKeyDown={(e) => {
        if ((e.key === " " || e.key === "Enter") && !e.repeat) {
          e.preventDefault();
          e.stopPropagation();
          hold();
        }
      }}
      onKeyUp={(e) => {
        if (e.key === " " || e.key === "Enter") release();
      }}
      onBlur={release}
    >
      <Icon name={icon} size={20} />
    </button>
  );
}

/** The arrows held to walk on a touch screen; it sits above the view's tools. */
export function WalkPad() {
  const { t } = useI18n();
  return (
    <fieldset
      aria-label={t("Walk controls")}
      className="pointer-events-auto m-0 grid grid-cols-3 gap-1 self-start rounded-bc border border-panel-border bg-chrome-alt/90 p-1"
    >
      <HoldButton icon="chevron-up" label={t("Walk forward")} walk={PAD.forward} className="col-start-2" />
      <HoldButton icon="chevron-left" label={t("Step left")} walk={PAD.left} className="col-start-1" />
      <HoldButton icon="chevron-down" label={t("Walk back")} walk={PAD.back} className="" />
      <HoldButton icon="chevron-right" label={t("Step right")} walk={PAD.right} className="" />
    </fieldset>
  );
}

/** Walking through the model: the keys, what they do, and the way out. */
export default function WalkOverlay() {
  const { t } = useI18n();
  const session = useEngineSession();
  const [help, setHelp] = useState(true);
  useEffect(() => captureWalkKeys(session), [session]);
  const stop = () => void view3dRequest(session, "view3d.walk", { on: false });
  return (
    <section
      aria-label={t("Walking")}
      className="pointer-events-auto absolute top-2 left-2 max-w-[min(20rem,calc(100%-9rem))] rounded-bc border border-panel-border bg-chrome-alt/95 p-2 text-ui shadow-lg"
    >
      <div className="flex flex-wrap items-center gap-2">
        <p className="font-semibold">{t("Walking")}</p>
        <Button variant="ghost" aria-expanded={help} onClick={() => setHelp((v) => !v)}>
          {help ? t("Hide help") : t("Show help")}
        </Button>
        <Button variant="primary" onClick={stop}>
          {t("Stop walking")}
        </Button>
      </div>
      {help ? (
        <ul className="mt-1 list-disc ps-5 text-xs text-text-dim">
          <li>{t("W A S D or the arrow keys walk. Shift walks faster.")}</li>
          <li>{t("E or Page Up goes up, Q or Page Down goes down.")}</li>
          <li>{t("Drag the picture to look around. Esc stops.")}</li>
          <li>{t("On a touch screen: hold the arrows below to walk and drag to look around.")}</li>
        </ul>
      ) : null}
    </section>
  );
}
