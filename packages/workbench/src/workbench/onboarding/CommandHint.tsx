import { IconButton } from "@bidcad/ui-kit";
import { useEffect, useState } from "react";
import { useStore } from "zustand";
import { useEngineState } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { HINT_ROTATE_MS, hintTexts, nextHint } from "./hints.ts";
import { useOnboardingOptional } from "./OnboardingProvider.tsx";

/**
 * The idle slot of the command line: one rotating hint ("Type L for Line") while the line is empty and no
 * command runs, with a button that turns hints off for good. It sits at the end of the row, over nothing
 * the person types into, never takes the keyboard, and does not exist on the compact (phone and tablet)
 * command line, where every pixel of that row is the person's.
 */
export function CommandHint({ idle, compact }: { idle: boolean; compact: boolean }) {
  const onboarding = useOnboardingOptional();
  if (onboarding === null || compact) return null;
  return <HintSlot idle={idle} store={onboarding.store} />;
}

function HintSlot({
  idle,
  store,
}: {
  idle: boolean;
  store: NonNullable<ReturnType<typeof useOnboardingOptional>>["store"];
}) {
  const { t } = useI18n();
  const off = useStore(store, (s) => s.hintsOff);
  const ready = useEngineState((s) => s.status === "ready" && s.docs.length > 0);
  const hints = hintTexts(t);
  const [index, setIndex] = useState(0);
  const visible = idle && ready && !off;

  // Rotates only while it shows; a hint that is not on screen costs nothing.
  useEffect(() => {
    if (!visible) return undefined;
    const timer = setInterval(() => setIndex((i) => nextHint(i, hints.length)), HINT_ROTATE_MS);
    return () => clearInterval(timer);
  }, [visible, hints.length]);

  if (!visible) return null;
  return (
    <div
      data-testid="command-hint"
      className="pointer-events-none absolute end-3 top-1/2 flex max-w-[45%] -translate-y-1/2 items-center gap-1 font-sans text-xs text-text-faint"
    >
      <span className="truncate" role="note">
        {hints[index % hints.length]}
      </span>
      <span className="pointer-events-auto">
        <IconButton
          icon="close"
          label={t("Hide command hints")}
          iconSize={10}
          onClick={() => store.getState().dismissHints()}
        />
      </span>
    </div>
  );
}
