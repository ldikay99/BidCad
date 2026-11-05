import { cx } from "@bidcad/ui-kit";
import { useState } from "react";
import { useI18n } from "../../i18n/index.ts";
import { useOnboarding } from "./OnboardingProvider.tsx";
import { SAMPLES, type SampleInfo, samplePreviewUrl } from "./samples.ts";

/**
 * The sample drawings as cards: a small preview, a name and one line about what the drawing shows. A card
 * opens its drawing as a new document (nothing is downloaded before that); Save As keeps a copy. The cards
 * stack on a phone and sit in a row from tablet width.
 */
export function SampleCards({ className }: { className?: string }) {
  const { t } = useI18n();
  const { openSample, opening } = useOnboarding();
  const text: Record<SampleInfo["id"], { name: string; about: string }> = {
    "residential-building": {
      name: t("Residential building"),
      about: t("A two-storey house: plans, doors and windows, a section, an elevation and sheets."),
    },
    "mechanical-assembly": {
      name: t("Mechanical assembly"),
      about: t("A bearing housing: three views, sections, dimensions, tolerances and a parts list."),
    },
    "subdivision-site-plan": {
      name: t("Subdivision site plan"),
      about: t("A neighborhood of 288 lots with roads, contours, trees and a legend."),
    },
  };
  return (
    <ul
      data-testid="sample-cards"
      className={cx("m-0 grid list-none grid-cols-1 gap-2 p-0 min-[640px]:grid-cols-3", className)}
    >
      {SAMPLES.map((sample) => (
        <li key={sample.id} className="min-w-0">
          <SampleCard
            sample={sample}
            name={text[sample.id].name}
            about={text[sample.id].about}
            busy={opening === sample.id}
            disabled={opening !== null}
            onOpen={() => void openSample(sample)}
          />
        </li>
      ))}
    </ul>
  );
}

interface SampleCardProps {
  sample: SampleInfo;
  name: string;
  about: string;
  busy: boolean;
  disabled: boolean;
  onOpen: () => void;
}

function SampleCard({ sample, name, about, busy, disabled, onOpen }: SampleCardProps) {
  const { t } = useI18n();
  const [broken, setBroken] = useState(false);
  return (
    <button
      type="button"
      data-sample={sample.id}
      aria-label={name}
      aria-describedby={`bc-sample-${sample.id}`}
      aria-busy={busy}
      disabled={disabled}
      onClick={onOpen}
      className="flex size-full min-w-0 cursor-default items-stretch gap-3 rounded-bc border border-field-border bg-control p-2 text-start text-text hover:bg-control-hover focus-visible:outline-2 focus-visible:outline-focus-ring disabled:opacity-60 min-[640px]:flex-col"
    >
      {broken ? null : (
        <img
          src={samplePreviewUrl(sample.id)}
          alt=""
          loading="lazy"
          decoding="async"
          width={320}
          height={240}
          onError={() => setBroken(true)}
          className="aspect-4/3 w-24 shrink-0 rounded-bc bg-canvas object-cover min-[640px]:w-full"
        />
      )}
      <span className="flex min-w-0 flex-col gap-1">
        <span className="font-semibold">{busy ? t("Opening…") : name}</span>
        <span id={`bc-sample-${sample.id}`} className="text-xs text-text-dim">
          {about}
        </span>
      </span>
    </button>
  );
}
