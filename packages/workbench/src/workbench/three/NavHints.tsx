import { Button, Icon, type IconName } from "@bidcad/ui-kit";
import { useStore } from "zustand";
import { useEngineSession, useEngineState } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { useOnboardingOptional } from "../onboarding/OnboardingProvider.tsx";

/** The first pointer of this device is a finger. */
const touches = () => typeof matchMedia === "function" && matchMedia("(pointer: coarse)").matches;

/**
 * How to move in 3D, in a few lines: shown the first time there is a model in the 3D view and not again
 * once closed (remembered with the other onboarding), and whenever its "?" button is pressed.
 */
export function NavHints() {
  const onboarding = useOnboardingOptional();
  return onboarding === null ? <AskedFor /> : <FirstTime store={onboarding.store} />;
}

function FirstTime({ store }: { store: NonNullable<ReturnType<typeof useOnboardingOptional>>["store"] }) {
  const session = useEngineSession();
  const seen = useStore(store, (s) => s.view3dHintsOff);
  const help = useStore(session.three, (s) => s.help);
  const drawn = useEngineState((s) => (s.view3d?.objects ?? 0) > 0);
  if (!help && (seen || !drawn)) return null;
  return (
    <Card
      onClose={() => {
        session.three.setState({ help: false });
        store.getState().dismissView3dHints();
      }}
    />
  );
}

function AskedFor() {
  const session = useEngineSession();
  const help = useStore(session.three, (s) => s.help);
  return help ? <Card onClose={() => session.three.setState({ help: false })} /> : null;
}

function Card({ onClose }: { onClose: () => void }) {
  const { t } = useI18n();
  const finger = touches();
  const lines: readonly [IconName, string, string][] = finger
    ? [
        ["orbit", t("One finger"), t("turns the model")],
        ["pan", t("Two fingers"), t("slide it, apart or together zoom")],
        ["zoom-window", t("Tap twice"), t("goes to what you tap")],
      ]
    : [
        ["orbit", t("Drag"), t("turns the model")],
        ["pan", t("Right drag"), t("slides it")],
        ["zoom-in", t("Wheel"), t("zooms to the pointer")],
        ["zoom-window", t("Double click"), t("goes to what you click")],
      ];
  return (
    <section
      aria-label={t("How to move in 3D")}
      className="pointer-events-auto absolute top-2 left-2 w-[min(17rem,calc(100%-8.5rem))] rounded-bc border border-panel-border bg-chrome-alt/95 p-3 text-ui shadow-lg"
    >
      <h2 className="font-semibold">{t("How to move in 3D")}</h2>
      <dl className="mt-2 grid grid-cols-[auto_1fr] items-center gap-x-2 gap-y-1.5">
        {lines.map(([icon, what, does]) => (
          <div key={what} className="contents">
            <dt className="flex items-center gap-2 font-semibold">
              <Icon name={icon} size={20} />
              {what}
            </dt>
            <dd className="m-0 text-text-dim">{does}</dd>
          </div>
        ))}
      </dl>
      <p className="mt-2 text-xs text-text-dim">
        {finger
          ? t("Lost? “Show everything” brings the model back. The “?” button shows this again.")
          : t(
              "Lost? “Show everything” or the Home key brings the model back. The “?” button shows this again.",
            )}
      </p>
      <Button variant="primary" className="mt-2" onClick={onClose}>
        {t("Got it")}
      </Button>
    </section>
  );
}
