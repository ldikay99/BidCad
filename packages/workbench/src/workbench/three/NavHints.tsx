import { Button, cx } from "@bidcad/ui-kit";
import { useStore } from "zustand";
import { useEngineSession, useEngineState } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { useOnboardingOptional } from "../onboarding/OnboardingProvider.tsx";
import { type Gesture, MoveDrawing } from "./MoveDrawing.tsx";
import { touches } from "./WalkSticks.tsx";

/**
 * How to move in 3D, in a few lines with small moving pictures: shown the first time there is a model in
 * the 3D view and not again once closed (remembered with the other onboarding), and whenever its "?" button
 * is pressed. `under`: below the switch of the views, which reaches over it in a narrow view.
 */
export function NavHints({ under = false }: { under?: boolean }) {
  const onboarding = useOnboardingOptional();
  return onboarding === null ? (
    <AskedFor under={under} />
  ) : (
    <FirstTime store={onboarding.store} under={under} />
  );
}

function FirstTime({
  store,
  under,
}: {
  store: NonNullable<ReturnType<typeof useOnboardingOptional>>["store"];
  under: boolean;
}) {
  const session = useEngineSession();
  const seen = useStore(store, (s) => s.view3dHintsOff);
  const help = useStore(session.three, (s) => s.help);
  const drawn = useEngineState((s) => (s.view3d?.objects ?? 0) > 0);
  if (!help && (seen || !drawn)) return null;
  return (
    <Card
      under={under}
      onClose={() => {
        session.three.setState({ help: false });
        store.getState().dismissView3dHints();
      }}
    />
  );
}

function AskedFor({ under }: { under: boolean }) {
  const session = useEngineSession();
  const help = useStore(session.three, (s) => s.help);
  return help ? <Card under={under} onClose={() => session.three.setState({ help: false })} /> : null;
}

function Card({ under, onClose }: { under: boolean; onClose: () => void }) {
  const { t } = useI18n();
  const finger = touches();
  const lines: readonly [Gesture | null, string, string][] = finger
    ? [
        ["turn", t("One finger"), t("turns the model")],
        ["slide", t("Two fingers"), t("slide it, apart or together zoom")],
        [null, t("Tap twice"), t("goes there, or opens it")],
      ]
    : [
        ["turn", t("Drag"), t("turns the model")],
        ["slide", t("Right drag"), t("slides it")],
        ["zoom", t("Wheel or pinch"), t("zooms to the pointer")],
        [null, t("Double click"), t("goes there, or opens it")],
        [null, t("Home"), t("shows everything")],
      ];
  return (
    <section
      data-hints=""
      aria-label={t("How to move in 3D")}
      className={cx(
        "pointer-events-auto absolute left-2 w-max max-w-[calc(100%-8.5rem)] rounded-bc border border-panel-border bg-chrome-alt/95 p-1.5 text-xs shadow-lg sm:p-2",
        under ? "top-11" : "top-2",
      )}
    >
      <dl className="m-0 grid grid-cols-[auto_auto] items-center gap-x-2 sm:gap-y-0.5">
        {lines.map(([gesture, what, does]) => (
          <div key={what} className="contents">
            <dt className="flex items-center gap-1.5 font-semibold">
              {gesture === null ? (
                <span className="w-10 sm:w-16" />
              ) : (
                <MoveDrawing gesture={gesture} finger={finger} />
              )}
              {what}
            </dt>
            <dd className="m-0 text-text-dim">{does}</dd>
          </div>
        ))}
      </dl>
      <Button variant="primary" className="mt-1.5 w-full" onClick={onClose}>
        {t("Got it")}
      </Button>
    </section>
  );
}
