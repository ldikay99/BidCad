import { Button } from "@bidcad/ui-kit";
import { useEffect, useState } from "react";
import { useEngineSession, useEngineState } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { view3dRequest } from "./actions.ts";
import { HoldButton } from "./HoldButton.tsx";
import { RoomPicker } from "./RoomPicker.tsx";
import { in3d } from "./split.ts";
import { captureWalkKeys, type WalkKey } from "./walkKeys.ts";

const PAD: Readonly<Record<"forward" | "back" | "left" | "right", WalkKey>> = {
  forward: { key: "w", code: "KeyW" },
  back: { key: "s", code: "KeyS" },
  left: { key: "a", code: "KeyA" },
  right: { key: "d", code: "KeyD" },
};

/** The arrows held to walk on a touch screen; it sits above the view's tools. */
export function WalkPad() {
  const { t } = useI18n();
  return (
    <fieldset
      aria-label={t("Walk controls")}
      className="pointer-events-auto m-0 grid grid-cols-3 gap-1 self-start rounded-bc border border-panel-border bg-chrome-alt/90 p-1"
    >
      <HoldButton
        icon="chevron-up"
        label={t("Walk forward")}
        hold={PAD.forward}
        className="size-14 col-start-2"
      />
      <HoldButton
        icon="chevron-left"
        label={t("Step left")}
        hold={PAD.left}
        className="size-14 col-start-1"
      />
      <HoldButton icon="chevron-down" label={t("Walk back")} hold={PAD.back} className="size-14" />
      <HoldButton icon="chevron-right" label={t("Step right")} hold={PAD.right} className="size-14" />
    </fieldset>
  );
}

/** Walking through the model: the keys, what they do, and the way out. */
export default function WalkOverlay() {
  const { t } = useI18n();
  const session = useEngineSession();
  const [help, setHelp] = useState(false);
  const used = useEngineState(in3d);
  useEffect(() => (used ? captureWalkKeys(session) : undefined), [session, used]);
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
          {t("Go back outside")}
        </Button>
      </div>
      <RoomPicker />
      {help ? (
        <ul className="mt-1 list-disc ps-5 text-xs text-text-dim">
          <li>{t("W A S D or the arrow keys walk. Shift walks faster.")}</li>
          <li>{t("E or Page Up goes up, Q or Page Down goes down.")}</li>
          <li>{t("Drag the picture to look around. Esc returns to the view before.")}</li>
          <li>{t("Walls stop you, doors let you through.")}</li>
          <li>{t("On a touch screen: hold the arrows below to walk and drag to look around.")}</li>
        </ul>
      ) : null}
    </section>
  );
}
