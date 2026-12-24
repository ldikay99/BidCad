import { Button, cx } from "@bidcad/ui-kit";
import { useStore } from "zustand";
import { useEngineSession } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { type Gesture, MoveDrawing } from "./MoveDrawing.tsx";
import { movePrefsOf } from "./movePrefs.ts";
import { touches } from "./WalkSticks.tsx";

/** How to walk, in moving pictures: over the tools at the lower edge, the first time only. `beside`: right of the bar. */
export function WalkHint({ beside }: { beside: boolean }) {
  const { t } = useI18n();
  const store = movePrefsOf(useEngineSession());
  const off = useStore(store, (s) => s.walkHintOff);
  if (off) return null;
  const finger = touches();
  const lines: readonly [Gesture | null, string][] = finger
    ? [
        ["step", t("Tap the floor to go there")],
        ["look", t("Drag to look around")],
        [null, t("Tap doors to open and close them")],
      ]
    : [
        ["step", t("Click the floor to go there")],
        ["look", t("Drag to look around")],
        ["keys", t("Or walk with these keys")],
        [null, t("Click doors, or press E, to open and close them")],
      ];
  return (
    <section
      aria-label={t("How to walk")}
      data-hints=""
      className={cx(
        "pointer-events-auto flex flex-wrap items-center gap-x-4 gap-y-1 self-start rounded-bc border border-panel-border bg-chrome-alt/95 p-2 text-xs shadow-lg",
        beside ? "ms-62 max-w-[calc(100%-15.5rem)]" : "max-w-full",
      )}
    >
      {lines.map(([gesture, text]) => (
        <span key={text} className="flex items-center gap-1.5">
          {gesture === null ? null : <MoveDrawing gesture={gesture} finger={finger} />}
          <span className="max-w-28">{text}</span>
        </span>
      ))}
      <Button variant="primary" onClick={() => store.setState({ walkHintOff: true })}>
        {t("Got it")}
      </Button>
    </section>
  );
}
